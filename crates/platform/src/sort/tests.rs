use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use pilune_core::msg::{Emit, Event};
use pilune_core::sort::{Batch, Cond, Folder, Match, Rule, RunStatus, To, preset_by_kind};

use super::exec::{ExecOpts, Trash, execute_plan, execute_recover, execute_undo};
use super::journal::{JournalStore, parse_journal_reader};
use super::scan::{Protected, check_folder_with, drive_watchable, scan_folder_with, to_extended};
use super::watch::{WatchHandle, WatchPace};

/// Thư mục tạm duy nhất cho từng test, tự dọn sạch khi Drop. Không bao giờ đụng file thật của người dùng.
struct TempTree(PathBuf);

impl TempTree {
    fn new(tag: &str) -> Self {
        // SAFETY: Tạo GUID ngẫu nhiên không cần tham số để đặt tên thư mục tạm duy nhất.
        let guid = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap().to_u128();
        let p = std::env::temp_dir().join(format!("pilune-sort-{tag}-{guid:032x}"));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn dir(&self, rel: &str) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(to_extended(&p)).unwrap();
        p
    }

    fn store(&self) -> JournalStore {
        JournalStore::new(self.dir("journal"))
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        clear_readonly_tree(&self.0);
        let _ = fs::remove_dir_all(to_extended(&self.0));
    }
}

fn clear_readonly_tree(root: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, SetFileAttributesW};
    let ext = to_extended(root);
    if let Ok(entries) = fs::read_dir(&ext) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(m) = fs::symlink_metadata(&p) {
                if m.permissions().readonly() {
                    let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
                    // SAFETY: `wide` kết thúc NUL, chỉ gỡ cờ chỉ đọc của file tạm trong cây test trước khi dọn.
                    unsafe {
                        let _ = SetFileAttributesW(
                            windows::core::PCWSTR(wide.as_ptr()),
                            FILE_ATTRIBUTE_NORMAL,
                        );
                    }
                }
                if m.is_dir() && !m.file_type().is_symlink() {
                    clear_readonly_tree(&p);
                }
            }
        }
    }
}

/// Thùng rác giả nằm hoàn toàn trong thư mục tạm của test — tuyệt đối không đụng Thùng rác thật của Windows.
struct FakeTrash {
    dir: PathBuf,
    log: Mutex<Vec<PathBuf>>,
}

impl FakeTrash {
    fn new(dir: PathBuf) -> Self {
        fs::create_dir_all(to_extended(&dir)).unwrap();
        Self { dir, log: Mutex::new(Vec::new()) }
    }
}

impl Trash for FakeTrash {
    fn recycle(&self, path: &Path, _expected: pilune_core::sort::FileId) -> io::Result<Option<PathBuf>> {
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let seq = self.log.lock().unwrap().len();
        let dest = self.dir.join(format!("trash_{seq}_{}", name.to_string_lossy()));
        fs::rename(to_extended(path), to_extended(&dest))?;
        self.log.lock().unwrap().push(dest.clone());
        Ok(Some(dest))
    }
}

fn make_junction(link: &Path, target: &Path) {
    let out = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(out.status.success(), "mklink /J thất bại: {:?}", out);
}

fn folder_cfg(path: &Path, rules: Vec<Rule>) -> Folder {
    Folder { path: path.to_string_lossy().into_owned(), watch: false, rules }
}

fn all_ids(plan: &pilune_core::sort::Plan) -> Vec<String> {
    plan.items.iter().map(|i| i.id.clone()).collect()
}

#[test]
fn collision_case_insensitive_and_two_files_same_dest() {
    let t = TempTree::new("collide");
    let src = t.dir("src");
    let docs = src.join("Documents");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("REPORT.PDF"), b"existing-original").unwrap();
    fs::write(src.join("report.pdf"), b"incoming-1").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 1);
    assert!(plan.items[0].to.ends_with("report 2.pdf"), "{}", plan.items[0].to);

    // Chèn thêm một file `report 2.pdf` ở đích SAU khi xem trước để buộc bộ chuyển tự đẩy sang số 3 (không bao giờ ghi đè!).
    fs::write(docs.join("report 2.pdf"), b"raced-file").unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(entry.moves.len(), 1);
    assert!(entry.moves[0].to.ends_with("report 3.pdf"), "{}", entry.moves[0].to);
    assert_eq!(fs::read(docs.join("REPORT.PDF")).unwrap(), b"existing-original");
    assert_eq!(fs::read(docs.join("report 2.pdf")).unwrap(), b"raced-file");
    assert_eq!(fs::read(docs.join("report 3.pdf")).unwrap(), b"incoming-1");
}

#[test]
fn changed_after_preview_locked_and_readonly_files() {
    let t = TempTree::new("verify");
    let src = t.dir("src");
    fs::write(src.join("changed.pdf"), b"before").unwrap();
    fs::write(src.join("locked.pdf"), b"busy").unwrap();
    fs::write(src.join("readonly.pdf"), b"ro-data").unwrap();
    let mut perms = fs::metadata(src.join("readonly.pdf")).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(src.join("readonly.pdf"), perms).unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 3);

    // Sửa nội dung changed.pdf sau khi lập kế hoạch.
    fs::write(src.join("changed.pdf"), b"modified-longer-content").unwrap();
    // Khóa locked.pdf bằng một handle khác không chia sẻ xóa.
    let _hold = OpenOptions::new().read(true).share_mode(1).open(src.join("locked.pdf")).unwrap();

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(entry.moves.len(), 1);
    assert!(entry.moves[0].from.ends_with("readonly.pdf"));
    assert_eq!(entry.skipped.len(), 2);
    assert!(src.join("changed.pdf").exists());
    assert!(src.join("locked.pdf").exists());
    assert!(src.join(r"Documents\readonly.pdf").exists());
    assert_eq!(fs::read(src.join(r"Documents\readonly.pdf")).unwrap(), b"ro-data");
}

#[test]
fn long_path_over_260_unicode_nfc_nfd_and_emoji() {
    let t = TempTree::new("longuni");
    let deep_rel = format!("a/{}", "thumucdai1234567890/".repeat(14));
    let src = t.dir(&deep_rel);
    assert!(src.to_string_lossy().len() > 260, "độ dài phải > 260: {}", src.to_string_lossy().len());

    let nfc = "Hóa đơn 🧾.pdf";
    let nfd = "Ho\u{0301}a đo\u{031b}n 🚀.pdf";
    fs::write(to_extended(&src.join(nfc)), b"nfc-body").unwrap();
    fs::write(to_extended(&src.join(nfd)), b"nfd-body").unwrap();

    let rules = vec![Rule {
        name: "Hóa đơn".into(),
        on: true,
        any: false,
        when: vec![Cond::Name(Match::Has, vec!["hoa don".into()])],
        to: To::Folder("Kế toán 🎉".into()),
    }];
    let f = folder_cfg(&src, rules);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 2);

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(entry.moves.len(), 2);
    assert!(to_extended(&src.join("Kế toán 🎉").join(nfc)).exists());
    assert!(to_extended(&src.join("Kế toán 🎉").join(nfd)).exists());

    // Hoàn tác cũng hoạt động với đường dẫn > 260 ký tự và Unicode.
    let undo = execute_undo(&entry.id, None, &store, ExecOpts::default()).unwrap();
    assert_eq!(undo.moves.len(), 2);
    assert!(to_extended(&src.join(nfc)).exists());
    assert!(to_extended(&src.join(nfd)).exists());
    assert!(!to_extended(&src.join("Kế toán 🎉")).exists());
}

#[test]
fn junction_in_dest_and_dest_replaced_by_file_are_rejected() {
    let t = TempTree::new("junc");
    let src = t.dir("src");
    let outside = t.dir("outside");
    make_junction(&src.join("Documents"), &outside);
    fs::write(src.join("secret.pdf"), b"secret").unwrap();
    fs::write(src.join("photo.jpg"), b"img").unwrap();
    // Thay thư mục đích "Images" bằng một file thường.
    fs::write(src.join("Images"), b"i-am-a-file").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(entry.moves.len(), 0);
    assert_eq!(entry.skipped.len(), 2);
    assert!(src.join("secret.pdf").exists());
    assert!(!outside.join("secret.pdf").exists());
    assert!(src.join("photo.jpg").exists());
    assert_eq!(fs::read(src.join("Images")).unwrap(), b"i-am-a-file");
}

#[test]
fn cross_drive_keeps_zone_and_times_and_simulated_disk_full_cleans_up() {
    let t = TempTree::new("xdrive");
    let src = t.dir("src");
    let file = src.join("downloaded.pdf");
    fs::write(&file, vec![b'X'; 4096]).unwrap();
    let mut ads = file.as_os_str().to_os_string();
    ads.push(":Zone.Identifier");
    fs::write(&ads, "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://github.com/a/b.pdf\r\n").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 1);

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));

    // 1. Giả lập ổ đầy giữa chừng sau 1024 byte -> thất bại sạch, không còn file tạm, file nguồn còn nguyên.
    let full_opts = ExecOpts { force_cross_drive: true, max_copy_bytes: Some(1024), ..Default::default() };
    let entry_full = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, full_opts).unwrap();
    assert_eq!(entry_full.moves.len(), 0);
    assert_eq!(entry_full.skipped.len(), 1);
    assert_eq!(fs::read(&file).unwrap().len(), 4096);
    if let Ok(rd) = fs::read_dir(src.join("Documents")) {
        assert_eq!(rd.count(), 0, "không được để lại file tạm sau lỗi ổ đầy");
    }

    // 2. Chép khác ổ thành công -> giữ đủ nội dung và dòng Zone.Identifier.
    let ok_opts = ExecOpts { force_cross_drive: true, ..Default::default() };
    let entry_ok = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ok_opts).unwrap();
    assert_eq!(entry_ok.moves.len(), 1);
    assert!(!file.exists());
    let dest = PathBuf::from(&entry_ok.moves[0].to);
    assert_eq!(fs::read(&dest).unwrap().len(), 4096);
    let mut dest_ads = dest.as_os_str().to_os_string();
    dest_ads.push(":Zone.Identifier");
    let zone = fs::read_to_string(&dest_ads).unwrap();
    assert!(zone.contains("github.com"), "{zone}");
}

/// Không tách nhóm nếu không bảo đảm chuyển được tất cả thành viên khác ổ.
#[test]
fn cross_drive_keeps_group_together() {
    let t = TempTree::new("xgroup");
    let src = t.dir("src");
    fs::write(src.join("movie.mkv"), vec![b'M'; 500]).unwrap();
    fs::write(src.join("movie.srt"), vec![b'S'; 4096]).unwrap();
    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 2);
    let (store, trash) = (t.store(), FakeTrash::new(t.dir("trash")));
    let opts = ExecOpts { force_cross_drive: true, max_copy_bytes: Some(1024), ..Default::default() };
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, opts).unwrap();
    assert_eq!((entry.moves.len(), entry.skipped.len()), (0, 2));
    assert!(src.join("movie.mkv").exists() && src.join("movie.srt").exists());
    assert_eq!(fs::read(src.join("movie.mkv")).unwrap().len(), 500);
}

#[test]
fn power_cut_at_every_byte_of_journal_and_recovery() {
    let t = TempTree::new("power");
    let src = t.dir("src");
    fs::write(src.join("a.pdf"), b"aaa").unwrap();
    fs::write(src.join("b.jpg"), b"bbb").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let done = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(done.moves.len(), 2);

    let jfile = fs::read_dir(&store.dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .unwrap();
    let full_bytes = fs::read(&jfile).unwrap();
    assert!(full_bytes.len() > 50);

    // Cắt sổ ở MỌI vị trí byte 0..=len: không bao giờ panic, nhận diện đúng dở dang vs hoàn tất.
    // Byte cuối cùng là `\n`, nên từ `len - 1` trở đi dòng `commit` đã trọn vẹn JSON.
    let commit_complete_at = full_bytes.len() - 1;
    let mut saw_pending = false;
    let mut saw_done = false;
    for cut in 0..=full_bytes.len() {
        let parsed = parse_journal_reader(io::Cursor::new(&full_bytes[..cut]), jfile.clone());
        if cut >= commit_complete_at {
            let run = parsed.expect("sổ đầy đủ phải đọc được");
            assert_eq!(run.entry.status, RunStatus::Done);
            saw_done = true;
        } else if let Some(run) = parsed {
            assert_eq!(run.entry.status, RunStatus::Pending, "cut={cut}");
            saw_pending = true;
        }
    }
    assert!(saw_pending && saw_done);

    // Đồng thời kiểm tra đọc trực tiếp từ đĩa ở các mốc giữa từng dòng và cuối từng dòng.
    let probe_store = JournalStore::new(t.dir("probe"));
    let probe_file = probe_store.dir.join("cut.jsonl");
    let mut line_starts = vec![0usize];
    for (idx, &b) in full_bytes.iter().enumerate() {
        if b == b'\n' && idx + 1 < full_bytes.len() {
            line_starts.push(idx + 1);
        }
    }
    line_starts.push(full_bytes.len());
    for pair in line_starts.windows(2) {
        let mid = (pair[0] + pair[1]) / 2;
        for cut in [pair[0], mid, pair[1]] {
            fs::write(&probe_file, &full_bytes[..cut]).unwrap();
            let (hist, inter) = probe_store.load_all();
            if cut >= commit_complete_at {
                assert_eq!(hist.len(), 1);
                assert!(inter.is_empty());
            } else {
                assert!(hist.is_empty());
                if cut >= line_starts[1] {
                    assert_eq!(inter.len(), 1);
                }
            }
        }
    }

    // Thử khôi phục "Trả về chỗ cũ" khi sổ chỉ còn intent + các dòng mkdir (file đã chuyển nhưng dòng done chưa kịp ghi!).
    let text_full = String::from_utf8(full_bytes.clone()).unwrap();
    let before_done: String = text_full
        .lines()
        .filter(|l| l.contains("\"intent\"") || l.contains("\"mkdir\""))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&jfile, before_done).unwrap();
    let (_, inter) = store.load_all();
    assert_eq!(inter.len(), 1);
    let rolled = execute_recover(&inter[0].id, true, &store).unwrap();
    assert_eq!(rolled.status, RunStatus::RolledBack);
    assert!(src.join("a.pdf").exists());
    assert!(src.join("b.jpg").exists());
    assert!(!src.join("Documents").exists());
    assert!(!src.join("Images").exists());
    assert!(store.load_all().1.is_empty());

    // Thử khôi phục "Để nguyên" khi sổ dở dang.
    let plan2 = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let done2 = execute_plan(&plan2, &all_ids(&plan2), false, &store, &trash, ExecOpts::default()).unwrap();
    let jfile2 = store.dir.join(format!("{}.jsonl", done2.id));
    let bytes2 = fs::read(&jfile2).unwrap();
    let nl2 = bytes2.iter().position(|&b| b == b'\n').unwrap() + 1;
    fs::write(&jfile2, &bytes2[..nl2]).unwrap();
    let (_, inter2) = store.load_all();
    assert_eq!(inter2.len(), 1);
    let kept = execute_recover(&inter2[0].id, false, &store).unwrap();
    assert_eq!(kept.status, RunStatus::Dismissed);
    assert!(src.join(r"Documents\a.pdf").exists());
    assert!(store.load_all().1.is_empty());
}

#[test]
fn undo_twice_edited_deleted_moved_and_single_file() {
    let t = TempTree::new("undo");
    let src = t.dir("src");
    fs::write(src.join("edited.pdf"), b"v1").unwrap();
    fs::write(src.join("deleted.pdf"), b"del").unwrap();
    fs::write(src.join("moved.pdf"), b"mov").unwrap();
    fs::write(src.join("untouched.jpg"), b"pic").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let run = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(run.moves.len(), 4);

    // 1. Sửa tại chỗ `edited.pdf` (giữ cùng FileId).
    fs::write(src.join(r"Documents\edited.pdf"), b"v2-edited-by-user").unwrap();
    // 2. Xoá `deleted.pdf`.
    fs::remove_file(src.join(r"Documents\deleted.pdf")).unwrap();
    // 3. Tự dời `moved.pdf` sang chỗ khác và đặt một file mới hoàn toàn (FileId khác) vào vị trí cũ.
    fs::rename(src.join(r"Documents\moved.pdf"), src.join("renamed-by-user.pdf")).unwrap();
    fs::write(src.join(r"Documents\moved.pdf"), b"brand-new-unrelated-file").unwrap();

    // 4. Hoàn tác riêng một file `untouched.jpg` trước.
    let img_to = run.moves.iter().find(|m| m.from.ends_with("untouched.jpg")).unwrap().to.clone();
    let u1 = execute_undo(&run.id, Some(&img_to), &store, ExecOpts::default()).unwrap();
    assert_eq!(u1.moves.len(), 1);
    assert!(src.join("untouched.jpg").exists());
    assert!(!src.join("Images").exists(), "thư mục mình tạo giờ rỗng phải bị xoá");

    // 5. Hoàn tác phần còn lại của lần xếp.
    let u2 = execute_undo(&run.id, None, &store, ExecOpts::default()).unwrap();
    assert_eq!(u2.moves.len(), 1, "chỉ edited.pdf cùng FileId được trả về");
    assert_eq!(fs::read(src.join("edited.pdf")).unwrap(), b"v2-edited-by-user");
    // File mới của người dùng ở Documents\moved.pdf phải còn nguyên vẹn, và báo "Bạn đã dời file này".
    assert_eq!(fs::read(src.join(r"Documents\moved.pdf")).unwrap(), b"brand-new-unrelated-file");
    assert!(u2.skipped.iter().any(|s| s.reason == "Bạn đã dời file này"));
    assert!(src.join("Documents").exists(), "thư mục còn file của người dùng không được xoá");

    // 6. Hoàn tác lần hai không làm gì thêm và không ghi đè file.
    let u3 = execute_undo(&run.id, None, &store, ExecOpts::default()).unwrap();
    assert!(u3.moves.is_empty());
}

#[test]
fn together_group_stays_whole_when_one_part_missing_and_trash_runs_last() {
    let t = TempTree::new("together");
    let src = t.dir("src");
    fs::write(src.join("IMG_2041.JPG"), b"jpg").unwrap();
    fs::write(src.join("IMG_2041.MOV"), b"mov").unwrap();
    fs::write(src.join("drop.log"), b"trash-me").unwrap();
    fs::write(src.join("keep.pdf"), b"pdf").unwrap();

    let mut rules = preset_by_kind();
    rules.push(Rule {
        name: "Bỏ log".into(),
        on: true,
        any: false,
        when: vec![Cond::Name(Match::Ends, vec![".log".into()])],
        to: To::Trash,
    });
    let f = folder_cfg(&src, rules);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 4);

    // Xóa một phần trong nhóm đi chung sau khi xem trước -> cả nhóm IMG_2041 phải ở lại!
    fs::remove_file(src.join("IMG_2041.MOV")).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let run = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert!(src.join("IMG_2041.JPG").exists(), "thiếu một file trong nhóm đi chung thì cả nhóm phải ở lại");
    assert!(!src.join(r"Ảnh\IMG_2041.JPG").exists());
    // File thường và Thùng rác vẫn chạy bình thường, Thùng rác chạy sau cùng.
    assert_eq!(run.moves.len(), 2);
    assert!(!run.moves[0].trash);
    assert!(run.moves[1].trash);
    assert!(!src.join("drop.log").exists());
    assert_eq!(trash.log.lock().unwrap().len(), 1);

    // Hoàn tác trả cả file từ FakeTrash về chỗ cũ.
    let undo = execute_undo(&run.id, None, &store, ExecOpts::default()).unwrap();
    assert_eq!(undo.moves.len(), 2);
    assert!(src.join("drop.log").exists());
    assert!(src.join("keep.pdf").exists());
}

#[test]
fn unfinished_downloads_ignored_and_watcher_sorts_renamed_and_batches() {
    let t = TempTree::new("watch");
    let src = t.dir("src");
    // File có sẵn lúc bật theo dõi phải ở yên.
    fs::write(src.join("existing.pdf"), b"old").unwrap();
    // Các file luôn bỏ qua.
    fs::write(src.join("in-progress.zip.crdownload"), b"dl").unwrap();
    fs::write(src.join("movie.iso"), b"iso").unwrap();
    fs::write(src.join("movie.iso.aria2"), b"meta").unwrap();
    fs::write(src.join("~$word.docx"), b"lock").unwrap();
    fs::write(src.join("desktop.ini"), b"sys").unwrap();
    fs::write(src.join("skipped.pdf"), b"skip").unwrap();

    let mut f = folder_cfg(&src, preset_by_kind());
    f.watch = true;
    let plan = scan_folder_with(&f, &["skipped.*".into()], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    // Chỉ `existing.pdf` xuất hiện khi quét thủ công; mọi file tải dở/khoá/desktop.ini/never_touch bị lọc sạch.
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].source, "existing.pdf");

    // Bật watcher với nhịp nhanh cho test.
    let (tx, rx) = mpsc::channel();
    let emit: Emit = Arc::new(move |ev| {
        let _ = tx.send(ev);
    });
    let store = t.store();
    let trash = Arc::new(FakeTrash::new(t.dir("trash")));
    let pace = WatchPace {
        on_chunk: None,
        // Longer than a slow disk needs to write the 22 files below, or they arrive as two batches.
        settle: Duration::from_millis(1000),
        settle_renamed: Duration::from_millis(40),
        batch_max: Duration::from_millis(4000),
        retry_base: Duration::from_millis(60),
        retry_max: Duration::from_millis(300),
    };
    let _watcher = WatchHandle::start(
        vec![f],
        vec!["skipped.*".into()],
        t.0.to_string_lossy().into_owned(),
        store.clone(),
        Arc::new(Mutex::new(())),
        trash,
        Protected::empty(),
        pace,
        emit,
        Arc::default(),
    )
    .expect("watcher phải khởi chạy");

    // 1. Tải dở `.crdownload` rồi đổi tên thành `new.pdf` -> tự xếp vào Documents.
    fs::write(src.join("new.pdf.crdownload"), b"downloading").unwrap();
    std::thread::sleep(Duration::from_millis(60));
    fs::rename(src.join("new.pdf.crdownload"), src.join("new.pdf")).unwrap();

    // Applied is sent only after the journal has been flushed for every move.
    // Bound the wait for a stalled watcher separately from the file settling interval.
    let next_batch = |phase: &str| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Event::Sort(Batch::Applied { entry, auto: true, .. })) => break entry,
                Ok(Event::Sort(Batch::WatchNotice { message: Some(reason), .. })) => {
                    panic!("{phase}: watcher stopped: {reason}");
                }
                Ok(_) => {}
                Err(e) => panic!("{phase}: no completed batch: {e}"),
            }
        }
    };
    let download = next_batch("renamed download");
    assert_eq!(download.moves.len(), 1);
    assert!(download.moves[0].from.ends_with("new.pdf"));
    assert!(src.join("existing.pdf").exists(), "file có sẵn lúc bật phải ở yên");
    assert!(src.join(r"Documents\new.pdf").exists());

    // 2. Người dùng đặt lại `new.pdf` về chỗ cũ -> watcher KHÔNG được xếp lại nữa.
    fs::rename(src.join(r"Documents\new.pdf"), src.join("new.pdf")).unwrap();

    // The next completed batch is also a synchronization point for the put-back.
    // Never combine partial batches or discard an unexpected earlier move.
    let expected: Vec<_> = (0..22).map(|i| format!("lo-{i:02}.jpg")).collect();
    for name in &expected {
        fs::write(src.join(name), b"pic").unwrap();
    }
    let batch = next_batch("22 photos");
    let mut moved: Vec<_> = batch.moves.iter().map(|m| {
        Path::new(&m.from).file_name().unwrap().to_str().unwrap()
    }).collect();
    moved.sort_unstable();
    assert_eq!(moved, expected, "all 22 photos must move together");
    assert!(src.join("new.pdf").exists(), "file người dùng đặt lại chỗ cũ phải ở yên");
}

#[test]
fn watcher_retries_locked_file_and_spawns_no_thread_when_disabled_and_rejects_network_drive() {
    let t = TempTree::new("retry");
    let src = t.dir("src");
    let f_off = folder_cfg(&src, preset_by_kind());
    let (tx, rx) = mpsc::channel();
    let emit: Emit = Arc::new(move |ev| {
        let _ = tx.send(ev);
    });
    let store = t.store();
    let trash = Arc::new(FakeTrash::new(t.dir("trash")));
    let pace = WatchPace {
        on_chunk: None,
        settle: Duration::from_millis(60),
        settle_renamed: Duration::from_millis(30),
        batch_max: Duration::from_millis(300),
        retry_base: Duration::from_millis(60),
        retry_max: Duration::from_millis(240),
    };

    // 1. Không bật theo dõi -> không khởi tạo luồng nào (`None`).
    assert!(
        WatchHandle::start(
            vec![f_off.clone()],
            vec![],
            t.0.to_string_lossy().into_owned(),
            store.clone(),
            Arc::new(Mutex::new(())),
            trash.clone(),
            Protected::empty(),
            pace,
            emit.clone(),
            Arc::default(),
        )
        .is_none()
    );

    // 2. Đường dẫn ổ mạng bị từ chối trước khi mở handle.
    assert!(drive_watchable(Path::new(r"\\server\share\dir")).is_err());

    // 3. File đang mở để ghi -> watcher chờ và thử lại theo backoff; khi đóng handle thì tự xếp xong.
    let mut f_on = f_off;
    f_on.watch = true;
    let _watcher = WatchHandle::start(
        vec![f_on],
        vec![],
        t.0.to_string_lossy().into_owned(),
        store,
        Arc::new(Mutex::new(())),
        trash,
        Protected::empty(),
        pace,
        emit,
        Arc::default(),
    )
    .expect("watcher phải chạy");

    let busy_path = src.join("being-written.pdf");
    let mut handle = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .share_mode(1) // Chỉ chia sẻ đọc, không chia sẻ ghi hay xoá.
        .open(&busy_path)
        .unwrap();
    use std::io::Write;
    handle.write_all(b"writing").unwrap();
    handle.flush().unwrap();

    // Giữ khoá vượt quá `settle` để buộc watcher gặp file đang mở và đẩy vào lịch thử lại.
    std::thread::sleep(Duration::from_millis(160));
    assert!(busy_path.exists(), "file đang mở không được di chuyển");
    drop(handle);

    let mut moved = false;
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if let Ok(Event::Sort(Batch::Applied { entry, auto: true, .. })) =
            rx.recv_timeout(Duration::from_millis(100))
            && entry.moves.iter().any(|m| m.from.ends_with("being-written.pdf"))
        {
            moved = true;
            break;
        }
    }
    assert!(moved, "sau khi đóng handle, watcher phải thử lại và xếp xong file");
}

#[test]
fn corrupted_journal_lines_do_not_break_loading() {
    let t = TempTree::new("corrupt");
    let store = t.store();
    fs::write(store.dir.join("bad1.jsonl"), b"{not valid json\n\xff\xfe\xfd\n").unwrap();
    fs::write(
        store.dir.join("mixed.jsonl"),
        concat!(
            "{\"t\":\"intent\",\"id\":\"ok-1\",\"folder\":\"C:\\\\x\",\"at\":100,\"auto\":false,\"undo_of\":null,\"planned\":[]}\n",
            "GARBAGE LINE ###\n",
            "{\"t\":\"commit\",\"status\":\"done\"}\n"
        ),
    )
    .unwrap();
    let (hist, inter) = store.load_all();
    assert!(inter.is_empty());
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].id, "ok-1");
}

#[test]
fn saved_web_page_dir_moves_and_undoes_and_hidden_file_ignored() {
    let t = TempTree::new("web");
    let src = t.dir("src");
    fs::write(src.join("bai.html"), b"<html></html>").unwrap();
    let files_dir = src.join("bai_files");
    fs::create_dir_all(&files_dir).unwrap();
    fs::write(files_dir.join("logo.png"), b"png").unwrap();

    // File ẩn phải luôn bị bỏ qua dù luật khớp.
    let hidden = src.join("an.pdf");
    fs::write(&hidden, b"secret").unwrap();
    let wide: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        to_extended(&hidden).as_os_str().encode_wide().chain([0]).collect()
    };
    // SAFETY: `wide` kết thúc NUL, chỉ đặt cờ ẩn trên file tạm do test tạo.
    unsafe {
        let _ = windows::Win32::Storage::FileSystem::SetFileAttributesW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN,
        );
    }

    let rules = vec![
        Rule {
            name: "Trang web".into(),
            on: true,
            any: false,
            when: vec![Cond::Name(Match::Ends, vec![".html".into()])],
            to: To::Folder("Trang web".into()),
        },
        Rule {
            name: "Documents".into(),
            on: true,
            any: false,
            when: vec![],
            to: To::Folder("Documents".into()),
        },
    ];
    let f = folder_cfg(&src, rules);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 2, "file ẩn phải bị bỏ qua, chỉ gồm bai.html và bai_files");

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let run = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(run.moves.len(), 2);
    assert!(src.join(r"Trang web\bai.html").exists());
    assert!(src.join(r"Trang web\bai_files\logo.png").exists());
    assert!(hidden.exists());

    let undo = execute_undo(&run.id, None, &store, ExecOpts::default()).unwrap();
    assert_eq!(undo.moves.len(), 2);
    assert!(src.join("bai.html").exists());
    assert!(src.join(r"bai_files\logo.png").exists());
    assert!(!src.join("Trang web").exists());
}

#[test]
fn journal_prunes_to_50_runs_and_90_days_keeping_pending() {
    let t = TempTree::new("prune");
    let store = t.store();
    let now = super::scan::now_unix();
    // 55 lần đã hoàn tất gần đây.
    for i in 0..55i64 {
        let id = format!("done-{i:03}");
        let at = now - (60 - i) * 60;
        let body = format!(
            "{{\"t\":\"intent\",\"id\":\"{id}\",\"folder\":\"C:\\\\x\",\"at\":{at},\"auto\":false,\"undo_of\":null,\"planned\":[]}}\n\
             {{\"t\":\"commit\",\"status\":\"done\"}}\n"
        );
        fs::write(store.dir.join(format!("{id}.jsonl")), body).unwrap();
    }
    // 1 lần đã xong quá 90 ngày (100 ngày trước).
    let old_at = now - 100 * 86_400;
    fs::write(
        store.dir.join("too-old.jsonl"),
        format!(
            "{{\"t\":\"intent\",\"id\":\"too-old\",\"folder\":\"C:\\\\x\",\"at\":{old_at},\"auto\":false,\"undo_of\":null,\"planned\":[]}}\n\
             {{\"t\":\"commit\",\"status\":\"done\"}}\n"
        ),
    )
    .unwrap();
    // 1 lần dở dang từ 100 ngày trước -> không bao giờ bị tự xoá trước khi người dùng chọn.
    fs::write(
        store.dir.join("pending-old.jsonl"),
        format!(
            "{{\"t\":\"intent\",\"id\":\"pending-old\",\"folder\":\"C:\\\\x\",\"at\":{old_at},\"auto\":false,\"undo_of\":null,\"planned\":[]}}\n"
        ),
    )
    .unwrap();

    store.prune();
    let (hist, inter) = store.load_all();
    assert_eq!(hist.len(), 50);
    assert!(hist.iter().all(|h| h.id != "too-old"));
    assert_eq!(inter.len(), 1);
    assert_eq!(inter[0].id, "pending-old");
}

/// Kiểm tra thủ công Thùng rác thật bằng `IFileOperation` (bỏ qua mặc định để không đụng Thùng rác khi chạy test tự động).
#[test]
#[ignore]
fn manual_real_recycle_bin_smoke() {
    use super::exec::ShellTrash;
    let t = TempTree::new("real-trash");
    let f = t.dir("src").join("pilune-sort-recycle-smoke.txt");
    fs::write(&f, b"smoke").unwrap();
    let id = super::scan::file_info(&fs::File::open(&f).unwrap()).unwrap().file_id;
    let recycled = ShellTrash.recycle(&f, id).unwrap();
    assert!(!f.exists());
    // Trả lại ngay từ Thùng rác nếu Windows báo đường dẫn để không để rác lại trong máy.
    if let Some(p) = recycled {
        let _ = fs::rename(to_extended(&p), to_extended(&f));
    }
}

#[test]
fn rejects_system_and_code_project_folders() {
    let prot = Protected::system();
    let drive = format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    assert!(check_folder_with(Path::new(&drive), &prot).is_err(), "phải từ chối gốc ổ");
    if let Ok(profile) = std::env::var("USERPROFILE") {
        assert!(check_folder_with(Path::new(&profile), &prot).is_err(), "phải từ chối thư mục người dùng");
    }
    if let Ok(win) = std::env::var("SystemRoot") {
        assert!(check_folder_with(Path::new(&win), &prot).is_err(), "phải từ chối Windows");
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        assert!(check_folder_with(Path::new(&pf), &prot).is_err(), "phải từ chối Program Files");
    }
    if let Ok(app) = std::env::var("APPDATA") {
        assert!(check_folder_with(Path::new(&app), &prot).is_err(), "phải từ chối AppData");
    }

    let t = TempTree::new("proj");
    let git_dir = t.dir("repo/.git");
    let _ = git_dir;
    assert!(check_folder_with(&t.0.join("repo"), &Protected::empty()).is_err(), "phải từ chối thư mục có .git");

    let rust_proj = t.dir("rustproj/src");
    fs::write(t.0.join("rustproj/Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
    fs::write(rust_proj.join("main.rs"), "fn main() {}").unwrap();
    assert!(check_folder_with(&t.0.join("rustproj"), &Protected::empty()).is_err(), "phải từ chối dự án code");
}

#[test]
fn hundred_files_plan_move_and_undo_fast() {
    let t = TempTree::new("100");
    let src = t.dir("src");
    let exts = ["pdf", "jpg", "mp4", "mp3", "zip", "exe"];
    for i in 0..100usize {
        fs::write(src.join(format!("f{i:03}.{}", exts[i % exts.len()])), b"x").unwrap();
    }
    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 100);

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert_eq!(entry.moves.len(), 100);
    assert!(entry.skipped.is_empty());

    let undo = execute_undo(&entry.id, None, &store, ExecOpts::default()).unwrap();
    assert_eq!(undo.moves.len(), 100);
}

#[test]
fn sort_config_locked_read_does_not_overwrite_and_concurrent_saves_keep_latest() {
    use std::os::windows::fs::OpenOptionsExt;
    use pilune_core::sort::{Ask, SortConfig};

    let t = TempTree::new("sort-cfg");
    let cfg_path = t.0.join("sort.toml");
    let original = "ignore = [\"*.keep\"]\n";
    fs::write(&cfg_path, original).unwrap();
    let lock = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&cfg_path).unwrap();
    let loaded = super::load_config(&cfg_path);
    assert!(loaded.broken.iter().any(|b| b.folder.is_none()));
    drop(lock);
    super::save_config(&cfg_path, &loaded).unwrap();
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), original);

    // Gửi nhiều SaveConfig liên tiếp rồi thoát ngay: bản cuối phải thắng và không đụng tên tạm.
    let (tx, _rx) = std::sync::mpsc::channel();
    let emit: pilune_core::msg::Emit = std::sync::Arc::new(move |ev| {
        let _ = tx.send(ev);
    });
    let mut sess = super::Session::start(cfg_path.clone(), t.0.join("journal"), emit.clone());
    for i in 0..8 {
        let cfg = SortConfig {
            ignore: vec![format!("*.step{i}")],
            folders: Vec::new(),
            broken: Vec::new(),
        };
        sess.ask(Ask::SaveConfig(cfg), emit.clone());
    }
    drop(sess);
    let final_cfg = super::load_config(&cfg_path);
    assert_eq!(final_cfg.ignore, vec!["*.step7".to_string()]);
}

#[test]
fn recover_does_not_delete_foreign_temp_prefix_files() {
    let t = TempTree::new("tmp-keep");
    let src = t.dir("src");
    let docs = t.dir("src/Documents");
    let foreign = docs.join(".pilune-sort-tmp-note.txt");
    fs::write(&foreign, b"ghi chu cua nguoi dung").unwrap();
    fs::write(src.join("a.pdf"), b"pdf").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let planned = vec![super::journal::PlannedMove {
        from: plan.items[0].from.clone(),
        to: plan.items[0].to.clone(),
        trash: false,
        is_dir: false,
        size: plan.items[0].size,
        modified: plan.items[0].modified,
        file_id: plan.items[0].file_id,
    }];
    let _jw = super::journal::JournalWriter::create(
        &store.dir,
        "run-tmp-keep",
        &plan.folder,
        100,
        false,
        None,
        planned,
    )
    .unwrap();
    drop(_jw);

    let _ = execute_recover("run-tmp-keep", false, &store).unwrap();
    assert!(foreign.exists(), "khôi phục (Để nguyên) không được xoá file người dùng trùng tiền tố tạm");
}

#[test]
fn cross_drive_skips_file_open_for_write_with_share_delete() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = TempTree::new("xwrite");
    let src = t.dir("src");
    let file = src.join("live.pdf");
    fs::write(&file, b"v1").unwrap();
    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();

    // Chương trình khác mở ghi kèm FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE (7).
    let writer = fs::OpenOptions::new().write(true).share_mode(7).open(&file).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let opts = ExecOpts { force_cross_drive: true, ..Default::default() };
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, opts).unwrap();
    drop(writer);
    assert!(entry.moves.is_empty(), "file đang mở ghi không được bị chuyển khác ổ rồi xoá");
    assert_eq!(entry.skipped.len(), 1);
    assert!(file.exists());
}

#[test]
fn cross_drive_skips_file_with_custom_ntfs_alternate_stream() {
    let t = TempTree::new("xads");
    let src = t.dir("src");
    let file = src.join("report.pdf");
    fs::write(&file, b"pdf-body").unwrap();
    let ads_path = format!("{}:notes", file.display());
    fs::write(&ads_path, b"ghi chu luong phu").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let opts = ExecOpts { force_cross_drive: true, ..Default::default() };
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, opts).unwrap();
    assert!(entry.moves.is_empty(), "file có luồng phụ NTFS lạ phải được bỏ qua khi chuyển khác ổ");
    assert_eq!(entry.skipped.len(), 1);
    assert_eq!(fs::read(&ads_path).unwrap(), b"ghi chu luong phu");
}

#[test]
fn unfinished_pilune_download_pair_is_ignored_by_sort() {
    let t = TempTree::new("dl-ignore");
    let src = t.dir("src");
    fs::write(src.join("archive.zip.pilune-part"), b"partial").unwrap();
    fs::write(src.join("archive.zip.pilune-part.json"), b"{}").unwrap();
    let rule = Rule {
        name: "Mọi file".into(),
        on: true,
        any: false,
        when: vec![],
        to: To::Folder("Khác".into()),
    };
    let f = folder_cfg(&src, vec![rule]);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert!(plan.items.is_empty(), "cặp .pilune-part và .pilune-part.json phải bị loại trừ: {:?}", plan.items);
}

#[test]
fn sort_ui_session_round_trip_and_pending_restart() {
    use pilune_core::{app::App, msg::{Action, Effect, Msg}, sort::{Do, SortConfig, format_toml}};
    let t = TempTree::new("ui");
    let src = t.dir("src");
    let dst = t.dir("src/Documents");
    let cfg = SortConfig { folders: vec![folder_cfg(&src, preset_by_kind())], ..Default::default() };
    let path = t.0.join("sort.toml");
    fs::write(&path, format_toml(&cfg)).unwrap();
    fs::write(src.join("báo cáo.pdf"), b"new").unwrap();
    fs::write(dst.join("báo cáo.pdf"), b"old").unwrap();
    let start = || {
        let (tx, rx) = mpsc::channel();
        let emit: Emit = Arc::new(move |e| { let _ = tx.send(e); });
        let mut session = super::Session::start(path.clone(), t.dir("journal"), emit.clone());
        // Thư mục tạm nằm trong AppData, chỉ bỏ danh sách bảo vệ trong phiên thử này.
        session.prot = Protected::empty();
        let mut app = App::new(Default::default(), Default::default());
        let mut act = move |app: &mut App, action: Option<Do>| {
            if let Some(d) = action {
                for fx in app.on(1, Msg::Do(0, Action::Sort(d))) {
                    if let Effect::Sort(ask) = fx { session.ask(ask, emit.clone()); }
                }
                assert!(app.sort.busy);
            }
            loop {
                let ev = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                app.on(2, Msg::Event(ev));
                assert!(app.sort.error.is_none(), "{:?}", app.sort.error);
                if !app.sort.busy && !app.sort.config.folders.is_empty() { break; }
            }
        };
        act(&mut app, None);
        (app, act)
    };
    let (mut app, mut act) = start();
    act(&mut app, Some(Do::Scan));
    act(&mut app, Some(Do::Apply));
    assert_eq!(fs::read(dst.join("báo cáo 2.pdf")).unwrap(), b"new");
    assert_eq!(fs::read(dst.join("báo cáo.pdf")).unwrap(), b"old");
    let id = app.sort.just_done.as_ref().unwrap().id.clone();
    act(&mut app, Some(Do::Undo(id)));
    assert_eq!(fs::read(src.join("báo cáo.pdf")).unwrap(), b"new");
    act(&mut app, Some(Do::Scan));
    act(&mut app, Some(Do::Apply));
    drop(act);
    let id = app.sort.just_done.unwrap().id;
    let file = t.store().dir.join(format!("{id}.jsonl"));
    let journal = fs::read_to_string(&file).unwrap();
    let cut: String = journal.lines().filter(|l| !l.contains("\"commit\"")).map(|l| format!("{l}\n")).collect();
    fs::write(file, cut).unwrap();
    let (mut app, mut act) = start();
    assert_eq!(app.sort.interrupted[0].id, id);
    fs::write(src.join("báo cáo.pdf"), b"other").unwrap();
    act(&mut app, Some(Do::RecoverUndo(id.clone())));
    assert_eq!(app.sort.interrupted.len(), 1);
    assert!(!app.sort.just_done.as_ref().unwrap().skipped.is_empty());
    fs::remove_file(src.join("báo cáo.pdf")).unwrap();
    act(&mut app, Some(Do::RecoverUndo(id)));
    assert!(app.sort.interrupted.is_empty());
    assert_eq!(fs::read(src.join("báo cáo.pdf")).unwrap(), b"new");
}

#[test]
fn recover_keeps_pending_when_rollback_has_skipped_item() {
    let t = TempTree::new("rec-pending");
    let src = t.dir("src");
    fs::write(src.join("doc.pdf"), b"original").unwrap();
    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let done = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();

    // Cắt dòng commit để biến thành sổ Pending, và đặt file khác chiếm chỗ gốc `src/doc.pdf`.
    let jfile = store.dir.join(format!("{}.jsonl", done.id));
    let text = fs::read_to_string(&jfile).unwrap();
    let without_commit: String = text.lines().filter(|l| !l.contains("\"commit\"")).map(|l| format!("{l}\n")).collect();
    fs::write(&jfile, without_commit).unwrap();
    fs::write(src.join("doc.pdf"), b"new-occupant").unwrap();

    let rec = execute_recover(&done.id, true, &store).unwrap();
    assert_eq!(rec.status, RunStatus::Pending, "còn mục chưa hoàn tác được thì phải giữ trạng thái Pending");
    assert!(!rec.skipped.is_empty());
    assert_eq!(store.load_all().1.len(), 1);
}

#[test]
fn recover_does_not_delete_preexisting_empty_dir() {
    let t = TempTree::new("rec-preexist");
    let src = t.dir("src");
    let preexisting = t.dir("src/Documents");
    let sibling = t.dir("old_src");
    fs::write(src.join("a.pdf"), b"pdf").unwrap();

    let f = folder_cfg(&src, preset_by_kind());
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let planned = vec![super::journal::PlannedMove {
        from: plan.items[0].from.clone(),
        to: plan.items[0].to.clone(),
        trash: false,
        is_dir: false,
        size: plan.items[0].size,
        modified: plan.items[0].modified,
        file_id: plan.items[0].file_id,
    }];
    let _jw = super::journal::JournalWriter::create(
        &store.dir,
        "run-preexist",
        &plan.folder,
        100,
        false,
        None,
        planned,
    )
    .unwrap();
    drop(_jw);

    let _ = execute_recover("run-preexist", true, &store).unwrap();
    assert!(preexisting.exists(), "khôi phục không được xoá thư mục rỗng có sẵn không do lần xếp tạo");
    assert!(sibling.exists());
}

#[test]
fn cross_drive_web_page_group_skips_whole_group_and_undo_never_auto_renames() {
    let t = TempTree::new("xweb");
    let src = t.dir("src");
    fs::write(src.join("page.html"), b"<html></html>").unwrap();
    let sub = t.dir("src/page_files");
    fs::write(sub.join("style.css"), b"body{}").unwrap();
    let rule = Rule {
        name: "Trang web".into(),
        on: true,
        any: false,
        when: vec![Cond::Name(Match::Ends, vec![".html".into()])],
        to: To::Folder("Web".into()),
    };
    let f = folder_cfg(&src, vec![rule]);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    assert_eq!(plan.items.len(), 2);
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let opts = ExecOpts { force_cross_drive: true, ..Default::default() };
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, opts).unwrap();
    assert!(entry.moves.is_empty(), "nhóm chứa thư mục không chuyển khác ổ được phải bỏ qua cả nhóm");
    assert!(src.join("page.html").exists() && sub.exists());

    // Thử kiểm tra hoàn tác khác ổ cấm tự đánh số khi tên cũ bị chiếm.
    fs::write(src.join("note.pdf"), b"pdf").unwrap();
    let f2 = folder_cfg(&src, preset_by_kind());
    let plan2 = scan_folder_with(&f2, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let e2 = execute_plan(&plan2, &all_ids(&plan2), false, &store, &trash, opts).unwrap();
    assert_eq!(e2.moves.len(), 1);
    fs::write(src.join("note.pdf"), b"new-file").unwrap();
    let u2 = execute_undo(&e2.id, None, &store, opts).unwrap();
    assert!(u2.moves.is_empty());
    assert!(!src.join("note 2.pdf").exists());
}

#[test]
fn trash_rule_never_auto_recycles_companion_dir() {
    let t = TempTree::new("trash-dir");
    let src = t.dir("src");
    fs::write(src.join("page.html"), b"<html></html>").unwrap();
    let sub = t.dir("src/page_files");
    fs::write(sub.join("personal.txt"), b"rieng tu").unwrap();
    let rule = Rule {
        name: "Dọn html".into(),
        on: true,
        any: false,
        when: vec![Cond::Name(Match::Ends, vec![".html".into()])],
        to: To::Trash,
    };
    let f = folder_cfg(&src, vec![rule]);
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let _ = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    assert!(sub.join("personal.txt").exists(), "luật đưa HTML vào Thùng rác không được tự đưa thư mục _files đi kèm");
}

#[test]
fn dest_dir_handle_blocks_rename_and_junction_swap() {
    let t = TempTree::new("dest-pin");
    let dest = t.dir("dest");
    let renamed = t.0.join("dest_moved");
    // Dùng đường dẫn đã kiểm tra như khi lập kế hoạch sắp xếp.
    let dest = check_folder_with(&dest, &Protected::empty()).unwrap();
    let mut created = Vec::new();
    let (handle, _) = super::exec::ensure_safe_dir(&dest, &mut created, None).unwrap();
    // Khi `dest_dir_handle` đang mở với SHARE_PIN (không có FILE_SHARE_DELETE), Windows phải chặn đổi tên thư mục đích.
    assert!(fs::rename(&dest, &renamed).is_err(), "không được cho phép đổi tên thư mục đích khi đang ghim");
    drop(handle);
    assert!(fs::rename(&dest, &renamed).is_ok());
}

#[test]
#[ignore = "đo 10.000 file thật trên đĩa (~40 giây), chạy riêng để không nghẽn I/O các test song song"]
fn ten_thousand_files_plan_and_move_benchmark() {
    let t = TempTree::new("10k");
    let src = t.dir("src");
    let exts = ["pdf", "jpg", "mp4", "mp3", "zip", "exe"];
    for i in 0..10_000usize {
        let name = format!("f{i:05}.{}", exts[i % exts.len()]);
        fs::write(src.join(name), b"x").unwrap();
    }
    let f = folder_cfg(&src, preset_by_kind());
    let t0 = Instant::now();
    let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
    let plan_ms = t0.elapsed().as_millis();
    assert_eq!(plan.items.len(), 10_000);

    let store = t.store();
    let trash = FakeTrash::new(t.dir("trash"));
    let t1 = Instant::now();
    let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, ExecOpts::default()).unwrap();
    let move_ms = t1.elapsed().as_millis();
    assert_eq!(entry.moves.len(), 10_000);
    assert!(entry.skipped.is_empty());
    println!("10.000 file: lập kế hoạch = {plan_ms} ms, chuyển = {move_ms} ms");
}

#[test]
fn cross_drive_prepared_before_cut_can_roll_back_or_dismiss() {
    for rollback in [true, false] {
        let t = TempTree::new("cut-prepared");
        let src = t.dir("src");
        let original = src.join("a.pdf");
        fs::write(&original, b"original").unwrap();
        let f = folder_cfg(&src, preset_by_kind());
        let plan = scan_folder_with(&f, &[], &t.0.to_string_lossy(), &Protected::empty()).unwrap();
        let store = t.store();
        let trash = FakeTrash::new(t.dir("trash"));
        let opts = ExecOpts { force_cross_drive: true, ..Default::default() };
        let entry = execute_plan(&plan, &all_ids(&plan), false, &store, &trash, opts).unwrap();
        let path = store.dir.join(format!("{}.jsonl", entry.id));
        let log = fs::read_to_string(&path).unwrap();
        let cut = log.find(r#"{"t":"done""#).unwrap();
        fs::write(&path, &log[..cut+4]).unwrap();
        assert!(store.find(&entry.id).unwrap().entry.moves.is_empty());
        let result = execute_recover(&entry.id, rollback, &store).unwrap();
        assert_eq!(result.status, if rollback { RunStatus::RolledBack } else { RunStatus::Dismissed });
        assert!(store.load_all().1.is_empty());
        let kept = if rollback { original } else { PathBuf::from(&entry.moves[0].to) };
        assert_eq!(fs::read(kept).unwrap(), b"original");
    }
}

#[test]
fn v38_stop_during_copy() {
    stop_during_copy(false);
    stop_during_copy(true);
}

fn stop_during_copy(exit_only: bool) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CHUNKS: AtomicUsize = AtomicUsize::new(0);
    CHUNKS.store(0, Ordering::Release);
    let t = TempTree::new("stop");
    let src = t.dir("src");
    let mut cfg = pilune_core::sort::SortConfig::default();
    cfg.folders.push(folder_cfg(&src, preset_by_kind()));
    cfg.folders[0].watch = true;
    let mut session = super::Session {
        config_path: t.0.join("test.toml"),
        store: t.store(),
        move_lock: Arc::default(),
        save_lock: Arc::default(),
        pending_save: Arc::default(),
        watcher: None,
        pace: WatchPace {
            settle: Duration::from_millis(100),
            on_chunk: Some(|| {
                CHUNKS.fetch_add(1, Ordering::Release);
                std::thread::sleep(Duration::from_millis(120));
            }),
            ..Default::default()
        },
        trash: Arc::new(FakeTrash::new(t.dir("trash"))),
        prot: Protected::empty(),
    };
    let (tx, rx) = mpsc::channel();
    let emit: Emit = Arc::new(move |ev| { let _ = tx.send(ev); });
    session.sync_watcher(&cfg, emit.clone());
    assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::Sort(Batch::WatchNotice { message: None, .. }))));
    let current = session.watcher.as_ref().unwrap().current.clone();
    cfg.folders.push(Folder { path: String::new(), watch: false, rules: vec![] });
    session.sync_watcher(&cfg, emit.clone());
    assert!(Arc::ptr_eq(&current, &session.watcher.as_ref().unwrap().current));
    let bytes = vec![7; 256 * 1024];
    for name in ["a.pdf", "b.pdf"] {
        fs::write(src.join(name), &bytes).unwrap();
    }
    let until = Instant::now() + Duration::from_secs(6);
    while CHUNKS.load(Ordering::Acquire) == 0 {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    cfg.folders[0].watch = false;
    let start = Instant::now();
    if !exit_only {
        session.ask(pilune_core::sort::Ask::SaveConfig(cfg), emit);
        let elapsed = start.elapsed();
        eprintln!("Tắt {elapsed:?}");
        assert!(elapsed < Duration::from_millis(50));
    }
    drop(session);
    eprintln!("Kể cả thoát {:?}", start.elapsed());
    assert!(current.stop.load(Ordering::Acquire));
    assert_eq!(CHUNKS.load(Ordering::Acquire), 1);
    for name in ["a.pdf", "b.pdf"] {
        assert_eq!(fs::read(src.join(name)).unwrap(), bytes);
    }
    assert_eq!(fs::read_dir(&src).unwrap().count(), 2);
    let (history, interrupted) = t.store().load_all();
    assert!(interrupted.is_empty() && history.len() == 1 && history[0].moves.is_empty());
    assert_eq!(history[0].skipped.len(), 1);
}

//! Nguồn sắp xếp file trên Windows: quét thư mục, chuyển file bằng handle, sổ giao dịch, hoàn tác và theo dõi bất đồng bộ.

pub(crate) mod exec;
pub(crate) mod journal;
pub(crate) mod scan;
pub(crate) mod watch;

#[cfg(test)]
mod tests;

use pilune_core::{t, tf};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use pilune_core::data::Pic;
use pilune_core::msg::{Emit, Event};
use pilune_core::sort::{
    Ask, Batch, BrokenRule, Folder, ICON_DIR, ICON_FILE, Kind, SortConfig, english_folders, format_toml, icon_key_for_kind,
    icon_key_for_name, normalize_path, parse_toml, preset_by_kind,
};

use exec::{ExecOpts, ShellTrash, Trash, execute_plan, execute_recover, execute_undo};
use journal::JournalStore;
pub(crate) use scan::{is_cloud_only, is_hidden_or_system, pick_folder_dialog};
use scan::{
    Protected, build_plan_for_entries, check_folder_with, default_folders, drive_watchable,
    home_dir, scan_entries, scan_folder_detail, scan_folder_with, to_extended,
};
use watch::{WatchHandle, WatchPace};

struct WatchRequest {
    folders: Vec<Folder>,
    ignore: Vec<String>,
    stop: Arc<AtomicBool>,
}

struct WatchManager {
    current: Arc<WatchRequest>,
    tx: mpsc::Sender<Arc<WatchRequest>>,
    thread: std::thread::JoinHandle<()>,
}

pub struct Session {
    config_path: PathBuf,
    store: JournalStore,
    move_lock: Arc<Mutex<()>>,
    save_lock: Arc<Mutex<()>>,
    pending_save: Arc<Mutex<Option<SortConfig>>>,
    watcher: Option<WatchManager>,
    pace: WatchPace,
    trash: Arc<dyn Trash>,
    prot: Protected,
}

impl Session {
    /// Khởi tạo phiên sắp xếp file: đọc `sort.toml`, kiểm tra sổ dở dang, chỉ bật luồng theo dõi nếu có thư mục bật `watch`.
    pub fn start(config_path: PathBuf, journal_dir: PathBuf, emit: Emit) -> Self {
        let mut session = Self {
            config_path,
            store: JournalStore::new(journal_dir),
            move_lock: Arc::new(Mutex::new(())),
            save_lock: Arc::new(Mutex::new(())),
            pending_save: Arc::new(Mutex::new(None)),
            watcher: None,
            pace: WatchPace::default(),
            trash: Arc::new(ShellTrash),
            prot: Protected::system(),
        };
        session.ask(Ask::Load, emit);
        session
    }

    pub fn ask(&mut self, a: Ask, emit: Emit) {
        match a {
            Ask::Load => {
                let config = load_config(&self.config_path);
                self.sync_watcher(&config, emit.clone());
                let store = self.store.clone();
                crate::worker::aside(move || {
                    let notices = initial_watch_notices(&config);
                    store.prune();
                    let (history, interrupted) = store.load_all();
                    emit(Event::Sort(Batch::Loaded {
                        config,
                        history,
                        interrupted,
                        notices,
                    }));
                    let icons = load_base_icons();
                    if !icons.is_empty() {
                        emit(Event::Sort(Batch::Icons(icons)));
                    }
                });
            }
            Ask::SaveConfig(cfg) => {
                self.sync_watcher(&cfg, emit.clone());
                if self.pending_save.lock().unwrap().replace(cfg).is_some() {
                    return;
                }
                let path = self.config_path.clone();
                let save_lock = self.save_lock.clone();
                let pending = self.pending_save.clone();
                crate::worker::aside(move || {
                    if let Err(e) = flush_sort_config(&path, &save_lock, &pending) {
                        emit(Event::Sort(Batch::Error {
                            generation: 0,
                            message: tf!("Không lưu được luật sắp xếp: {e}", "Cannot save sort rules: {e}"),
                        }));
                    }
                });
            }
            Ask::Scan { generation, folder, ignore } => {
                let prot = self.prot.clone();
                crate::worker::aside(move || {
                    let home = home_dir();
                    match scan_folder_detail(&folder, &ignore, &home, &prot) {
                        Ok(detail) => {
                            let icons = load_scan_icons(&detail.plan.folder, &detail.entries);
                            emit(Event::Sort(Batch::Meta {
                                generation,
                                folder: detail.plan.folder.clone(),
                                entries: detail.entries,
                                existing: detail.existing,
                                existing_dirs: detail.existing_dirs,
                                subdirs: detail.subdirs,
                                home_dir: home,
                                icons,
                            }));
                            emit(Event::Sort(Batch::Scanned {
                                generation,
                                plan: Some(detail.plan),
                                error: None,
                            }));
                        }
                        Err(err) => emit(Event::Sort(Batch::Scanned {
                            generation,
                            plan: None,
                            error: Some(err),
                        })),
                    }
                });
            }
            Ask::CountFolders { folders, ignore } => {
                let prot = self.prot.clone();
                crate::worker::aside(move || {
                    let home = home_dir();
                    let mut counts = HashMap::with_capacity(folders.len());
                    for f in &folders {
                        let n = scan_folder_with(f, &ignore, &home, &prot)
                            .map_or(0, |p| p.items.len());
                        counts.insert(normalize_path(&f.path), n);
                    }
                    emit(Event::Sort(Batch::Counts(counts)));
                });
            }
            Ask::PickFolder => {
                crate::worker::aside(move || {
                    let picked = pick_folder_dialog(t!("Chọn thư mục cần sắp xếp", "Choose a folder to sort"));
                    emit(Event::Sort(Batch::PickedFolder(picked)));
                });
            }
            Ask::PickDestFolder => {
                crate::worker::aside(move || {
                    let picked = pick_folder_dialog(t!("Chọn thư mục đích", "Choose target folder"));
                    emit(Event::Sort(Batch::PickedDestFolder(picked)));
                });
            }
            Ask::OpenConfig => {
                let path = self.config_path.clone();
                crate::worker::aside(move || {
                    if !to_extended(&path).exists() {
                        let cfg = load_config(&path);
                        let _ = save_config(&path, &cfg);
                    }
                    crate::desktop::open_file(&path);
                });
            }
            Ask::SortSingleFile { path, folders, ignore } => {
                let store = self.store.clone();
                let lock = self.move_lock.clone();
                let trash = self.trash.clone();
                let prot = self.prot.clone();
                crate::worker::aside(move || {
                    let p = Path::new(&path);
                    let Some(parent) = p.parent() else {
                        emit(Event::Sort(Batch::ShelfSorted {
                            path,
                            message: t!("Không xác định được thư mục chứa file", "Cannot find parent folder").into(),
                            entry: None,
                            history: None,
                        }));
                        return;
                    };
                    let Some(file_name) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
                        emit(Event::Sort(Batch::ShelfSorted {
                            path,
                            message: t!("Tên file không hợp lệ", "Invalid filename").into(),
                            entry: None,
                            history: None,
                        }));
                        return;
                    };
                    let parent_norm = normalize_path(&parent.to_string_lossy());
                    let chosen = folders
                        .iter()
                        .find(|f| normalize_path(&f.path).eq_ignore_ascii_case(&parent_norm))
                        .cloned()
                        .unwrap_or_else(|| Folder {
                            path: parent_norm.clone(),
                            watch: false,
                            rules: preset_by_kind(),
                        });
                    let real_root = match check_folder_with(parent, &prot) {
                        Ok(r) => r,
                        Err(reason) => {
                            emit(Event::Sort(Batch::ShelfSorted {
                                path,
                                message: reason,
                                entry: None,
                                history: None,
                            }));
                            return;
                        }
                    };
                    let entries = match scan_entries(&real_root, &chosen, &ignore, None) {
                        Ok(e) => e,
                        Err(reason) => {
                            emit(Event::Sort(Batch::ShelfSorted {
                                path,
                                message: reason,
                                entry: None,
                                history: None,
                            }));
                            return;
                        }
                    };
                    let home = home_dir();
                    let plan = build_plan_for_entries(&real_root, &chosen, &entries, &home);
                    let selected = plan.items.iter().find(|i| i.source == file_name);
                    let leader = selected.map(|i| i.leader.as_ref().unwrap_or(&i.source));
                    let ids: Vec<String> = plan.items.iter()
                        .filter(|i| Some(i.leader.as_ref().unwrap_or(&i.source)) == leader)
                        .map(|i| i.id.clone()).collect();
                    if ids.is_empty() {
                        emit(Event::Sort(Batch::ShelfSorted {
                            path,
                            message: t!("Không có luật nào khớp file này", "No rule matches this file").into(),
                            entry: None,
                            history: None,
                        }));
                        return;
                    }
                    let _guard = lock.lock().unwrap();
                    match execute_plan(&plan, &ids, false, &store, trash.as_ref(), ExecOpts::default()) {
                        Ok(entry) => {
                            let (history, _) = store.load_all();
                            emit(Event::Sort(Batch::ShelfSorted {
                                path,
                                message: String::new(),
                                entry: Some(entry),
                                history: Some(history),
                            }));
                        }
                        Err(message) => {
                            emit(Event::Sort(Batch::ShelfSorted {
                                path,
                                message,
                                entry: None,
                                history: None,
                            }));
                        }
                    }
                });
            }
            Ask::Apply { generation, plan, selected_ids } => {
                let store = self.store.clone();
                let lock = self.move_lock.clone();
                let trash = self.trash.clone();
                crate::worker::aside(move || {
                    let _guard = lock.lock().unwrap();
                    match execute_plan(&plan, &selected_ids, false, &store, trash.as_ref(), ExecOpts::default()) {
                        Ok(entry) => {
                            let (history, _) = store.load_all();
                            emit(Event::Sort(Batch::Applied {
                                generation,
                                entry,
                                auto: false,
                                history,
                            }));
                        }
                        Err(message) => emit(Event::Sort(Batch::Error { generation, message })),
                    }
                });
            }
            Ask::Undo { generation, run_id, only_to } => {
                let store = self.store.clone();
                let lock = self.move_lock.clone();
                crate::worker::aside(move || {
                    let _guard = lock.lock().unwrap();
                    match execute_undo(&run_id, only_to.as_deref(), &store, ExecOpts::default()) {
                        Ok(entry) => {
                            let (history, _) = store.load_all();
                            emit(Event::Sort(Batch::Applied {
                                generation,
                                entry,
                                auto: false,
                                history,
                            }));
                        }
                        Err(message) => emit(Event::Sort(Batch::Error { generation, message })),
                    }
                });
            }
            Ask::Recover { generation, run_id, rollback } => {
                let store = self.store.clone();
                let lock = self.move_lock.clone();
                crate::worker::aside(move || {
                    let _guard = lock.lock().unwrap();
                    match execute_recover(&run_id, rollback, &store) {
                        Ok(entry) => {
                            let (history, _) = store.load_all();
                            emit(Event::Sort(Batch::Recovered {
                                generation,
                                run_id,
                                entry: Some(entry),
                                history,
                                error: None,
                            }));
                        }
                        Err(err) => {
                            let (history, _) = store.load_all();
                            emit(Event::Sort(Batch::Recovered {
                                generation,
                                run_id,
                                entry: None,
                                history,
                                error: Some(err),
                            }));
                        }
                    }
                });
            }
        }
    }

    fn sync_watcher(&mut self, cfg: &SortConfig, emit: Emit) {
        let mut folders: Vec<_> = cfg.folders.iter().filter(|f| f.watch).cloned().collect();
        if folders.is_empty() && self.watcher.is_none() {
            return;
        }
        // Vượt giới hạn handle thì giữ thứ tự ưu tiên trong cấu hình.
        if folders.len() <= watch::MAX_WATCHED_FOLDERS {
            folders.sort_by(|a, b| a.path.cmp(&b.path));
        }
        let mut ignore = cfg.ignore.clone();
        ignore.sort();
        ignore.dedup();
        let request = Arc::new(WatchRequest { folders, ignore, stop: Arc::default() });
        if let Some(manager) = &mut self.watcher {
            if manager.current.folders == request.folders && manager.current.ignore == request.ignore {
                return;
            }
            manager.current.stop.store(true, Ordering::Release);
            manager.current = request.clone();
            let _ = manager.tx.send(request);
            return;
        }

        let (tx, rx) = mpsc::channel::<Arc<WatchRequest>>();
        let store = self.store.clone();
        let lock = self.move_lock.clone();
        let trash = self.trash.clone();
        let prot = self.prot.clone();
        let pace = self.pace;
        let thread = std::thread::Builder::new().name("sort".into()).spawn(move || {
            let mut active = None;
            while let Ok(mut next) = rx.recv() {
                drop(active.take());
                // Có thể đã đổi cấu hình nhiều lần trong khi chờ dừng.
                for newer in rx.try_iter() {
                    next = newer;
                }
                if next.folders.is_empty() || next.stop.load(Ordering::Acquire) {
                    continue;
                }
                active = WatchHandle::start(
                    next.folders.clone(), next.ignore.clone(), home_dir(), store.clone(),
                    lock.clone(), trash.clone(), prot.clone(), pace, emit.clone(), next.stop.clone(),
                );
            }
        }).expect("Không tạo được luồng sap-xep");
        let _ = tx.send(request.clone());
        self.watcher = Some(WatchManager { current: request, tx, thread });
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(manager) = self.watcher.take() {
            manager.current.stop.store(true, Ordering::Release);
            drop(manager.tx);
            let _ = manager.thread.join();
        }
        let _ = flush_sort_config(&self.config_path, &self.save_lock, &self.pending_save);
    }
}

fn flush_sort_config(
    path: &Path,
    save_lock: &Mutex<()>,
    pending: &Mutex<Option<SortConfig>>,
) -> std::io::Result<()> {
    let _guard = save_lock.lock().unwrap();
    loop {
        let Some(cfg) = pending.lock().unwrap().take() else { break };
        save_config(path, &cfg)?;
    }
    Ok(())
}

fn load_config(path: &Path) -> SortConfig {
    let ext = to_extended(path);
    match fs::read_to_string(&ext) {
        Ok(text) if !text.trim().is_empty() => {
            let mut config = parse_toml(&text);
            english_folders(&mut config.folders, |dir| to_extended(Path::new(dir)).exists());
            config
        }
        Ok(_) => SortConfig {
            ignore: Vec::new(),
            folders: default_folders(),
            broken: Vec::new(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SortConfig {
            ignore: Vec::new(),
            folders: default_folders(),
            broken: Vec::new(),
        },
        Err(e) => SortConfig {
            ignore: Vec::new(),
            folders: Vec::new(),
            // Đánh dấu lỗi toàn cục để `save_config` không ghi đè file cấu hình đang tạm không đọc được.
            broken: vec![BrokenRule {
                folder: None,
                line: 0,
                reason: tf!("Không đọc được sort.toml: {e}", "Cannot read sort.toml: {e}"),
                raw: String::new(),
            }],
        },
    }
}

fn save_config(path: &Path, cfg: &SortConfig) -> std::io::Result<()> {
    // Nếu cả file gốc đang có lỗi cú pháp TOML toàn cục thì không ghi đè làm mất chữ của người dùng.
    if cfg.broken.iter().any(|b| b.folder.is_none()) {
        return Ok(());
    }
    let _lock = crate::files::lock_store(path)?;
    let text = format_toml(cfg);
    crate::files::write_atomic(path, text.as_bytes())
}

fn initial_watch_notices(cfg: &SortConfig) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for f in &cfg.folders {
        if f.watch
            && let Err(msg) = drive_watchable(Path::new(&f.path))
        {
            out.insert(f.path.clone(), msg);
        }
    }
    out
}

/// Nạp icon thật của Windows cho thư mục và các loại file phổ biến.
pub fn load_base_icons() -> HashMap<String, Pic> {
    let mut keys = vec![ICON_DIR.to_string(), ICON_FILE.to_string()];
    for k in Kind::ALL {
        keys.push(icon_key_for_kind(k).to_string());
    }
    crate::shelf::load_type_icons(&keys)
}

fn load_scan_icons(root: &str, entries: &[pilune_core::sort::Entry]) -> HashMap<String, Pic> {
    let mut keys: Vec<String> = vec![ICON_DIR.to_string(), ICON_FILE.to_string()];
    let mut seen: HashSet<String> = keys.iter().cloned().collect();
    for e in entries {
        let key = icon_key_for_name(&e.name, e.is_dir);
        if seen.insert(key.clone()) {
            keys.push(key);
        }
    }
    let mut icons = crate::shelf::load_type_icons(&keys);
    // File thực thi/biểu tượng riêng (`.exe`, `.ico`, `.lnk`) lấy icon riêng của chính file đó (tối đa 32 để quét nhanh).
    let mut exact = 0usize;
    for e in entries {
        if exact >= 32 {
            break;
        }
        if e.is_dir { continue; }
        let key = icon_key_for_name(&e.name, false);
        if matches!(key.as_str(), ".exe" | ".ico" | ".lnk") {
            let full = format!("{root}\\{}", e.name);
            if let Some(p) = crate::shelf::file_icon(&full, 32) {
                icons.insert(full.to_lowercase(), p);
                exact += 1;
            }
        }
    }
    icons
}

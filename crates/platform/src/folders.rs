//! Read directory metadata only on a private worker. No thumbnail or content requests.
use pilune_core::data::Pic;
use pilune_core::folders::Entry;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FileTimeToLocalFileTime,
};
use windows::Win32::System::Time::FileTimeToSystemTime;

pub fn pick() -> Option<String> {
    crate::sort::pick_folder_dialog(pilune_core::t!("Thêm thư mục", "Add folder"))
}

/// A folder for a setting.
pub fn choose() -> Option<String> {
    crate::sort::pick_folder_dialog(pilune_core::t!("Chọn thư mục", "Choose folder"))
}

/// Opens where the files of a setting go. An empty folder means the usual one.
pub fn open(section: &str, folder: &str) {
    let path = match section {
        "screenshot" => crate::snap::store::resolve_save_dir(folder),
        "record" => crate::snap::store::video_dir(folder),
        "wallpaper" => crate::walls::resolve_mine_dir(folder).unwrap_or_default(),
        _ if !folder.is_empty() => folder.into(),
        "downloads" => crate::downloads::downloads_folder().unwrap_or_default(),
        _ => return,
    };
    // The folder for screenshots and videos appears with the first file.
    if matches!(section, "screenshot" | "record") {
        let _ = std::fs::create_dir_all(&path);
    }
    if path.is_absolute() && path.is_dir() {
        crate::desktop::open_file(&path);
    }
}

pub fn pinned_icon(path: &str) -> Option<Pic> {
    let attrs = Path::new(path).symlink_metadata().ok()?.file_attributes();
    if crate::sort::is_cloud_only(attrs) || attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return None;
    }
    crate::shelf::shell_icon(path)
}

fn modified(time: u64) -> Option<(String, u8, u8)> {
    let ft = FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 };
    let mut local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    // SAFETY: All pointers refer to live local structures.
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local).is_err() || FileTimeToSystemTime(&local, &mut st).is_err() {
            return None;
        }
    }
    Some((format!("{:02}/{:02}/{:04}", st.wDay, st.wMonth, st.wYear), st.wHour as u8, st.wMinute as u8))
}

pub fn read(path: &str, active: impl Fn() -> bool) -> Option<Vec<Entry>> {
    let root = Path::new(path);
    if !active() || !root.is_absolute() || crate::sort::is_cloud_only(root.symlink_metadata().ok()?.file_attributes()) {
        return None;
    }
    // DirEntry metadata on Windows comes from enumeration. Keep only the newest 100.
    let mut newest = BinaryHeap::new();
    for result in root.read_dir().ok()? {
        if !active() {
            return None;
        }
        let item = result.ok()?;
        let Ok(meta) = item.metadata() else { continue };
        let attrs = meta.file_attributes();
        if crate::sort::is_cloud_only(attrs) || crate::sort::is_hidden_or_system(attrs) {
            continue;
        }
        let Some(name) = item.file_name().to_str().map(str::to_owned) else { continue };
        newest.push(Reverse((meta.last_write_time(), name, attrs)));
        if newest.len() > 100 {
            newest.pop();
        }
    }
    let mut icons = HashMap::new();
    let mut entries = Vec::new();
    for Reverse((time, name, attrs)) in newest.into_sorted_vec() {
        if !active() {
            return None;
        }
        let directory = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        let path = root.join(&name).to_str()?.to_owned();
        let key = pilune_core::sort::icon_key_for_name(&name, directory);
        let custom = directory || matches!(key.as_str(), ".exe" | ".ico" | ".lnk");
        let icon = (custom && attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
            .then(|| crate::shelf::shell_icon(&path))
            .flatten()
            .or_else(|| icons.entry(key.clone()).or_insert_with(|| crate::shelf::type_icon(&key)).clone());
        entries.push(Entry { path, directory, modified: modified(time), icon });
    }
    Some(entries)
}

#[test]
fn pinned_folder_reads_only_the_newest_hundred_and_stops_on_close() {
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::{Duration, SystemTime};
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
    let root = std::env::temp_dir().join(format!("pilune-folder-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.to_str().unwrap();
    assert!(read(path, || false).is_none());
    for i in 0..103 {
        let file = fs::File::create(root.join(format!("{i}.txt"))).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(100_000 + i * 60)).unwrap();
    }
    for (name, attr) in [("hidden", FILE_ATTRIBUTE_HIDDEN), ("system", FILE_ATTRIBUTE_SYSTEM)] {
        fs::OpenOptions::new().write(true).create_new(true).attributes(attr.0).open(root.join(name)).unwrap();
    }
    let entries = read(path, || true).unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(read(path, || true).is_none());
    assert_eq!(entries.len(), 100);
    assert!(entries[0].path.ends_with(r"\102.txt"));
    assert!(entries[99].path.ends_with(r"\3.txt"));
    assert!(entries[0].icon.is_some());
}

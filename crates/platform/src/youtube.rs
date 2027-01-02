//! Chrome native messaging. The bar owns a user-only, local pipe for the selected track.
//! No network listener, files, audio or window capture.
use std::{
    fs::{File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::FromRawHandle},
    path::{Path, PathBuf},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use pilune_core::data::Pic;
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        Storage::FileSystem::SECURITY_ANONYMOUS,
        System::{Console::*, Registry::*},
    },
    core::HSTRING,
};
use crate::hooks::pipe;

pub const ORIGIN: &str = "chrome-extension://kdmfjcdlechkdpohcbgbpmbmfddclekh/";
/// The longer side of a frame, and the most a JPEG of that size may take.
const SIDE: u32 = 640;
const BYTES: usize = 320 * 1024;
/// Where browsers look for the program an extension may talk to. Edge reads the Chrome one too.
const KEYS: [&str; 2] = [
    r"Software\Google\Chrome\NativeMessagingHosts\org.pilune.youtube",
    r"Software\Chromium\NativeMessagingHosts\org.pilune.youtube",
];
const EXTENSION: [(&str, &str); 3] = [
    ("manifest.json", include_str!("../../../tools/youtube/manifest.json")),
    ("player.js", include_str!("../../../tools/youtube/player.js")),
    ("worker.js", include_str!("../../../tools/youtube/worker.js")),
];

/// Holds the extension folder to load in the browser, next to the program it talks to.
pub fn folder(local: &Path) -> PathBuf {
    local.join("youtube")
}

fn host_exe(local: &Path) -> PathBuf {
    folder(local).join("pilune-youtube.exe")
}

pub fn installed() -> bool {
    KEYS.iter().any(|key| {
        // SAFETY: Only asks whether the default value is there.
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(*key), None, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
    })
}

/// For this Windows user only. The browser still asks the person to load the extension.
pub fn install(local: &Path) -> io::Result<()> {
    write(local, &std::env::current_exe()?)?;
    let manifest = HSTRING::from(folder(local).join("host.json").as_os_str());
    for key in KEYS {
        // SAFETY: The value is a UTF-16 string with its closing zero, alive for the call.
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), None, REG_SZ.0, Some(manifest.as_ptr().cast()), (manifest.len() as u32 + 1) * 2)
        }.ok().map_err(io::Error::other)?;
    }
    Ok(())
}

fn write(local: &Path, exe: &Path) -> io::Result<()> {
    let extension = folder(local).join("Pilune YouTube");
    std::fs::create_dir_all(&extension)?;
    for (name, text) in EXTENSION {
        std::fs::write(extension.join(name), text)?;
    }
    // A copy, so a browser that stays connected never locks the bar's own file during an update.
    let host = host_exe(local);
    let old = host.with_extension("old");
    let _ = std::fs::remove_file(&old);
    let _ = std::fs::rename(&host, &old);
    std::fs::copy(exe, &host)?;
    let _ = std::fs::remove_file(&old);
    std::fs::write(folder(local).join("host.json"), serde_json::json!({
        "name": "org.pilune.youtube",
        "description": "Pilune YouTube panel",
        "path": host,
        "type": "stdio",
        "allowed_origins": [ORIGIN],
    }).to_string())
}

/// After an update of Pilune, its copy has to follow.
pub fn refresh(local: &Path) {
    let stamp = |path: &Path| path.metadata().and_then(|m| Ok((m.len(), m.modified()?))).ok();
    if let Ok(exe) = std::env::current_exe() && stamp(&exe) != stamp(&host_exe(local)) {
        let _ = write(local, &exe);
    }
}

pub fn remove(local: &Path) {
    for key in KEYS {
        // SAFETY: Only the key made by `install`.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
    }
    // A connected browser still runs the copy. It can move out of the way, so the folder can go.
    let old = std::env::temp_dir().join(format!("pilune-youtube-{}.old", std::process::id()));
    let _ = std::fs::rename(host_exe(local), &old);
    let _ = std::fs::remove_dir_all(folder(local));
    let _ = std::fs::remove_file(&old);
}

fn name(user: &str, title: &str, video: bool) -> String {
    let mut hash = DefaultHasher::new();
    title.trim().to_lowercase().hash(&mut hash);
    format!(r"\\.\pipe\pilune-youtube-{user}-{:x}-{video}", hash.finish())
}

pub struct Receiver {
    _server: pipe::Server,
}

pub fn listen(title: &str, length: u64, video: bool, mut push: impl FnMut(u64, Option<Pic>) + Send + 'static) -> Option<Receiver> {
    let path = name(&pipe::user().ok()?, title, video);
    let server = pipe::listen_sized(&path, if video { BYTES + 16 } else { 16 }, move |data| {
        let Some((head, picture)) = data.split_at_checked(16) else { return };
        let at = u64::from_le_bytes(head[..8].try_into().unwrap());
        let duration = u64::from_le_bytes(head[8..].try_into().unwrap());
        if duration == 0 || at > duration || (length > 0 && duration.abs_diff(length) > 1500) { return; }
        push(at, if video { crate::icons::decode_wic_bytes(picture, SIDE) } else { None });
    }).ok()?;
    Some(Receiver { _server: server })
}

#[derive(serde::Deserialize)]
struct Sample {
    title: String,
    artist: String,
    at: u64,
    duration: u64,
    /// JPEG in base64.
    #[serde(default)]
    picture: String,
}

fn forward(user: &str, sample: Sample) -> u8 {
    if sample.title.trim().is_empty() || sample.title.len() > 2048 || sample.artist.len() > 1024
        || sample.at > sample.duration || sample.duration == 0 { return 0; }
    let (_, short) = crate::media::browser_song(&sample.artist, &sample.title);
    for video in [true, false] {
        for title in [sample.title.as_str(), short] {
            let Ok(mut file) = OpenOptions::new().write(true)
                .security_qos_flags(SECURITY_ANONYMOUS.0).open(name(user, title, video)) else { continue };
            if pipe::owner(&file).ok().as_deref() != Some(user) { continue; }
            let mut data = Vec::from(sample.at.to_le_bytes());
            data.extend(sample.duration.to_le_bytes());
            if video && (sample.picture.len() > BYTES / 3 * 4 || STANDARD.decode_vec(&sample.picture, &mut data).is_err()) { return 0; }
            if file.write(&data).ok() == Some(data.len()) { return if video { 2 } else { 1 }; }
        }
    }
    0
}

pub fn host() -> io::Result<()> {
    // Started in its own folder, which then could not be removed.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    // SAFETY: Chrome supplies redirected pipes. This dedicated process owns both until exit.
    let (mut input, mut output) = unsafe {
        let stdin = GetStdHandle(STD_INPUT_HANDLE).map_err(io::Error::other)?;
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE).map_err(io::Error::other)?;
        (File::from_raw_handle(stdin.0), File::from_raw_handle(stdout.0))
    };
    let user = pipe::user().map_err(io::Error::other)?;
    let mut len = [0; 4];
    while input.read_exact(&mut len).is_ok() {
        let size = u32::from_le_bytes(len) as usize;
        if !(2..=512_000).contains(&size) { break; }
        let mut bytes = vec![0; size];
        input.read_exact(&mut bytes)?;
        let mode = forward(&user, serde_json::from_slice(&bytes)?);
        output.write_all(&[1, 0, 0, 0, b'0' + mode])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 × 9 pixels.
    const JPEG: &str = "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsNDhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wAARCAAJABADASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDxXSbjpzXZ6TcdOa4HSu1dnpP8Ne3jM0r66nTw1TXun//Z";

    #[test]
    fn the_copy_for_the_browser_follows_the_program() {
        let local = std::env::temp_dir().join(format!("pilune-youtube-{}", std::process::id()));
        let exe = local.join("new.exe");
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(&exe, "one").unwrap();
        write(&local, &exe).unwrap();
        std::fs::write(&exe, "two!").unwrap();
        write(&local, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(host_exe(&local)).unwrap(), "two!");
        let host: serde_json::Value = serde_json::from_slice(&std::fs::read(folder(&local).join("host.json")).unwrap()).unwrap();
        assert_eq!(host["path"], host_exe(&local).to_str().unwrap());
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(folder(&local).join("Pilune YouTube/manifest.json")).unwrap()).unwrap();
        for script in [&manifest["background"]["service_worker"], &manifest["content_scripts"][0]["js"][0]] {
            assert!(folder(&local).join("Pilune YouTube").join(script.as_str().unwrap()).is_file());
        }
        std::fs::remove_dir_all(&local).unwrap();
    }

    #[test]
    fn youtube_pipe_only_sends_pixels_for_the_open_track() {
        let user = pipe::user().unwrap();
        let title = format!("test-{}", std::process::id());
        let sample = || Sample {
            title: format!("Test artist - {title} (Official Video)"), artist: String::new(),
            at: 4123, duration: 9000, picture: JPEG.into(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        assert_eq!(forward(&user, sample()), 0);
        for video in [false, true] {
            let tx = tx.clone();
            let _server = listen(&title, 9000, video, move |at, pic| tx.send((at, pic)).unwrap()).unwrap();
            assert_eq!(forward(&user, sample()), if video { 2 } else { 1 });
            let (at, pic) = rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
            assert_eq!(at, 4123);
            assert_eq!(pic.is_some(), video);
            if let Some(pic) = pic { assert_eq!((pic.0.w, pic.0.h, pic.0.px[3]), (16, 9, 255)); }
        }
    }
}

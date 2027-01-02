//! Chrome native messaging. The bar owns a user-only, local pipe for the selected track.
//! No network listener, files, audio or window capture.
use std::{
    fs::{File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::FromRawHandle},
    sync::Arc,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use pilune_core::data::{Bitmap, Pic};
use windows::Win32::{Storage::FileSystem::SECURITY_ANONYMOUS, System::Console::*};
use crate::hooks::pipe;

pub const ORIGIN: &str = "chrome-extension://kdmfjcdlechkdpohcbgbpmbmfddclekh/";
const BYTES: usize = 384 * 216 * 4;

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
        if data.len() != 16 && data.len() != BYTES + 16 { return; }
        let at = u64::from_le_bytes(data[..8].try_into().unwrap());
        let duration = u64::from_le_bytes(data[8..16].try_into().unwrap());
        if duration == 0 || at > duration || (length > 0 && duration.abs_diff(length) > 1500) { return; }
        let pic = (video && data.len() > 16).then(|| {
            let mut px = data[16..].to_vec();
            for pixel in px.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            Pic(Arc::new(Bitmap { w: 384, h: 216, px }))
        });
        push(at, pic);
    }).ok()?;
    Some(Receiver { _server: server })
}

#[derive(serde::Deserialize)]
struct Sample {
    title: String,
    artist: String,
    at: u64,
    duration: u64,
    #[serde(default)]
    pixels: String,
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
            if video && !sample.pixels.is_empty()
                && (sample.pixels.len() != BYTES / 3 * 4 || STANDARD.decode_vec(&sample.pixels, &mut data).is_err()
                    || data.len() != BYTES + 16) { return 0; }
            if file.write(&data).ok() == Some(data.len()) { return if video { 2 } else { 1 }; }
        }
    }
    0
}

pub fn host() -> io::Result<()> {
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
    #[test]
    fn youtube_pipe_only_sends_pixels_for_the_open_track() {
        let user = pipe::user().unwrap();
        let title = format!("test-{}", std::process::id());
        let sample = || Sample {
            title: format!("Test artist - {title} (Official Video)"), artist: String::new(),
            at: 4123, duration: 9000, pixels: STANDARD.encode([1, 2, 3].repeat(BYTES / 3)),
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
            if let Some(pic) = pic { assert_eq!(&pic.0.px[..4], &[3, 2, 1, 255]); }
        }
    }
}

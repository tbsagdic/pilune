//! Records an area of one display as an MP4 file. One thread owns everything, and nothing of it is left after it ends.

mod encoder;
mod frame;
mod mf;
mod sound;
#[cfg(test)]
mod tests;
mod tone;
mod video;

use super::capture;
use encoder::Encoder;
pub use frame::Frame;
use mf::Mf;
use pilune_core::data::Rect;
use sound::Sound;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG, ERROR_DISK_FULL};
use windows::Win32::Graphics::{Direct3D11::*, Dxgi::IDXGIDevice, Gdi::HMONITOR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Error, Interface, Result};

/// Media Foundation counts in units of 100 nanoseconds.
const SECOND: i64 = 10_000_000;
/// How often sound is collected, and how often a still picture is written again.
const SOUND_EVERY: Duration = Duration::from_millis(40);
const STILL: i64 = SECOND;
/// The file needs some room to be closed properly, so the recording ends before the disk is full.
const DISK_LEFT: u64 = 300_000_000;
/// Frames waiting for a slow encoder. More would only fill the memory.
const WAITING: u64 = 12;

fn failed() -> Error { Error::from(E_FAIL) }

pub struct Options {
    /// Handle of the display.
    pub display: isize,
    /// Physical pixels, counted from the corner of this display.
    pub area: Rect,
    /// Empty is `Videos\Pilune`.
    pub folder: String,
    pub fps: u32,
    pub pointer: bool,
    pub sound: bool,
    pub microphone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The first picture is in the file.
    Started,
    /// Windows does not let apps use the microphone, or there is none. The recording goes on.
    NoMicrophone,
    NoSound,
    /// The display went away or the disk is almost full. What was recorded is kept.
    Early,
}

enum Event {
    Frame,
    End,
    Gone,
    Pause(bool),
}

/// Dropping it ends the recording and waits until the file is closed.
pub struct Recording {
    tx: mpsc::Sender<Event>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Recording {
    /// `done` gets the finished file. Nothing is left on the disk when nothing could be recorded.
    pub fn start(options: Options, say: impl Fn(News) + Send + 'static, done: impl FnOnce(Result<PathBuf>) + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let worker = thread::Builder::new().name("record".into()).spawn(move || {
            let result = new_file(&options.folder).map_err(|_| E_ACCESSDENIED.into()).and_then(|path| {
                match run(&options, &path, events, &rx, &say) {
                    Ok(()) => Ok(path),
                    Err(e) => { let _ = std::fs::remove_file(&path); Err(e) }
                }
            });
            done(result);
        })?;
        Ok(Self { tx, worker: Some(worker) })
    }

    pub fn pause(&self, paused: bool) { let _ = self.tx.send(Event::Pause(paused)); }

    /// Returns at once. `done` is called when the file is ready.
    pub fn stop(&self) { let _ = self.tx.send(Event::End); }

    /// Windows ends and gives every app a few seconds.
    pub fn close_file(&self) {
        self.stop();
        for _ in 0..400 {
            if self.worker.as_ref().is_none_or(|w| w.is_finished()) { return; }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

/// Reserves a new file, which also shows that the folder can be written to.
fn new_file(folder: &str) -> std::io::Result<PathBuf> {
    let dir = super::store::save_dir(folder, &windows::Win32::UI::Shell::FOLDERID_Videos, "Videos");
    std::fs::create_dir_all(&dir)?;
    let stamp = super::local_stamp_now();
    let mut names = std::iter::once(format!("pilune-{stamp}.mp4")).chain((2..100).map(|n| format!("pilune-{stamp}-{n}.mp4")));
    loop {
        let path = dir.join(names.next().ok_or(std::io::ErrorKind::AlreadyExists)?);
        match std::fs::File::create_new(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            other => return other.map(|_| path),
        }
    }
}

/// Counts only the time that is recorded.
#[derive(Default)]
struct Clock { start: Option<i64>, paused: Option<i64>, lost: i64 }

impl Clock {
    fn now() -> i64 {
        use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
        let (mut count, mut rate) = (0, 1);
        // SAFETY: Two local numbers. These calls cannot fail since Windows XP.
        unsafe {
            let _ = QueryPerformanceCounter(&mut count);
            let _ = QueryPerformanceFrequency(&mut rate);
        }
        (i128::from(count) * i128::from(SECOND) / i128::from(rate.max(1))) as i64
    }

    fn pause(&mut self, value: bool, now: i64) {
        if value { self.paused.get_or_insert(now); } else if let Some(from) = self.paused.take() { self.lost += now - from; }
    }

    fn time(&self, now: i64) -> i64 {
        self.start.map_or(0, |start| (self.paused.unwrap_or(now) - start - self.lost).max(0))
    }
}

/// Chooses the pictures to keep when a display is faster than the recording.
struct Pace { step: i64, due: i64 }

impl Pace {
    fn take(&mut self, time: i64) -> bool {
        // Displays are not exact to the microsecond.
        if time < self.due - self.step / 8 { return false; }
        self.due = if time > self.due + self.step { time } else { self.due } + self.step;
        true
    }
}

fn crop(width: i32, height: i32, r: Rect) -> Result<Rect> {
    let r = Rect { w: r.w & !1, h: r.h & !1, ..r };
    let fits = r.x >= 0 && r.y >= 0 && r.w >= 2 && r.h >= 2 && r.x.saturating_add(r.w) <= width && r.y.saturating_add(r.h) <= height;
    if fits { Ok(r) } else { Err(E_INVALIDARG.into()) }
}

fn disk_left(path: &Path) -> u64 {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let folder = windows::core::HSTRING::from(path.parent().unwrap_or(path).as_os_str());
    let mut free = u64::MAX;
    // SAFETY: The path ends with a zero and lives through the call. On failure the recording just goes on.
    unsafe { let _ = GetDiskFreeSpaceExW(&folder, Some(&mut free), None, None); }
    free
}

fn run(options: &Options, path: &Path, tx: mpsc::Sender<Event>, rx: &mpsc::Receiver<Event>, say: &dyn Fn(News)) -> Result<()> {
    capture::ensure_winrt();
    if !matches!(options.fps, 30 | 60) { return Err(E_INVALIDARG.into()); }
    if disk_left(path) < DISK_LEFT { return Err(ERROR_DISK_FULL.into()); }
    let factory = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    // SAFETY: Windows checks the handle and refuses one that is not a display.
    let item: GraphicsCaptureItem = unsafe { factory.CreateForMonitor(HMONITOR(options.display as _))? };
    let size = item.Size()?;
    let area = crop(size.Width, size.Height, options.area)?;
    let white = crate::screens::screens()?.iter().find(|s| s.handle == options.display).and_then(capture::hdr_white_level);
    let format = if white.is_some() { DirectXPixelFormat::R16G16B16A16Float } else { DirectXPixelFormat::B8G8R8A8UIntNormalized };
    let (device, ctx) = capture::create_d3d_device()?;
    let dxgi: IDXGIDevice = device.cast()?;
    // SAFETY: The same device copies every picture.
    let rt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    let mf = Mf::start()?;
    let mut sound = Sound::open(options.sound, options.microphone);
    for (asked, have, news) in [(options.sound, sound.system(), News::NoSound), (options.microphone, sound.microphone(), News::NoMicrophone)] {
        if asked && !have { say(news); }
    }
    let mut encoder = Encoder::open(&mf, path, area, options.fps, !sound.is_empty(), &device, white)?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, format, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    session.SetIsCursorCaptureEnabled(options.pointer)?;
    let _ = session.SetIsBorderRequired(false);
    let step = SECOND / i64::from(options.fps);
    // Newer versions of Windows then skip the pictures in between by themselves.
    let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { duration: step * 7 / 8 });
    let queued = Arc::new(AtomicBool::new(false));
    let (flag, frames) = (queued.clone(), tx.clone());
    let arrived = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        if !flag.swap(true, Ordering::AcqRel) { let _ = frames.send(Event::Frame); }
        Ok(())
    }))?;
    let closed = item.Closed(&TypedEventHandler::new(move |_, _| {
        let _ = tx.send(Event::Gone);
        Ok(())
    }))?;

    let mut clock = Clock::default();
    let mut pace = Pace { step, due: 0 };
    let mut looked = Clock::now();
    let wait = if sound.is_empty() { Duration::from_millis(500) } else { SOUND_EVERY };
    let mut early = false;
    let result = (|| -> Result<()> {
        session.StartCapture()?;
        loop {
            let event = rx.recv_timeout(wait);
            let now = Clock::now();
            match event {
                Ok(Event::End) | Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(Event::Gone) => { early = true; return Ok(()); }
                Ok(Event::Pause(value)) => clock.pause(value, now),
                Ok(Event::Frame) => {
                    queued.store(false, Ordering::Release);
                    // Two frames can be ready for one message. The newer one is enough.
                    let Ok(mut frame) = pool.TryGetNextFrame() else { continue };
                    while let Ok(newer) = pool.TryGetNextFrame() { frame.Close()?; frame = newer; }
                    let content = frame.ContentSize()?;
                    if !capture::frame_fits((size.Width, size.Height), (content.Width, content.Height)) {
                        // Another resolution or a turned display does not fit into this file.
                        early = true;
                        return Ok(());
                    }
                    // The moment Windows drew it, not the moment this thread woke up.
                    let at = frame.SystemRelativeTime()?.duration.min(now);
                    if clock.start.is_none() && clock.paused.is_none() {
                        clock.start = Some(at);
                        sound.begin();
                        say(News::Started);
                    }
                    let time = clock.time(at);
                    if clock.paused.is_none() && encoder.room() && pace.take(time) {
                        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                        // SAFETY: The frame stays open until the picture is converted.
                        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
                        encoder.frame(&device, &ctx, &texture, area, time)?;
                    }
                    frame.Close()?;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if clock.start.is_none() { continue; }
            let time = clock.time(now);
            if clock.paused.is_none() { encoder.still(time)?; }
            sound.collect(time, clock.paused.is_some(), |pcm, at| encoder.sound(pcm, at))?;
            if now - looked >= SECOND {
                looked = now;
                sound.follow_device();
                if disk_left(path) < DISK_LEFT { early = true; return Ok(()); }
            }
        }
    })();
    let end = clock.time(Clock::now());
    let _ = pool.RemoveFrameArrived(arrived);
    let _ = item.RemoveClosed(closed);
    let _ = session.Close();
    let _ = pool.Close();
    let rest = sound.finish(end, |pcm, at| encoder.sound(pcm, at));
    encoder.finish(end)?;
    if clock.start.is_none() { return Err(result.and(rest).err().unwrap_or_else(failed)); }
    // The file is closed and can be played, even when a later picture failed.
    if early || result.is_err() { say(News::Early); }
    Ok(())
}

/// What to tell the user about a recording that could not start.
pub fn reason(error: &Error) -> &'static str {
    use pilune_core::t;
    match error.code() {
        c if c == ERROR_DISK_FULL.to_hresult() => t!("Ổ đĩa sắp đầy nên chưa quay được", "Not enough free space to record"),
        c if c == E_ACCESSDENIED => t!("Không ghi được vào thư mục lưu video", "Cannot write to the video folder"),
        _ => t!("Không quay được màn hình này", "Could not record this display"),
    }
}

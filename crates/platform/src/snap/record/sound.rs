//! Sound of the PC and the microphone, mixed into one track that follows the clock of the pictures.

use super::SECOND;
use std::collections::VecDeque;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM,
    WAVEFORMATEX, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::Result;

pub(super) const RATE: i64 = 48_000;
/// Sound is written this much later than it was heard, so that a late packet still finds its place.
const LATE: i64 = RATE / 10;
/// Both ears, 16 bits each.
type Sample = [i16; 2];

pub(super) fn samples(time: i64) -> i64 { time * RATE / SECOND }
fn time(samples: i64) -> i64 { samples * SECOND / RATE }

/// Samples of one source that are not written yet. The first one belongs at the place the mixer writes next.
#[derive(Default)]
struct Track(VecDeque<Sample>);

/// Brings sources with gaps and slightly different clocks onto one line.
#[derive(Default)]
struct Mixer { tracks: Vec<Track>, out: i64 }

impl Mixer {
    /// The last of these samples was heard just now.
    fn arrive(&mut self, track: usize, now: i64, new: impl ExactSizeIterator<Item = Sample>) {
        let queue = &mut self.tracks[track].0;
        let end = self.out + (queue.len() + new.len()) as i64;
        // Nothing comes while the PC is silent, so the next sound must not follow right after the last one.
        if end < now - LATE { queue.extend(std::iter::repeat_n([0; 2], (now - end) as usize)); }
        queue.extend(new);
        // A device that runs faster than the clock would drift away from the picture.
        let ahead = self.out + queue.len() as i64 - now;
        if ahead > 2 * LATE { queue.drain(..(ahead as usize).min(queue.len())); }
    }

    fn take(&mut self, until: i64) -> Vec<Sample> {
        let count = (until - self.out).max(0);
        self.out += count;
        (0..count).map(|_| {
            let mut sum = [0i32; 2];
            for track in &mut self.tracks {
                let one = track.0.pop_front().unwrap_or_default();
                for ear in 0..2 { sum[ear] += i32::from(one[ear]); }
            }
            sum.map(|v| v.clamp(i16::MIN.into(), i16::MAX.into()) as i16)
        }).collect()
    }
}

struct Source { microphone: bool, device: String, open: Option<(IAudioClient, IAudioCaptureClient)> }

impl Source {
    fn open(all: &IMMDeviceEnumerator, microphone: bool) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let loopback = if microphone { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
        // SAFETY: Plain COM calls. The format lives through the call, and Windows converts from what the device gives.
        unsafe {
            let device = all.GetDefaultAudioEndpoint(if microphone { eCapture } else { eRender }, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                loopback | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                SECOND,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { microphone, device: name(all, microphone), open: Some((client, capture)) })
        }
    }

    /// Everything heard since the last call.
    fn read(&self, mut each: impl FnMut(&[Sample], bool)) -> Result<()> {
        let Some((_, capture)) = &self.open else { return Ok(()) };
        // SAFETY: Windows lends `count` samples of the chosen format until they are released.
        unsafe {
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                if count > 0 && !data.is_null() {
                    each(std::slice::from_raw_parts(data.cast(), count as usize), flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0);
                }
                capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some((client, _)) = &self.open {
            // SAFETY: Ends our own stream.
            unsafe { let _ = client.Stop(); }
        }
    }
}

/// Identifier of the default device. Empty when there is none.
fn name(all: &IMMDeviceEnumerator, microphone: bool) -> String {
    // SAFETY: The identifier is copied before its memory is given back.
    unsafe {
        let id = all.GetDefaultAudioEndpoint(if microphone { eCapture } else { eRender }, eConsole).and_then(|d| d.GetId());
        id.map_or_else(|_| String::new(), |id| {
            let name = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0.cast()));
            name
        })
    }
}

pub(super) struct Sound { all: Option<IMMDeviceEnumerator>, sources: Vec<Source>, mixer: Mixer }

impl Sound {
    /// Sources that cannot be opened are left out.
    pub(super) fn open(system: bool, microphone: bool) -> Self {
        // SAFETY: COM is ready on this thread.
        let all: Option<IMMDeviceEnumerator> = (system || microphone)
            .then(|| unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()).flatten();
        let sources: Vec<_> = all.iter().flat_map(|all| {
            [(system, false), (microphone, true)].into_iter().filter(|w| w.0).filter_map(|(_, mic)| Source::open(all, mic).ok())
        }).collect();
        let mixer = Mixer { tracks: sources.iter().map(|_| Track::default()).collect(), out: 0 };
        Self { all, sources, mixer }
    }

    pub(super) fn is_empty(&self) -> bool { self.sources.is_empty() }
    pub(super) fn system(&self) -> bool { self.sources.iter().any(|s| !s.microphone) }
    pub(super) fn microphone(&self) -> bool { self.sources.iter().any(|s| s.microphone) }

    /// Forgets what was heard before the first picture.
    pub(super) fn begin(&mut self) {
        for source in &self.sources { let _ = source.read(|_, _| ()); }
    }

    /// Hands out what is ready at `now`. During a pause everything heard is thrown away.
    pub(super) fn collect(&mut self, now: i64, paused: bool, mut write: impl FnMut(&[Sample], i64) -> Result<()>) -> Result<()> {
        let now = samples(now);
        for (i, source) in self.sources.iter_mut().enumerate() {
            let mixer = &mut self.mixer;
            let heard = source.read(|new, silent| {
                if !paused { mixer.arrive(i, now, new.iter().map(|&s| if silent { [0; 2] } else { s })); }
            });
            // The device was unplugged. `follow_device` looks for the next one.
            if heard.is_err() { source.open = None; }
        }
        self.write(now - LATE, &mut write)
    }

    fn write(&mut self, until: i64, write: &mut impl FnMut(&[Sample], i64) -> Result<()>) -> Result<()> {
        let at = self.mixer.out;
        let ready = if self.is_empty() { vec![] } else { self.mixer.take(until) };
        if ready.is_empty() { Ok(()) } else { write(&ready, time(at)) }
    }

    /// Moves to the new default device after headphones were plugged in or pulled out.
    pub(super) fn follow_device(&mut self) {
        let Some(all) = &self.all else { return };
        for source in &mut self.sources {
            if (source.open.is_none() || source.device != name(all, source.microphone)) && let Ok(new) = Source::open(all, source.microphone) {
                *source = new;
            }
        }
    }

    /// The track ends together with the pictures.
    pub(super) fn finish(mut self, end: i64, mut write: impl FnMut(&[Sample], i64) -> Result<()>) -> Result<()> {
        self.write(samples(end), &mut write)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixer(tracks: usize) -> Mixer { Mixer { tracks: (0..tracks).map(|_| Track::default()).collect(), out: 0 } }

    #[test]
    fn a_sound_after_silence_lands_where_it_was_heard() {
        let mut m = mixer(1);
        // Ten milliseconds of sound that end one second after the start.
        m.arrive(0, RATE, vec![[100, -100]; 480].into_iter());
        let all = m.take(RATE + 10);
        assert_eq!(all.len() as i64, RATE + 10);
        let first = all.iter().position(|s| s[0] != 0).unwrap() as i64;
        assert!((first - (RATE - 480)).abs() <= 480, "{first}");
        assert_eq!(all.iter().filter(|s| **s == [100, -100]).count(), 480);
        assert_eq!(all.last(), Some(&[0, 0]));
    }

    #[test]
    fn steady_sound_stays_whole_and_loud_sources_do_not_wrap_around() {
        let mut m = mixer(2);
        let mut all = vec![];
        for turn in 1..=100 {
            let now = turn * 480;
            // Packets come a little early or late, as they do in practice.
            m.arrive(0, now + (turn % 3 - 1) * 200, vec![[30_000, 1]; 480].into_iter());
            m.arrive(1, now, vec![[30_000, 1]; 480].into_iter());
            all.extend(m.take(now - LATE));
        }
        all.extend(m.take(48_000));
        assert_eq!(all.len(), 48_000);
        assert!(all.iter().all(|s| *s == [i16::MAX, 2]));
    }

    #[test]
    fn a_fast_device_does_not_drift_away() {
        let mut m = mixer(1);
        for turn in 1..=3_000i64 {
            m.arrive(0, turn * 480, vec![[1, 1]; 490].into_iter());
            m.take(turn * 480 - LATE);
            let ahead = m.out + m.tracks[0].0.len() as i64 - turn * 480;
            assert!(ahead <= 2 * LATE, "{ahead}");
        }
    }
}

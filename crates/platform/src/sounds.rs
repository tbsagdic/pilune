//! Background sounds made in code: no files, no network. They have their own stream, so no other sound of Pilune stops them.

use pilune_core::msg::{Emit, Event};
use pilune_core::widget::sounds::Sound;
use std::f32::consts::TAU;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

pub const RATE: u32 = 48_000;
/// Fade in and out, so that nothing clicks.
const FADE: f32 = 1.0 / (RATE as f32 * 0.6);

// ---- Synthesis ----

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// -1 to 1.
    fn white(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1 << 23) as f32 - 1.0
    }
    /// 0 to 1.
    fn unit(&mut self) -> f32 {
        self.white().abs()
    }
}

/// White noise with equal power in every octave.
#[derive(Clone, Copy, Default)]
struct Pink([f32; 4]);

impl Pink {
    fn next(&mut self, w: f32) -> f32 {
        let [a, b, c, _] = &mut self.0;
        *a = 0.997_65 * *a + w * 0.099_046;
        *b = 0.963 * *b + w * 0.296_516_4;
        *c = 0.57 * *c + w * 1.052_691_3;
        (*a + *b + *c + w * 0.1848) * 0.16
    }
}

/// One-pole low-pass.
#[derive(Clone, Copy, Default)]
struct Low(f32);

impl Low {
    fn next(&mut self, x: f32, hz: f32) -> f32 {
        self.0 += (x - self.0) * (1.0 - (-TAU * hz / RATE as f32).exp());
        self.0
    }
}

/// A resonant band-pass whose centre can move on every sample.
#[derive(Clone, Copy, Default)]
struct Band(f32, f32);

impl Band {
    fn next(&mut self, x: f32, hz: f32, damp: f32) -> f32 {
        let g = (std::f32::consts::PI * hz / RATE as f32).tan();
        let v1 = (self.0 + g * (x - self.1)) / (1.0 + g * (g + damp));
        let v2 = self.1 + g * v1;
        (self.0, self.1) = (2.0 * v1 - self.0, 2.0 * v2 - self.1);
        v1 * damp
    }
}

/// A value that drifts between random targets.
#[derive(Clone, Copy, Default)]
struct Drift { now: f32, goal: f32, left: u32 }

impl Drift {
    fn next(&mut self, rng: &mut Rng, seconds: f32) -> f32 {
        if self.left == 0 {
            self.goal = rng.unit();
            self.left = (RATE as f32 * seconds * (0.5 + rng.unit())) as u32;
        }
        self.left -= 1;
        self.now += (self.goal - self.now) / (RATE as f32 * seconds * 0.35);
        self.now
    }
}

#[derive(Clone, Copy, Default)]
struct Drip { phase: f32, step: f32, level: f32, fall: f32, pan: f32 }

/// One ear. Both ears get their own noise, which makes the sound wide.
#[derive(Clone, Copy, Default)]
struct Ear { pink: Pink, a: Low, b: Low, c: Low, band: Band, high: Band }

/// Rounds off the rare peaks that the speakers could not play, such as the crest of a big wave.
fn soft(v: f32) -> f32 {
    const KNEE: f32 = 0.6;
    if v.abs() <= KNEE { v } else { v.signum() * (KNEE + (1.0 - KNEE) * ((v.abs() - KNEE) / (1.0 - KNEE)).tanh()) }
}

pub struct Synth {
    sound: Sound,
    rng: Rng,
    ears: [Ear; 2],
    drops: [Drip; 24],
    drift: [Drift; 3],
    at: u64,
}

impl Synth {
    pub fn new(sound: Sound, seed: u64) -> Self {
        Self { sound, rng: Rng(seed | 1), ears: [Ear::default(); 2], drops: [Drip::default(); 24], drift: [Drift { now: 0.5, goal: 0.5, left: 0 }; 3], at: 0 }
    }

    pub fn next_frame(&mut self) -> [f32; 2] {
        self.at += 1;
        let noise = [self.rng.white(), self.rng.white()];
        let out = match self.sound {
            Sound::White => noise.map(|w| w * 0.16),
            Sound::Pink => self.each(noise, |e, w| e.pink.next(w) * 1.15),
            // The second filter takes away the part that only moves the speaker.
            Sound::Brown => self.each(noise, |e, w| {
                let deep = e.a.next(w, 110.0) * 6.2;
                deep - e.b.next(deep, 18.0)
            }),
            Sound::Rain => self.rain(noise),
            Sound::Waves => self.waves(noise),
            Sound::Wind => self.wind(noise),
        };
        out.map(soft)
    }

    fn each(&mut self, noise: [f32; 2], mut f: impl FnMut(&mut Ear, f32) -> f32) -> [f32; 2] {
        let [l, r] = &mut self.ears;
        [f(l, noise[0]), f(r, noise[1])]
    }

    /// A soft hiss that grows and weakens, and single drops in it.
    fn rain(&mut self, noise: [f32; 2]) -> [f32; 2] {
        let heavy = 0.75 + 0.35 * self.drift[0].next(&mut self.rng, 6.0);
        if self.rng.unit() < 70.0 / RATE as f32 && let Some(d) = self.drops.iter_mut().find(|d| d.level < 0.001) {
            let (pitch, size) = (self.rng.unit(), self.rng.unit());
            *d = Drip {
                phase: 0.0,
                step: TAU * (900.0 + 4200.0 * pitch * pitch) / RATE as f32,
                level: 0.015 + 0.10 * size * size * size,
                fall: (-1.0 / (RATE as f32 * (0.003 + 0.012 * self.rng.unit()))).exp(),
                pan: self.rng.unit(),
            };
        }
        let mut out = self.each(noise, |e, w| {
            let p = e.pink.next(w);
            let body = p - e.a.next(p, 320.0);
            e.b.next(body, 7200.0) * 0.95 * heavy + e.c.next(w, 160.0) * 0.25 * heavy
        });
        for d in &mut self.drops {
            if d.level < 0.001 { continue; }
            let s = d.phase.sin() * d.level;
            d.phase += d.step;
            d.step *= 1.000_02;
            d.level *= d.fall;
            out[0] += s * (1.0 - d.pan);
            out[1] += s * d.pan;
        }
        out
    }

    /// Two swells of different length over a low rumble, so the same wave never comes twice.
    fn waves(&mut self, noise: [f32; 2]) -> [f32; 2] {
        let t = self.at as f32 / RATE as f32;
        let swell = |period: f32, shift: f32| {
            let x = (t / period + shift).fract();
            // It rises slowly, breaks, and runs out over the sand.
            if x < 0.38 { (x / 0.38).powi(3) } else { (-(x - 0.38) * 5.2).exp() }
        };
        let side = 0.5 + 0.5 * self.drift[0].next(&mut self.rng, 9.0);
        let (one, two) = (swell(9.5, 0.3), swell(13.7, 0.0));
        let size = [one * side + two * 0.75, one + two * 0.75 * side];
        let mut i = 0;
        self.each(noise, |e, w| {
            let s = size[i].min(1.4);
            i += 1;
            let p = e.pink.next(w);
            let foam = e.b.next(p - e.c.next(p, 180.0), 500.0 + 5200.0 * s * s);
            e.a.next(w, 90.0) * (1.1 + 1.5 * s) + foam * (0.10 + 1.05 * s)
        })
    }

    fn wind(&mut self, noise: [f32; 2]) -> [f32; 2] {
        let gust = self.drift[0].next(&mut self.rng, 3.5);
        let tone = self.drift[1].next(&mut self.rng, 5.0);
        let lean = self.drift[2].next(&mut self.rng, 7.0) * 0.3;
        let strong = 0.18 + gust * gust * 1.15;
        let mut i = 0.0;
        self.each(noise, |e, w| {
            let side = 1.0 - lean * i;
            let hz = 190.0 + 420.0 * tone * (0.4 + gust) + 40.0 * i;
            i += 1.0;
            let p = e.pink.next(w);
            let howl = e.band.next(p, hz, 0.22) * 3.4;
            let whistle = e.high.next(p, hz * 2.7, 0.10) * 1.1 * gust;
            (howl + whistle) * strong * side + e.a.next(w, 140.0) * 0.8 * (0.5 + gust)
        })
    }
}

// ---- Playing ----

#[derive(Clone, Copy, Default, PartialEq)]
struct Want { sound: Option<Sound>, level: f32, quit: bool }

#[derive(Default)]
struct Shared { want: Mutex<Want>, woke: Condvar }

/// Plays nothing and runs nothing until the first sound, and nothing again after the last one.
pub struct Sounds { emit: Emit, run: Option<(Arc<Shared>, JoinHandle<()>)> }

impl Sounds {
    pub fn new(emit: Emit) -> Self { Self { emit, run: None } }

    /// `None` fades out and ends the thread. The volume is 0 to 100.
    pub fn play(&mut self, sound: Option<Sound>, volume: u8) {
        // Loudness follows the square, like a volume knob.
        let level = (f32::from(volume.min(100)) / 100.0).powi(2);
        if let Some((shared, thread)) = &self.run && !thread.is_finished() {
            let mut want = shared.want.lock().unwrap();
            if !want.quit {
                (want.sound, want.level, want.quit) = (sound.or(want.sound), level, sound.is_none());
                shared.woke.notify_all();
                return;
            }
        }
        let Some(sound) = sound else { return };
        let shared = Arc::new(Shared { want: Mutex::new(Want { sound: Some(sound), level, quit: false }), woke: Condvar::new() });
        let (mine, emit) = (shared.clone(), self.emit.clone());
        let before = self.run.take();
        let thread = std::thread::Builder::new().name("background-sounds".into()).spawn(move || {
            // The sound before this one may still be fading out.
            if let Some((_, t)) = before { let _ = t.join(); }
            if wasapi::run(&mine).is_err() {
                emit(Event::SoundsFailed);
            }
        });
        self.run = thread.ok().map(|t| (shared, t));
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        if let Some((shared, thread)) = self.run.take() {
            shared.want.lock().unwrap().quit = true;
            shared.woke.notify_all();
            let _ = thread.join();
        }
    }
}

/// Turns what is wanted into samples: changes of sound and volume glide.
struct Mixer { synth: Option<Synth>, gain: f32, seed: u64 }

impl Mixer {
    fn new() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Self { synth: None, gain: 0.0, seed }
    }

    /// Returns false once the fade-out is over.
    fn fill(&mut self, out: &mut [[f32; 2]], want: Want) -> bool {
        for frame in out {
            let same = self.synth.as_ref().map(|s| s.sound) == want.sound;
            let goal = if want.quit || !same { 0.0 } else { want.level };
            if !same && self.gain <= 0.0 {
                self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                self.synth = want.sound.map(|s| Synth::new(s, self.seed));
            }
            self.gain = if self.gain < goal { (self.gain + FADE).min(goal) } else { (self.gain - FADE).max(goal) };
            *frame = match &mut self.synth {
                Some(s) if self.gain > 0.0 || goal > 0.0 => s.next_frame().map(|v| (v * self.gain).clamp(-1.0, 1.0)),
                _ => [0.0; 2],
            };
        }
        !(want.quit && self.gain <= 0.0)
    }
}

mod wasapi {
    use super::{Mixer, RATE, Shared};
    use crate::icons::ComGuard;
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient,
        IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

    /// Samples ready ahead. Longer saves wake-ups, shorter answers the volume slider sooner.
    const AHEAD: u32 = RATE * 2 / 5;
    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

    struct Output { client: IAudioClient, render: IAudioRenderClient, device: String, frames: u32 }

    fn device(all: &IMMDeviceEnumerator) -> windows::core::Result<(IMMDevice, String)> {
        // SAFETY: Plain COM calls. The identifier is copied before its memory is given back.
        unsafe {
            let device = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = device.GetId()?;
            let name = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0.cast()));
            Ok((device, name))
        }
    }

    fn open(all: &IMMDeviceEnumerator) -> windows::core::Result<Output> {
        let (device, name) = device(all)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // SAFETY: The format lives through the call. Windows converts it to what the device wants.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                i64::from(AHEAD) * 10_000_000 / i64::from(RATE),
                0,
                &format,
                None,
            )?;
            let frames = client.GetBufferSize()?;
            let render = client.GetService()?;
            client.Start()?;
            Ok(Output { client, render, device: name, frames })
        }
    }

    pub(super) fn run(shared: &Shared) -> windows::core::Result<()> {
        let _com = ComGuard::init();
        // SAFETY: COM is ready on this thread until the guard goes.
        let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let mut mixer = Mixer::new();
        let mut output = Some(open(&all)?);
        let mut turn = 0u32;
        loop {
            let want = *shared.want.lock().unwrap();
            let done = match &output {
                // Speakers that were unplugged: try again at leisure, unless nobody wants a sound any more.
                None => { output = open(&all).ok(); want.quit }
                Some(out) => match feed(out, &mut mixer, want) {
                    Ok(more) => !more,
                    Err(_) => { output = None; want.quit }
                },
            };
            if done { break; }
            // The user may have chosen other speakers.
            turn += 1;
            if turn.is_multiple_of(8) && let Some(out) = &output && device(&all).is_ok_and(|(_, now)| now != out.device) {
                output = None;
                continue;
            }
            let wait = Duration::from_millis(if output.is_some() { 180 } else { 1_000 });
            let guard = shared.want.lock().unwrap();
            if *guard == want { drop(shared.woke.wait_timeout(guard, wait).unwrap()); }
        }
        if let Some(out) = output {
            // Let the end of the fade-out be heard.
            std::thread::sleep(Duration::from_millis(u64::from(AHEAD) * 1_000 / u64::from(RATE)));
            // SAFETY: The stream is ours and nothing else uses it.
            unsafe { let _ = out.client.Stop(); }
        }
        Ok(())
    }

    fn feed(out: &Output, mixer: &mut Mixer, want: super::Want) -> windows::core::Result<bool> {
        // SAFETY: `GetBuffer` lends room for exactly `free` frames of two floats until `ReleaseBuffer`.
        unsafe {
            let free = out.frames - out.client.GetCurrentPadding()?;
            if free == 0 { return Ok(true); }
            let room = out.render.GetBuffer(free)?;
            let more = mixer.fill(std::slice::from_raw_parts_mut(room.cast::<[f32; 2]>(), free as usize), want);
            out.render.ReleaseBuffer(free, 0)?;
            Ok(more)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(sound: Sound, seconds: usize) -> Vec<[f32; 2]> {
        let mut s = Synth::new(sound, 7);
        (0..RATE as usize * seconds).map(|_| s.next_frame()).collect()
    }

    fn rms(list: &[[f32; 2]]) -> f32 {
        (list.iter().map(|f| f[0] * f[0]).sum::<f32>() / list.len() as f32).sqrt()
    }

    /// Share of the power below `hz`.
    fn low_share(list: &[[f32; 2]], hz: f32) -> f32 {
        let mut low = [Low::default(); 2];
        let under: f32 = list.iter().map(|f| { let a = low[0].next(f[0], hz); low[1].next(a, hz).powi(2) }).sum();
        under / list.iter().map(|f| f[0] * f[0]).sum::<f32>()
    }

    /// Writes each sound to `PILUNE_OUT` when it is set, for a listener. Nothing is played.
    fn keep(sound: Sound, list: &[[f32; 2]]) {
        let Some(dir) = std::env::var_os("PILUNE_OUT") else { return };
        let bytes: Vec<u8> = list.iter().flatten().flat_map(|v| ((v * 32_000.0) as i16).to_le_bytes()).collect();
        let mut wav = Vec::from(*b"RIFF");
        wav.extend((36 + bytes.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 4).to_le_bytes());
        wav.extend(b"\x04\0\x10\0data");
        wav.extend((bytes.len() as u32).to_le_bytes());
        wav.extend(bytes);
        std::fs::write(std::path::Path::new(&dir).join(format!("sound-{sound:?}.wav")), wav).unwrap();
    }

    #[test]
    fn every_sound_is_even_wide_and_never_clips() {
        for sound in Sound::ALL {
            let list = samples(sound, 30);
            keep(sound, &list);
            let (loud, top) = (rms(&list), list.iter().flatten().fold(0f32, |m, v| m.max(v.abs())));
            let middle = list.iter().map(|f| f[0]).sum::<f32>() / list.len() as f32;
            let together = list.iter().map(|f| f[0] * f[1]).sum::<f32>() / list.len() as f32 / (loud * loud);
            let (deep, half) = (low_share(&list, 200.0), low_share(&list, 2_000.0));
            println!("{sound:?}: loud {loud:.3} top {top:.2} middle {middle:.4} ears {together:.2} under 200 Hz {deep:.2}, under 2 kHz {half:.2}");
            assert!((0.05..0.2).contains(&loud) && top < 1.0 && middle.abs() < 0.01 && together < 0.3, "{sound:?}");
        }
    }

    #[test]
    fn colors_of_noise_differ_and_waves_come_and_go() {
        let share = |s| low_share(&samples(s, 5), 400.0);
        let [brown, pink, white] = [Sound::Brown, Sound::Pink, Sound::White].map(share);
        // The measuring filter itself takes part of what is just below its limit.
        assert!(brown > 0.6 && (0.1..0.6).contains(&pink) && white < 0.05, "{brown} {pink} {white}");
        let waves = samples(Sound::Waves, 40);
        let parts: Vec<f32> = waves.chunks(RATE as usize).map(rms).collect();
        let (low, high) = parts.iter().fold((1f32, 0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(high > low * 2.0, "{parts:?}");
    }

    #[test]
    fn a_change_glides_and_the_end_is_silent() {
        let mut mixer = Mixer::new();
        let mut out = vec![[0f32; 2]; RATE as usize];
        let want = Want { sound: Some(Sound::White), level: 1.0, quit: false };
        assert!(mixer.fill(&mut out, want));
        assert!(rms(&out[..480]) < 0.01 && rms(&out[40_000..]) > 0.05, "fades in");
        assert!(mixer.fill(&mut out, Want { sound: Some(Sound::Brown), ..want }));
        assert!(rms(&out[28_000..29_500]) < 0.03, "silent between two sounds");
        assert!(!mixer.fill(&mut out, Want { sound: Some(Sound::Brown), quit: true, ..want }));
        assert!(out[RATE as usize - 1] == [0.0; 2]);
    }
}

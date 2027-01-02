use super::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::HSTRING;

#[test]
fn areas_are_even_and_stay_on_the_display() {
    let r = |x, y, w, h| Rect { x, y, w, h };
    assert_eq!(crop(1_920, 1_080, r(0, 0, 101, 53)).unwrap(), r(0, 0, 100, 52));
    for bad in [r(1, 0, 1_920, 100), r(-2, 0, 100, 100), r(0, 0, 1, 100), r(0, 1_000, 100, 100), r(i32::MAX, 0, 100, 100)] {
        assert!(crop(1_920, 1_080, bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_pause_takes_no_time() {
    let mut clock = Clock { start: Some(5 * SECOND), ..Default::default() };
    clock.pause(true, 6 * SECOND);
    clock.pause(true, 7 * SECOND);
    assert_eq!(clock.time(9 * SECOND), SECOND);
    clock.pause(false, 10 * SECOND);
    assert_eq!(clock.time(11 * SECOND), 2 * SECOND);
    assert_eq!(Clock::default().time(SECOND), 0);
}

#[test]
fn fast_displays_are_thinned_out_evenly() {
    for (display, fps) in [(60, 30), (60, 60), (144, 60), (144, 30), (59, 30)] {
        let mut pace = Pace { step: SECOND / fps, due: 0 };
        // The moments are a little off, as on a real display.
        let taken: Vec<_> = (0..display * 2).map(|i| i * SECOND / display + [0, 9_000, -7_000][i as usize % 3]).filter(|&t| pace.take(t)).collect();
        assert!((taken.len() as i64 - fps.min(display) * 2).abs() <= 2, "{display} Hz at {fps}: {}", taken.len());
    }
    let mut pace = Pace { step: 10, due: 0 };
    assert!(pace.take(0) && pace.take(500) && !pace.take(503) && pace.take(510), "a long still picture is not caught up");
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}

fn temp(name: &str) -> Temp { Temp(std::env::temp_dir().join(format!("pilune-video-{}-{name}.mp4", std::process::id()))) }

/// Red above blue, larger than the area on every side.
fn picture(device: &ID3D11Device, width: u32, height: u32, hdr: Option<f32>) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        Format: if hdr.is_some() { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM },
        MipLevels: 1,
        ArraySize: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET).0 as u32,
        ..Default::default()
    };
    // Half floats: 4.0 is 0x4400 and 1.0 is 0x3c00.
    let pixel = |top: bool| match hdr {
        Some(_) => if top { 0x3c00_0000_0000_4400u64 } else { 0x3c00_4400_0000_0000 }.to_ne_bytes().to_vec(),
        None => if top { 0xffff_0000u32 } else { 0xff00_00ff }.to_ne_bytes().to_vec(),
    };
    let size = pixel(true).len() as u32;
    let data: Vec<u8> = (0..height).flat_map(|y| pixel(y < height / 2).repeat(width as usize)).collect();
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr().cast(), SysMemPitch: width * size, SysMemSlicePitch: 0 };
    let mut texture = None;
    // SAFETY: Every row of the picture is there.
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)).unwrap() };
    texture.unwrap()
}

#[derive(Debug, Default)]
struct Read { size: (u32, u32), frames: i64, video: i64, audio: i64, loud: i64, top: [u8; 3], bottom: [u8; 3] }

/// Reads the whole file back, without showing or playing anything.
fn read(path: &Path) -> Result<Read> {
    let mut out = Read::default();
    // SAFETY: A synchronous reader. Every buffer is unlocked before it is released.
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs)?;
        for (stream, major, format) in [
            (MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, MFMediaType_Video, MFVideoFormat_RGB32),
            (MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, MFMediaType_Audio, MFAudioFormat_PCM),
        ] {
            let ty = MFCreateMediaType()?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &major)?;
            ty.SetGUID(&MF_MT_SUBTYPE, &format)?;
            let video = major == MFMediaType_Video;
            match reader.SetCurrentMediaType(stream, None, &ty) {
                Err(_) if !video => continue,
                other => other?,
            }
            if video {
                let size = reader.GetCurrentMediaType(stream)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
                out.size = ((size >> 32) as u32, size as u32);
            }
            loop {
                let (mut flags, mut sample) = (0, None);
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { break; }
                let Some(sample) = sample else { continue };
                let end = sample.GetSampleTime()? + sample.GetSampleDuration()?;
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut length) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut length))?;
                let bytes = std::slice::from_raw_parts(data, length as usize);
                if video {
                    let (w, h) = (out.size.0 as usize, out.size.1 as usize);
                    let at = |y: usize| { let i = (y * w + w / 2) * 4; [bytes[i + 2], bytes[i + 1], bytes[i]] };
                    if out.frames == 2 { (out.top, out.bottom) = (at(h / 4), at(h * 3 / 4)); }
                    out.frames += 1;
                    out.video = end;
                } else {
                    out.loud += bytes.as_chunks::<4>().0.iter().filter(|s| i16::from_ne_bytes([s[0], s[1]]).unsigned_abs() > 3_000).count() as i64;
                    out.audio = end;
                }
                buffer.Unlock()?;
            }
        }
    }
    Ok(out)
}

fn cpu_ms() -> u64 {
    use windows::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
    let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: Four writable values and the handle of this process.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user).unwrap() };
    [kernel, user].iter().map(|t| (u64::from(t.dwHighDateTime) << 32) + u64::from(t.dwLowDateTime)).sum::<u64>() / 10_000
}

/// Seconds of a made-up picture with a made-up tone in the second half of every second.
fn round_trip(name: &str, area: Rect, fps: u32, seconds: i64, hdr: Option<f32>, gpu: bool) -> Result<Read> {
    capture::ensure_winrt();
    let file = temp(name);
    let before = (capture::process_memory_bytes(), cpu_ms(), std::time::Instant::now());
    let mf = Mf::start()?;
    let (device, ctx) = capture::create_d3d_device()?;
    let whole = ((area.x * 2 + area.w) as u32, (area.y * 2 + area.h) as u32);
    let source = picture(&device, whole.0, whole.1, hdr);
    let mut encoder = if gpu {
        Encoder::open(&mf, &file.0, area, fps, true, &device, hdr)?
    } else {
        Encoder::with(&mf, &file.0, (area.w as u32, area.h as u32), fps, true, None, hdr)?
    };
    let mut peak = 0;
    let rate = sound::RATE;
    for i in 0..seconds * i64::from(fps) {
        let time = i * SECOND / i64::from(fps);
        encoder.frame(&device, &ctx, &source, area, time)?;
        let (from, to) = (i * rate / i64::from(fps), (i + 1) * rate / i64::from(fps));
        let pcm: Vec<[i16; 2]> = (from..to).map(|n| {
            let loud = n % rate >= rate / 2;
            [if loud { ((n as f32 * 440. * std::f32::consts::TAU / rate as f32).sin() * 12_000.) as i16 } else { 0 }; 2]
        }).collect();
        encoder.sound(&pcm, from * SECOND / rate)?;
        peak = peak.max(capture::process_memory_bytes().0);
        // The real loop drops a picture here. Nothing may stay stuck.
        let from = std::time::Instant::now();
        while !encoder.room() {
            assert!(from.elapsed() < Duration::from_secs(5), "the encoder takes no more pictures");
            thread::sleep(Duration::from_millis(1));
        }
    }
    encoder.finish(seconds * SECOND)?;
    let size = std::fs::metadata(&file.0).unwrap().len();
    eprintln!(
        "{name}: {seconds} s in {:?}, processor {} ms, memory +{} MB, file {} KB",
        before.2.elapsed(), cpu_ms() - before.1, peak.saturating_sub(before.0.0) / 1_048_576, size / 1_024
    );
    let read = read(&file.0);
    eprintln!("{read:?}");
    read
}

fn check(read: &Read, size: (u32, u32), frames: i64, seconds: i64) {
    assert_eq!((read.size, read.frames), (size, frames));
    assert!((read.video - seconds * SECOND).abs() < SECOND / 20, "{}", read.video);
    assert!((read.audio - seconds * SECOND).abs() < SECOND / 10, "{}", read.audio);
    // Half of every second is a tone, most of it above the limit.
    let share = read.loud as f64 / (seconds * sound::RATE) as f64;
    assert!((0.35..0.5).contains(&share), "{share}");
    assert!(read.top[0] > 200 && read.top[2] < 50 && read.bottom[2] > 200 && read.bottom[0] < 50, "{:?} {:?}", read.top, read.bottom);
}

#[test]
#[ignore = "encodes made-up pictures and sound into a temporary file"]
fn files_can_be_played_with_the_right_size_length_colours_and_sound() {
    let area = |w, h| Rect { x: 4, y: 2, w, h };
    check(&round_trip("full", area(1_920, 1_080), 30, 10, None, true).unwrap(), (1_920, 1_080), 300, 10);
    check(&round_trip("small", area(200, 160), 60, 2, None, true).unwrap(), (200, 160), 120, 2);
    check(&round_trip("hdr", area(1_280, 720), 30, 2, Some(2.5), true).unwrap(), (1_280, 720), 60, 2);
    check(&round_trip("processor", area(640, 360), 30, 2, None, false).unwrap(), (640, 360), 60, 2);
    check(&round_trip("wide", area(5_120, 1_440), 30, 2, None, true).unwrap(), (4_096, 1_152), 60, 2);
}

#[test]
#[ignore = "writes more than 4 GB into a temporary file"]
fn files_over_four_gigabytes_can_be_played() {
    capture::ensure_winrt();
    let file = temp("large");
    let mf = Mf::start().unwrap();
    let (device, ctx) = capture::create_d3d_device().unwrap();
    let area = Rect { x: 0, y: 0, w: 3_840, h: 2_160 };
    let mut encoder = Encoder::open(&mf, &file.0, area, 60, false, &device, None).unwrap();
    // Noise that differs in every picture needs every bit the encoder may use.
    let mut seed = 1u32;
    let noise: Vec<_> = (0..4).map(|_| {
        let data: Vec<u32> = (0..3_840 * 2_160).map(|_| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed | 0xff00_0000 }).collect();
        let texture = picture(&device, 3_840, 2_160, None);
        // SAFETY: One whole picture.
        unsafe { ctx.UpdateSubresource(&texture, 0, None, data.as_ptr().cast(), 3_840 * 4, 0) };
        texture
    }).collect();
    let mut i = 0;
    while std::fs::metadata(&file.0).map_or(0, |m| m.len()) < 4_500_000_000 && i < 60 * 900 {
        encoder.frame(&device, &ctx, &noise[i as usize % 4], area, i * SECOND / 60).unwrap();
        while !encoder.room() { thread::sleep(Duration::from_millis(1)); }
        i += 1;
    }
    encoder.finish(i * SECOND / 60).unwrap();
    eprintln!("{i} pictures, {} MB", std::fs::metadata(&file.0).unwrap().len() / 1_000_000);
    let last = last_picture(&file.0).unwrap();
    assert!((last - i * SECOND / 60).abs() < SECOND, "{last}");
}

/// Jumps to the end, which needs the table behind the pictures.
fn last_picture(path: &Path) -> Result<i64> {
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    // SAFETY: A synchronous reader with values that live through each call.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)?;
        let length: PROPVARIANT = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
        let length = i64::try_from(&length)?;
        reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &PROPVARIANT::from(length - SECOND))?;
        let mut end = 0;
        loop {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return Ok(end); }
            if let Some(sample) = sample { end = sample.GetSampleTime()? + sample.GetSampleDuration()?; }
        }
    }
}

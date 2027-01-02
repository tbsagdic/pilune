//! Writes pictures and sound into one MP4 file.

use super::*;
use std::time::Instant;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{GUID, HSTRING, PCWSTR};

pub(super) struct Encoder<'a> {
    mf: &'a Mf,
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    /// Cuts and converts on the GPU. Without it every picture goes through the processor.
    gpu: Option<(video::Processor, Option<tone::Tone>)>,
    white: Option<f32>,
    /// The last picture. How long it stays is known only when the next one comes.
    last: Option<(IMFMediaBuffer, i64)>,
    /// How many pictures may wait, how many are finished, and when that last moved on.
    limit: u64,
    done: (u64, Instant),
    closed: bool,
}

/// Most encoders take at most 4096 pixels and a little more than a 4K picture.
fn fit(area: Rect, longest: f64) -> (u32, u32) {
    let (w, h) = (f64::from(area.w), f64::from(area.h));
    let scale = (longest / w.max(h)).min((9_437_184. / (w * h)).sqrt()).min(1.);
    let even = |v: f64| ((v * scale).round() as u32 & !1).max(2);
    (even(w), even(h))
}

fn video_type(mf: &Mf, size: (u32, u32), fps: u32, format: GUID) -> Result<IMFMediaType> {
    let ty = mf.media_type()?;
    // SAFETY: Every key gets the type of value Windows documents for it.
    unsafe {
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &format)?;
        ty.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(size.0) << 32 | u64::from(size.1))?;
        ty.SetUINT64(&MF_MT_FRAME_RATE, u64::from(fps) << 32 | 1)?;
        ty.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
        ty.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        if format == MFVideoFormat_RGB32 {
            ty.SetUINT32(&MF_MT_DEFAULT_STRIDE, size.0 * 4)?;
            return Ok(ty);
        }
        ty.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        ty.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        ty.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        ty.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        if format == MFVideoFormat_H264 {
            let bits = u64::from(size.0) * u64::from(size.1) * u64::from(fps) / 8;
            ty.SetUINT32(&MF_MT_AVG_BITRATE, bits.clamp(1_000_000, 60_000_000) as u32)?;
            ty.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            // Lets players jump to any place quickly.
            ty.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, fps * 2)?;
        }
    }
    Ok(ty)
}

fn audio_type(mf: &Mf, format: GUID) -> Result<IMFMediaType> {
    let ty = mf.media_type()?;
    let aac = format == MFAudioFormat_AAC;
    // SAFETY: Every key gets the type of value Windows documents for it.
    unsafe {
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &format)?;
        ty.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        ty.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sound::RATE as u32)?;
        ty.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        // 192 kilobits per second.
        ty.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, if aac { 24_000 } else { sound::RATE as u32 * 4 })?;
        if !aac { ty.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?; }
    }
    Ok(ty)
}

impl<'a> Encoder<'a> {
    /// Tries the GPU first, then a smaller picture, and the processor at last.
    pub(super) fn open(
        mf: &'a Mf, path: &Path, area: Rect, fps: u32, sound: bool, device: &ID3D11Device, white: Option<f32>,
    ) -> Result<Self> {
        let full = fit(area, 4_096.);
        let small = fit(area, 1_920.);
        let gpu = |size| Self::with(mf, path, size, fps, sound, Some((device, area)), white);
        gpu(full)
            .or_else(|e| if small == full { Err(e) } else { gpu(small) })
            .or_else(|_| Self::with(mf, path, (area.w as u32, area.h as u32), fps, sound, None, white))
    }

    pub(super) fn with(
        mf: &'a Mf, path: &Path, size: (u32, u32), fps: u32, sound: bool, gpu: Option<(&ID3D11Device, Rect)>, white: Option<f32>,
    ) -> Result<Self> {
        let url = HSTRING::from(path.as_os_str());
        let (mut attrs, mut writer) = (None, None);
        // SAFETY: Every slot starts empty and is checked. The writer keeps its own references.
        unsafe {
            (mf.attributes)(&mut attrs, 4).ok()?;
            let attrs = attrs.ok_or_else(failed)?;
            // Recording must never wait for the encoder. `room` drops pictures instead.
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            if let Some((device, _)) = gpu {
                let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
                let (mut token, mut manager) = (0, None);
                (mf.manager)(&mut token, &mut manager).ok()?;
                let manager = manager.ok_or_else(failed)?;
                manager.ResetDevice(device, token)?;
                attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
                attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            }
            (mf.sink)(PCWSTR(url.as_ptr()), std::ptr::null_mut(), attrs.as_raw(), &mut writer).ok()?;
            let writer = writer.ok_or_else(failed)?;
            let video = writer.AddStream(&video_type(mf, size, fps, MFVideoFormat_H264)?)?;
            let input = if gpu.is_some() { MFVideoFormat_NV12 } else { MFVideoFormat_RGB32 };
            let mut options = None;
            (mf.attributes)(&mut options, 1).ok()?;
            let options = options.ok_or_else(failed)?;
            // The encoder of Windows would otherwise keep many large pictures to look ahead.
            if gpu.is_none() { options.SetUINT32(&CODECAPI_AVLowLatencyMode, 1)?; }
            writer.SetInputMediaType(video, &video_type(mf, size, fps, input)?, &options)?;
            let audio = if sound {
                let audio = writer.AddStream(&audio_type(mf, MFAudioFormat_AAC)?)?;
                writer.SetInputMediaType(audio, &audio_type(mf, MFAudioFormat_PCM)?, None)?;
                Some(audio)
            } else {
                None
            };
            let gpu = match gpu {
                Some((device, area)) => {
                    let ctx = device.GetImmediateContext()?;
                    let tone = white.map(|white| tone::Tone::new(device, area, white)).transpose()?;
                    // The tone step cuts the area out already.
                    let cut = if tone.is_some() { Rect { x: 0, y: 0, ..area } } else { area };
                    let whole = ((cut.x + cut.w) as u32, (cut.y + cut.h) as u32);
                    Some((video::Processor::new(device, &ctx, whole, cut, size, fps)?, tone))
                }
                None => None,
            };
            writer.BeginWriting()?;
            Ok(Self { mf, writer, video, audio, gpu, white, last: None, limit: WAITING, done: (0, Instant::now()), closed: false })
        }
    }

    /// Whether another picture fits. Some encoders collect pictures before the first one comes out,
    /// so more may wait as long as nothing moves.
    pub(super) fn room(&mut self) -> bool {
        let mut stats = MF_SINK_WRITER_STATISTICS { cb: size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
        // SAFETY: The structure is ours and says how large it is.
        if unsafe { self.writer.GetStatistics(self.video, &mut stats) }.is_err() { return true; }
        let (now, ready) = (Instant::now(), stats.qwNumSamplesEncoded);
        let room = stats.qwNumSamplesReceived.saturating_sub(ready) < self.limit;
        if room || ready != self.done.0 {
            self.done = (ready, now);
        } else if now - self.done.1 > Duration::from_millis(250) && self.limit < WAITING * 8 {
            self.limit += WAITING;
            return true;
        }
        room
    }

    pub(super) fn frame(&mut self, device: &ID3D11Device, ctx: &ID3D11DeviceContext, src: &ID3D11Texture2D, area: Rect, time: i64) -> Result<()> {
        let buffer = if let Some((processor, tone)) = &self.gpu {
            let texture = match tone {
                Some(tone) => processor.convert(device, tone.apply(device, ctx, src)?)?,
                None => processor.convert(device, src)?,
            };
            let mut buffer = None;
            // SAFETY: The buffer keeps its own reference to this texture, which holds a single picture.
            unsafe { (self.mf.surface)(&ID3D11Texture2D::IID, texture.as_raw(), 0, 0, &mut buffer).ok()? };
            let buffer = buffer.ok_or_else(failed)?;
            // SAFETY: The length is the one Windows itself computes for this surface.
            unsafe {
                let length = buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?;
                buffer.SetCurrentLength(length)?;
            }
            buffer
        } else {
            let image = capture::read_texture_bgra(device, ctx, &cut(device, ctx, src, area)?, self.white)?;
            self.mf.bytes(&image.px)?
        };
        self.flush(time)?;
        self.last = Some((buffer, time));
        Ok(())
    }

    /// Writes the picture again when nothing on the screen moved for a while, so that the sound never runs far ahead of it.
    pub(super) fn still(&mut self, time: i64) -> Result<()> {
        if let Some((buffer, at)) = &self.last && time - at >= STILL {
            let buffer = buffer.clone();
            self.flush(time)?;
            self.last = Some((buffer, time));
        }
        Ok(())
    }

    fn flush(&mut self, end: i64) -> Result<()> {
        let Some((buffer, time)) = self.last.take() else { return Ok(()) };
        self.write(self.video, &buffer, time, (end - time).max(1))
    }

    pub(super) fn sound(&mut self, pcm: &[[i16; 2]], time: i64) -> Result<()> {
        let Some(audio) = self.audio else { return Ok(()) };
        // SAFETY: Plain numbers without gaps, read for as long as `pcm` lives.
        let bytes = unsafe { std::slice::from_raw_parts(pcm.as_ptr().cast(), size_of_val(pcm)) };
        let buffer = self.mf.bytes(bytes)?;
        self.write(audio, &buffer, time, pcm.len() as i64 * SECOND / sound::RATE)
    }

    fn write(&self, stream: u32, buffer: &IMFMediaBuffer, time: i64, duration: i64) -> Result<()> {
        let mut sample = None;
        // SAFETY: The sample keeps the buffer until the encoder is done with it.
        unsafe {
            (self.mf.sample)(&mut sample).ok()?;
            let sample = sample.ok_or_else(failed)?;
            sample.AddBuffer(buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    /// Closes the file even when the last picture could not be written.
    pub(super) fn finish(mut self, end: i64) -> Result<()> {
        let _ = self.flush(end);
        self.closed = true;
        // SAFETY: Called once, here or in `drop`.
        unsafe { self.writer.Finalize() }
    }
}

impl Drop for Encoder<'_> {
    fn drop(&mut self) {
        // SAFETY: Called once, here or in `finish`.
        if !self.closed { unsafe { let _ = self.writer.Finalize(); } }
    }
}

/// A copy of the area alone.
fn cut(device: &ID3D11Device, ctx: &ID3D11DeviceContext, src: &ID3D11Texture2D, area: Rect) -> Result<ID3D11Texture2D> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: The copy stays inside the source, whose size was read just before.
    unsafe {
        src.GetDesc(&mut desc);
        if (area.x + area.w) as u32 > desc.Width || (area.y + area.h) as u32 > desc.Height { return Err(E_INVALIDARG.into()); }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: area.w as u32,
            Height: area.h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: desc.Format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let mut texture = None;
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = texture.ok_or_else(failed)?;
        let region = D3D11_BOX {
            left: area.x as u32, top: area.y as u32, front: 0,
            right: (area.x + area.w) as u32, bottom: (area.y + area.h) as u32, back: 1,
        };
        ctx.CopySubresourceRegion(&texture, 0, 0, 0, 0, src, 0, Some(&region));
        Ok(texture)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn large_areas_shrink_to_what_encoders_take() {
        let size = |w, h, most| fit(Rect { x: 0, y: 0, w, h }, most);
        assert_eq!(size(1_920, 1_080, 4_096.), (1_920, 1_080));
        assert_eq!(size(3_840, 2_160, 4_096.), (3_840, 2_160));
        assert_eq!(size(5_120, 1_440, 4_096.), (4_096, 1_152));
        let (w, h) = size(5_120, 2_880, 4_096.);
        assert!(w <= 4_096 && u64::from(w) * u64::from(h) <= 9_437_184 && w % 2 == 0 && h % 2 == 0, "{w}x{h}");
        assert_eq!(size(2_160, 3_840, 1_920.), (1_080, 1_920));
    }
}

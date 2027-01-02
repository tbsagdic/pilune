//! Cuts out the area, scales it when the encoder needs that, and converts it to the colours of video. All on the GPU.

use super::*;
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::Common::*;

pub(super) struct Processor {
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    modes: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    out: (u32, u32),
}

impl Processor {
    pub(super) fn new(device: &ID3D11Device, ctx: &ID3D11DeviceContext, size: (u32, u32), area: Rect, out: (u32, u32), fps: u32) -> Result<Self> {
        let video: ID3D11VideoDevice = device.cast()?;
        let context: ID3D11VideoContext1 = ctx.cast()?;
        let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            OutputFrameRate: rate,
            InputWidth: size.0,
            InputHeight: size.1,
            OutputWidth: out.0,
            OutputHeight: out.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: Every object belongs to this device. The rectangle lives through its call.
        unsafe {
            let modes = video.CreateVideoProcessorEnumerator(&desc)?;
            let processor = video.CreateVideoProcessor(&modes, 0)?;
            let cut = RECT { left: area.x, top: area.y, right: area.x + area.w, bottom: area.y + area.h };
            context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&cut));
            context.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // Without this some drivers sharpen the picture or change its colours.
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            context.VideoProcessorSetOutputColorSpace1(&processor, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            Ok(Self { video, context, modes, processor, out })
        }
    }

    pub(super) fn convert(&self, device: &ID3D11Device, src: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: self.out.0,
            Height: self.out.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let input = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
        let output = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
        let (mut texture, mut from, mut to) = (None, None, None);
        // SAFETY: Both views select the only picture of their texture. The input view is released after the call, also when it fails.
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(failed)?;
            self.video.CreateVideoProcessorInputView(src, &self.modes, &input, Some(&mut from))?;
            self.video.CreateVideoProcessorOutputView(&texture, &self.modes, &output, Some(&mut to))?;
            let to = to.ok_or_else(failed)?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(from), ..Default::default() };
            let result = self.context.VideoProcessorBlt(&self.processor, &to, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result?;
            Ok(texture)
        }
    }
}

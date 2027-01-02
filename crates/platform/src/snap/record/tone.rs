//! Turns the picture of an HDR display into normal colours on the GPU, with the same curve as screenshots.

use super::*;
use std::ffi::c_void;
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, PCSTR, s, w};

const SHADER: &str = "
cbuffer Options : register(b0) { int2 corner; float white; float unused; };
Texture2D<float4> source : register(t0);
float4 whole(uint i : SV_VertexID) : SV_Position { return float4(i == 2 ? 3 : -1, i == 1 ? 3 : -1, 0, 1); }
float4 tone(float4 at : SV_Position) : SV_Target {
    float3 light = max(source.Load(int3(int2(at.xy) + corner, 0)).rgb, 0) / white;
    float3 excess = max(light - 0.6, 0);
    float3 mapped = min(light, 0.6) + 0.4 * excess / (0.4 + excess);
    return float4(mapped <= 0.0031308 ? 12.92 * mapped : 1.055 * pow(mapped, 1 / 2.4) - 0.055, 1);
}";

type Compile = unsafe extern "system" fn(
    *const c_void, usize, PCSTR, *const c_void, *mut c_void, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>, *mut Option<ID3DBlob>,
) -> HRESULT;

/// The compiler of Windows, loaded only for this.
struct Compiler(HMODULE, Compile);

impl Compiler {
    fn open() -> Result<Self> {
        // SAFETY: A system library from its own folder. The function has had this signature since its first version.
        unsafe {
            let library = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            match GetProcAddress(library, s!("D3DCompile")) {
                Some(found) => Ok(Self(library, std::mem::transmute::<unsafe extern "system" fn() -> isize, Compile>(found))),
                None => {
                    let _ = FreeLibrary(library);
                    Err(failed())
                }
            }
        }
    }

    fn compile(&self, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
        let mut code = None;
        // SAFETY: The text lives through the call, and the result is copied before it is released.
        unsafe {
            (self.1)(
                SHADER.as_ptr().cast(), SHADER.len(), PCSTR::null(), std::ptr::null(), std::ptr::null_mut(), entry, target, 0, 0,
                &mut code, std::ptr::null_mut(),
            ).ok()?;
            let code = code.ok_or_else(failed)?;
            Ok(std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()).to_vec())
        }
    }
}

impl Drop for Compiler {
    fn drop(&mut self) {
        // SAFETY: Gives back the reference `open` took. No result of the library is left.
        unsafe { let _ = FreeLibrary(self.0); }
    }
}

pub(super) struct Tone {
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    options: ID3D11Buffer,
    view: D3D11_VIEWPORT,
    target: ID3D11Texture2D,
    target_view: ID3D11RenderTargetView,
}

impl Tone {
    pub(super) fn new(device: &ID3D11Device, area: Rect, white: f32) -> Result<Self> {
        let compiler = Compiler::open()?;
        let (vertex_code, pixel_code) = (compiler.compile(s!("whole"), s!("vs_4_0"))?, compiler.compile(s!("tone"), s!("ps_4_0"))?);
        let values = [area.x.to_ne_bytes(), area.y.to_ne_bytes(), white.to_ne_bytes(), [0; 4]];
        let (mut vertex, mut pixel, mut options, mut target, mut target_view) = (None, None, None, None, None);
        // SAFETY: The structures and the sixteen bytes of options live through these calls, and every result is checked.
        unsafe {
            device.CreateVertexShader(&vertex_code, None, Some(&mut vertex))?;
            device.CreatePixelShader(&pixel_code, None, Some(&mut pixel))?;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: 16,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: values.as_ptr().cast(), ..Default::default() };
            device.CreateBuffer(&desc, Some(&data), Some(&mut options))?;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: area.w as u32,
                Height: area.h as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                ..Default::default()
            };
            device.CreateTexture2D(&desc, None, Some(&mut target))?;
            let target = target.ok_or_else(failed)?;
            device.CreateRenderTargetView(&target, None, Some(&mut target_view))?;
            Ok(Self {
                vertex: vertex.ok_or_else(failed)?,
                pixel: pixel.ok_or_else(failed)?,
                options: options.ok_or_else(failed)?,
                view: D3D11_VIEWPORT { Width: area.w as f32, Height: area.h as f32, MaxDepth: 1., ..Default::default() },
                target,
                target_view: target_view.ok_or_else(failed)?,
            })
        }
    }

    pub(super) fn apply(&self, device: &ID3D11Device, ctx: &ID3D11DeviceContext, src: &ID3D11Texture2D) -> Result<&ID3D11Texture2D> {
        let mut source = None;
        // SAFETY: Only objects of this device. The source and the target are released from the context before they are used elsewhere.
        unsafe {
            device.CreateShaderResourceView(src, None, Some(&mut source))?;
            ctx.OMSetRenderTargets(Some(&[Some(self.target_view.clone())]), None);
            ctx.RSSetViewports(Some(&[self.view]));
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vertex, None);
            ctx.PSSetShader(&self.pixel, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.options.clone())]));
            ctx.PSSetShaderResources(0, Some(&[source]));
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
        }
        Ok(&self.target)
    }
}

//! Thin frame around the area that is recorded. Clicks go through it and it is not part of any recording.

use pilune_core::color::Color;
use pilune_core::data::Rect;
use std::sync::Once;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, FillRect, GetUpdateRect, RGN_DIFF, SetWindowRgn, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, LWA_ALPHA, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WM_ERASEBKGND,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Result, w};

pub struct Frame(HWND);

/// The frame lies outside the area and ends at the edges of the display.
fn outer(area: Rect, display: Rect, width: i32) -> Rect {
    let (x, y) = ((area.x - width).max(display.x), (area.y - width).max(display.y));
    let right = (area.x + area.w + width).min(display.x + display.w);
    let bottom = (area.y + area.h + width).min(display.y + display.h);
    Rect { x, y, w: right - x, h: bottom - y }
}

impl Frame {
    /// `None` when the area fills the display, because nothing of the frame could be seen.
    pub fn show(area: Rect, display: Rect, scale: f32, color: Color) -> Result<Option<Self>> {
        Self::open(area, display, scale, color, true)
    }

    fn open(area: Rect, display: Rect, scale: f32, color: Color, visible: bool) -> Result<Option<Self>> {
        static CLASS: Once = Once::new();
        let all = outer(area, display, (3. * scale).round().max(2.) as i32);
        if all == area { return Ok(None); }
        // SAFETY: Our own class and window on this thread. Windows owns the region once `SetWindowRgn` took it.
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                RegisterClassExW(&WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: module,
                    lpszClassName: w!("PiluneRecordFrame"),
                    ..Default::default()
                });
            });
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                style, w!("PiluneRecordFrame"), w!("Pilune"), WS_POPUP, all.x, all.y, all.w, all.h, None, None, Some(module), None,
            )?;
            let this = Self(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, pack(color) as isize);
            let ring = CreateRectRgn(0, 0, all.w, all.h);
            let hole = CreateRectRgn(area.x - all.x, area.y - all.y, area.x - all.x + area.w, area.y - all.y + area.h);
            CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
            let _ = DeleteObject(hole.into());
            if SetWindowRgn(hwnd, Some(ring), false) == 0 { let _ = DeleteObject(ring.into()); }
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            if visible { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); }
            Ok(Some(this))
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: Our own window on the thread that made it.
        unsafe { let _ = DestroyWindow(self.0); }
    }
}

fn pack(c: Color) -> u32 {
    let [r, g, b] = [c.r, c.g, c.b].map(u32::from);
    r | g << 8 | b << 16
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    const WM_PAINT: u32 = 0x000F;
    match msg {
        WM_ERASEBKGND => {
            let mut all = windows::Win32::Foundation::RECT::default();
            // SAFETY: Windows gives the device context in `wp`. The brush lives through the call.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut all);
                let brush = CreateSolidBrush(COLORREF(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32));
                FillRect(windows::Win32::Graphics::Gdi::HDC(wp.0 as _), &all, brush);
                let _ = DeleteObject(brush.into());
            }
            LRESULT(1)
        }
        WM_PAINT => {
            // SAFETY: Erasing already painted everything.
            unsafe {
                let _ = GetUpdateRect(hwnd, None, true);
                let _ = ValidateRect(Some(hwnd), None);
            }
            LRESULT(0)
        }
        // SAFETY: Everything else is left to Windows.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_stays_around_the_area_and_on_its_display() {
        let display = Rect { x: -1920, y: 0, w: 1920, h: 1080 };
        let area = Rect { x: -1000, y: 100, w: 400, h: 300 };
        assert_eq!(outer(area, display, 3), Rect { x: -1003, y: 97, w: 406, h: 306 });
        let corner = Rect { x: -1920, y: 0, w: 400, h: 300 };
        assert_eq!(outer(corner, display, 3), Rect { x: -1920, y: 0, w: 403, h: 303 });
        assert!(Frame::open(display, display, 1., Color::rgb(0xff0000), false).unwrap().is_none());
        assert!(Frame::open(area, display, 1., Color::rgb(0xff0000), false).unwrap().is_some());
    }
}

//! A whole window in its own place while the pointer rests on its preview. Windows draws the live picture, so the window itself is
//! not touched and nothing is captured. It is gone as soon as the [`Peek`] is dropped.

use std::ffi::c_void;

use pilune_core::data::{Rect, WindowId};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmRegisterThumbnail, DwmSetWindowAttribute, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromRect};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, GetWindowPlacement, IsIconic, IsZoomed, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

pub struct Peek {
    host: HWND,
    thumb: isize,
}

impl Peek {
    /// `below` is the window with the previews, which stays on top. `None` for a window that is in front already.
    pub fn show(window: WindowId, below: HWND) -> Option<Self> {
        let source = HWND(window as *mut c_void);
        // SAFETY: Only reads which window is in front.
        if unsafe { GetForegroundWindow() } == source { return None; }
        let (at, round) = place(source)?;
        let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        // SAFETY: The STATIC class is always there, and `Drop` destroys the window.
        let host = unsafe { CreateWindowExW(style, w!("STATIC"), w!(""), WS_POPUP, at.x, at.y, at.w, at.h, None, None, None, None) }.ok()?;
        let mut peek = Self { host, thumb: 0 };
        // SAFETY: The window is ours, and Windows checks the source. The properties are local values.
        unsafe {
            peek.thumb = DwmRegisterThumbnail(host, source).ok()?;
            let all = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                rcDestination: RECT { left: 0, top: 0, right: at.w, bottom: at.h },
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(peek.thumb, &all).ok()?;
            if round {
                let corners = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(host, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corners).cast(), 4);
            }
            SetWindowPos(host, Some(below), at.x, at.y, at.w, at.h, SWP_NOACTIVATE | SWP_SHOWWINDOW).ok()?;
        }
        Some(peek)
    }
}

impl Drop for Peek {
    fn drop(&mut self) {
        // SAFETY: Both belong to this value and are given back once.
        unsafe {
            if self.thumb != 0 { let _ = DwmUnregisterThumbnail(self.thumb); }
            let _ = DestroyWindow(self.host);
        }
    }
}

/// Where the window is, or where it comes back to when it is minimized, and whether its corners are round.
fn place(window: HWND) -> Option<(Rect, bool)> {
    // SAFETY: Only reads the state of the window.
    if !unsafe { IsIconic(window) }.as_bool() {
        // SAFETY: As above.
        let round = !unsafe { IsZoomed(window) }.as_bool();
        return Some((crate::apps::visible_bounds(window)?, round));
    }
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: `p` has its size set and is only filled in.
    unsafe { GetWindowPlacement(window, &mut p) }.ok()?;
    let r = p.rcNormalPosition;
    // SAFETY: Finds the display the window comes back to.
    let screen = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) };
    let (whole, free) = crate::screens::work_of(screen.0 as isize)?;
    if p.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0 { return Some((free, false)); }
    Some((from_work(Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }, whole, free), true))
}

/// Windows counts the place of a minimized window from the corner of the free part of the display, so a bar on top or on the left moves it.
fn from_work(at: Rect, whole: Rect, free: Rect) -> Rect {
    Rect { x: at.x + free.x - whole.x, y: at.y + free.y - whole.y, ..at }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetWindow, GetWindowRect, IsWindow, WS_OVERLAPPEDWINDOW, WS_VISIBLE};

    fn window(style: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE) -> HWND {
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        // SAFETY: A window of this test, far away from every display.
        unsafe { CreateWindowExW(ex, w!("STATIC"), w!(""), style | WS_VISIBLE, -20_000, -20_000, 400, 300, None, None, None, None) }.unwrap()
    }

    #[test]
    fn a_minimized_window_is_shown_below_a_bar_on_top() {
        let whole = Rect { x: 1920, y: 0, w: 1920, h: 1080 };
        let free = Rect { y: 40, h: 1040, ..whole };
        let at = Rect { x: 2000, y: 100, w: 800, h: 600 };
        assert_eq!(from_work(at, whole, free), Rect { y: 140, ..at });
        assert_eq!(from_work(at, whole, whole), at, "no bar, nothing to move");
    }

    #[test]
    fn the_picture_lies_over_its_window_and_under_the_previews() {
        let (source, previews) = (window(WS_OVERLAPPEDWINDOW), window(WS_POPUP));
        let peek = Peek::show(source.0 as WindowId, previews).expect("Windows draws it");
        let host = peek.host;
        let mut r = RECT::default();
        // SAFETY: All windows belong to this test.
        unsafe {
            GetWindowRect(host, &mut r).unwrap();
            let at = place(source).unwrap().0;
            assert_eq!((r.left, r.top, r.right - r.left, r.bottom - r.top), (at.x, at.y, at.w, at.h));
            assert_eq!(GetWindow(previews, GW_HWNDNEXT).unwrap(), host);
            drop(peek);
            assert!(!IsWindow(Some(host)).as_bool(), "gone with its value");
            let _ = DestroyWindow(source);
            assert!(Peek::show(source.0 as WindowId, previews).is_none(), "a closed window has no picture");
            let _ = DestroyWindow(previews);
        }
    }
}

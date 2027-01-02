//! Tiny non-activating pointer targets. Windows tracks the dwell and leave events.
use super::{Item, Queue, Shell};
use pilune_core::{
    config::BlankAction,
    data::Rect,
    msg::{Action, Msg},
};
use std::{cell::Cell, sync::Arc};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Controls::{WM_MOUSEHOVER, WM_MOUSELEAVE},
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEINPUT, SendInput, TME_HOVER, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

struct State {
    mon: usize,
    index: usize,
    tracking: Cell<bool>,
    queue: Arc<Queue>,
}

pub(super) struct Target {
    hwnd: HWND,
    rect: Rect,
    state: Box<State>,
}

impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: Remove the callback on the UI thread before its boxed state is dropped.
        unsafe {
            let _ = RemoveWindowSubclass(self.hwnd, Some(pointer), 1);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn pointer(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Target owns this stable allocation until after the subclass is removed.
    let state = unsafe { &*(data as *const State) };
    match msg {
        // A static control lets the pointer through by default.
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // A press belongs to what lies below, such as the close button of a maximized window.
        WM_LBUTTONDOWN => {
            state.tracking.set(false);
            let press = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_LEFTDOWN, ..Default::default() } },
            };
            // SAFETY: The window is ours and the single input is valid for the call.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
                SendInput(&[press], size_of::<INPUT>() as i32);
                SetTimer(Some(hwnd), 1, 1_000, None);
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            // SAFETY: The window and its one-shot timer are ours.
            unsafe {
                let _ = KillTimer(Some(hwnd), 1);
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE if !state.tracking.get() => {
            let mut request = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_HOVER | TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 350,
            };
            // SAFETY: The request describes this live window and lasts for the call.
            state
                .tracking
                .set(unsafe { TrackMouseEvent(&mut request) }.is_ok());
        }
        WM_MOUSELEAVE => state.tracking.set(false),
        WM_MOUSEHOVER if state.tracking.get() => {
            state
                .queue
                .push(Item::Msg(Msg::Do(state.mon, Action::Corner(state.index))));
        }
        _ => {}
    }
    // SAFETY: Forward the original message unchanged to the static control.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

impl Target {
    fn new(mon: usize, index: usize, rect: Rect, queue: Arc<Queue>) -> windows::core::Result<Self> {
        let state = Box::new(State {
            mon,
            index,
            queue,
            tracking: Cell::new(false),
        });
        // SAFETY: This UI thread owns the popup and its boxed callback data through Drop.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST,
                w!("STATIC"),
                None,
                WS_POPUP,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                None,
                None,
                None,
                None,
            )?;
            let target = Self { hwnd, rect, state };
            SetLayeredWindowAttributes(hwnd, Default::default(), 1, LWA_ALPHA)?;
            SetWindowSubclass(
                hwnd,
                Some(pointer),
                1,
                (&*target.state as *const State) as usize,
            )
            .ok()?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(target)
        }
    }
}

impl Shell {
    pub(super) fn sync_corners(&mut self) {
        if self.app.config.bar.screen_corners.is_empty() {
            self.corners.clear();
            return;
        }
        self.corners.retain(|t| {
            let (m, i) = (t.state.mon, t.state.index);
            self.app.corner_rect(m, i) == Some(t.rect)
                && self.app.corner_action(m, i) != BlankAction::None
        });
        for mon in 0..self.app.monitors.len() {
            for i in 0..4 {
                if !self
                    .corners
                    .iter()
                    .any(|t| t.state.mon == mon && t.state.index == i)
                    && let Some(rect) = self.app.corner_rect(mon, i)
                    && self.app.corner_action(mon, i) != BlankAction::None
                    && let Ok(target) = Target::new(mon, i, rect, self.queue.clone())
                {
                    self.corners.push(target);
                }
            }
        }
    }
}

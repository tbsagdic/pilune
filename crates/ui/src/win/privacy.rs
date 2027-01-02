use super::{Ui, Win};
use std::cell::{Cell, RefCell};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE}};

#[derive(Default)]
pub(super) struct Capture {
    hidden: Cell<bool>,
    windows: RefCell<Vec<(HWND, bool)>>,
}

fn apply(hwnd: HWND, hidden: bool) {
    // SAFETY: The UI thread registers only its own windows and unregisters before destruction.
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, if hidden { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
    }
}

impl Capture {
    pub(super) fn add(&self, main: HWND, art: Option<HWND>) {
        for hwnd in [Some(main), art].into_iter().flatten() {
            self.windows.borrow_mut().push((hwnd, false));
            if self.hidden.get() { apply(hwnd, true); }
        }
    }

    pub(super) fn remove(&self, main: HWND, art: Option<HWND>) {
        self.windows.borrow_mut().retain(|&(hwnd, _)| hwnd != main && Some(hwnd) != art);
    }
}

impl Ui {
    pub fn hide_from_capture(&self, hide: bool) {
        if self.capture.hidden.replace(hide) == hide { return; }
        for (hwnd, private) in self.capture.windows.borrow().clone() {
            if !private { apply(hwnd, hide); }
        }
    }
}

impl<A: Clone + PartialEq + 'static> Win<A> {
    /// A private prompt stays hidden even when the global switch is turned off.
    pub fn private_capture(&self, private: bool) -> windows::core::Result<()> {
        let capture = &self.inner.ui.capture;
        if let Some((_, flag)) = capture.windows.borrow_mut().iter_mut().find(|(h, _)| *h == self.hwnd()) {
            *flag = private;
        }
        let hide = private || capture.hidden.get();
        // SAFETY: This live window belongs to the calling UI thread.
        unsafe { SetWindowDisplayAffinity(self.hwnd(), if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }
    }
}

#[test]
fn capture_affinity_for_existing_and_later_hidden_windows() {
    use windows::{core::w, Win32::{System::StationsAndDesktops::{CloseDesktop, CreateDesktopW, HDESK, SetThreadDesktop}, UI::WindowsAndMessaging::GetWindowDisplayAffinity}};
    // SAFETY: Only the test thread uses this non-interactive desktop.
    let desk = unsafe { CreateDesktopW(w!("PiluneAffinityTest"), None, None, Default::default(), 0x1ff, None).unwrap() };
    let raw = desk.0 as usize;
    let result = std::thread::spawn(move || {
        // SAFETY: This new thread has no windows yet and the desktop remains open until join.
        unsafe { SetThreadDesktop(HDESK(raw as _)).unwrap() };
        let ui = Ui::new().unwrap();
        let first = Win::<usize>::new(&ui, false, |_| {}).unwrap();
        let read = |hwnd| {
            let mut value = 0;
            // SAFETY: The window remains alive and value is writable.
            unsafe { GetWindowDisplayAffinity(hwnd, &mut value).unwrap() };
            value
        };
        assert_eq!(read(first.hwnd()), WDA_NONE.0);
        ui.hide_from_capture(true);
        assert_eq!(read(first.hwnd()), WDA_EXCLUDEFROMCAPTURE.0);
        let later = Win::<usize>::desktop(&ui, |_| {}).unwrap();
        for id in later.widget_windows() { assert_eq!(read(HWND(id as _)), WDA_EXCLUDEFROMCAPTURE.0); }
        ui.hide_from_capture(false);
        assert_eq!(read(first.hwnd()), WDA_NONE.0);
        for id in later.widget_windows() { assert_eq!(read(HWND(id as _)), WDA_NONE.0); }
    }).join();
    // SAFETY: The test thread exited and no windows remain.
    unsafe { CloseDesktop(desk).unwrap() };
    result.unwrap();
}

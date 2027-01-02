//! Cửa sổ lớp phủ chụp màn hình (chọn vùng + vẽ chú thích trực tiếp) và cửa sổ ghim ảnh nổi trên màn hình.

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::{Arc, Mutex, Once, Weak};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use pilune_core::color::{Color, WHITE};
use pilune_core::data::{Bitmap, MonitorInfo, Rect};
use pilune_core::snap::{Editor, MonitorShot, Phase, SelectionState, ToolKind, WindowBox, crop_virtual};
use pilune_core::snap::{OcrLayout, TextSelection, rect_contains, safe_qr_url};
use pilune_core::record::Extras;
use pilune_core::t;
use pilune_platform::{desktop, snap as recognition};
use pilune_ui::Ink;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, InvalidateRect, PAINTSTRUCT,
    SetDIBitsToDevice,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetForegroundWindow, GetWindowRect,
    IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IsWindow, LoadCursorW, RegisterClassExW, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
    CS_DBLCLKS, KillTimer, PostMessageW, SW_SHOWNORMAL, SetTimer, WM_APP, WM_CAPTURECHANGED,
    WM_LBUTTONDBLCLK, WM_TIMER, WM_CHAR, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::core::{HSTRING, w};

use crate::view::snap::{self as snap_view, Bar, Scan, ToolbarCmd, ToolbarHit};

const SNAP_CLASS: windows::core::PCWSTR = w!("PiluneSnapOverlay");
const PIN_CLASS: windows::core::PCWSTR = w!("PiluneSnapPin");
const WM_SCAN_DONE: u32 = WM_APP + 43;
const NOTICE_TIMER: usize = 1;
const VK_A: u16 = 0x41;
const VK_C: u16 = 0x43;
const VK_F: u16 = 0x46;
const VK_S: u16 = 0x53;
const VK_Y: u16 = 0x59;
const VK_Z: u16 = 0x5A;

/// Kết quả khi phiên chụp khép lại.
pub enum SnapOut {
    Cancel,
    Copy(Bitmap),
    Save(Bitmap),
    Pin { bitmap: Bitmap, region: Rect },
    /// In the coordinates of the whole desktop.
    Record(Rect, Extras),
}

type Hear = Rc<dyn Fn(SnapOut)>;

struct PendingScan {
    id: usize,
    result: Mutex<Option<Scan>>,
}

struct ScanJob {
    base: Weak<Bitmap>,
    dest: Weak<PendingScan>,
    window: isize,
    qr: bool,
}

impl ScanJob {
    fn run(self) {
        let Some(base) = self.base.upgrade() else { return };
        if self.dest.strong_count() == 0 { return; }
        let scan = inspect(base, self.qr);
        let Some(dest) = self.dest.upgrade() else { return };
        *dest.result.lock().unwrap() = Some(scan);
        // SAFETY: Chỉ gửi mã lượt quét, không gửi con trỏ. Cửa sổ mới bỏ qua mã cũ
        // kể cả khi Windows tái sử dụng HWND. Khi đóng, kết quả tự huỷ theo Arc.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.window as _)), WM_SCAN_DONE, WPARAM(dest.id), LPARAM(0));
        }
    }

    /// Chỉ có một lớp phủ. Nếu thoát rồi quét lại liên tục, chỉ giữ yêu cầu mới nhất
    /// bên cạnh lượt đang chạy, không tạo thêm luồng hay giữ ảnh cũ trong hàng chờ.
    fn submit(self) -> bool {
        struct Queue {
            running: bool,
            next: Option<ScanJob>,
        }
        static QUEUE: Mutex<Queue> = Mutex::new(Queue { running: false, next: None });
        let mut queue = QUEUE.lock().unwrap();
        if queue.running {
            queue.next = Some(self);
            return true;
        }
        queue.running = std::thread::Builder::new().name("snap-scan".into()).spawn(move || {
            let mut job = self;
            loop {
                job.run();
                let mut queue = QUEUE.lock().unwrap();
                let Some(next) = queue.next.take() else {
                    queue.running = false;
                    break;
                };
                job = next;
            }
        }).is_ok();
        queue.running
    }
}

struct Inspection {
    scan: Scan,
    pending: Option<Arc<PendingScan>>,
    dragging: bool,
    notice: Option<&'static str>,
}

fn inspect(base: Arc<Bitmap>, qr: bool) -> Scan {
    if qr {
        let Some(hits) = recognition::qr::scan_isolated(base) else {
            return Scan::Message(t!("Không thể quét", "Could not scan").into());
        };
        if hits.is_empty() {
            Scan::Message(t!("Không tìm thấy mã QR", "No QR code found").into())
        } else {
            Scan::Qr { hits, active: 0 }
        }
    } else {
        match recognition::recognize(&base) {
            Ok(out) if !out.text.is_empty() => recognized_text(out),
            Ok(_) => Scan::Message(t!("Không tìm thấy chữ", "No text found").into()),
            Err(e) => Scan::Message(e.user_message()),
        }
    }
}

fn recognized_text(out: recognition::OcrOut) -> Scan {
    let layout = OcrLayout { lines: out.lines };
    let full = pilune_core::snap::ocr_full_text(&out.text);
    Scan::Text { layout, selection: None, full }
}

impl Inspection {
    fn start(hwnd: HWND, base: &Arc<Bitmap>, qr: bool) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let pending = Arc::new(PendingScan { id, result: Mutex::new(None) });
        let started = ScanJob {
            base: Arc::downgrade(base),
            dest: Arc::downgrade(&pending),
            window: hwnd.0 as isize,
            qr,
        }.submit();
        let message = if !started {
            t!("Không thể bắt đầu quét", "Could not start scan")
        } else if qr {
            t!("Đang quét QR…", "Scanning QR codes…")
        } else {
            t!("Đang lấy chữ…", "Recognizing text…")
        };
        Self {
            scan: Scan::Message(message.into()),
            pending: started.then_some(pending),
            dragging: false,
            notice: None,
        }
    }

    fn complete(&mut self, id: usize) -> bool {
        let Some(pending) = &self.pending else { return false };
        if id != pending.id { return false; }
        let Some(scan) = pending.result.lock().unwrap().take() else { return false };
        self.pending = None;
        self.scan = scan;
        true
    }

    fn pointer_down(&mut self, x: i32, y: i32, double: bool, shift: bool) {
        self.dragging = false;
        match &mut self.scan {
            Scan::Text { layout, selection, .. } => {
                let Some(index) = layout.hit(x, y) else {
                    *selection = None;
                    return;
                };
                if double {
                    *selection = layout.select_line(index.0);
                } else {
                    let anchor = selection.filter(|_| shift).map_or(index, |s| s.anchor);
                    *selection = Some(TextSelection { anchor, active: index });
                    self.dragging = true;
                }
            }
            Scan::Qr { hits, active } => {
                if let Some(i) = hits.iter().position(|hit| rect_contains(hit.rect, x, y)) {
                    *active = i;
                    self.notice = None;
                }
            }
            Scan::Message(_) => {}
        }
    }

    fn drag(&mut self, x: i32, y: i32) -> bool {
        if self.dragging
            && let Scan::Text { layout, selection: Some(selection), .. } = &mut self.scan
            && let Some(index) = layout.nearest(x, y)
            && selection.active != index
        {
            selection.active = index;
            return true;
        }
        false
    }

    fn payload(&self, all: bool) -> Option<String> {
        match &self.scan {
            Scan::Text { layout, selection: Some(s), .. } if !all => Some(layout.extract(*s)),
            Scan::Text { full, .. } => Some(full.clone()),
            Scan::Qr { hits, active } => Some(hits.get(*active)?.text.clone()),
            Scan::Message(_) => None,
        }
    }
}

struct OverlayState {
    hwnd: HWND,
    shots: Vec<MonitorShot>,
    sel: SelectionState,
    /// Ảnh vùng đã cắt trước khi vẽ chú thích (tạo đúng một lần khi vào `Phase::Editing`).
    base_crop: Option<Arc<Bitmap>>,
    inspection: Option<Inspection>,
    /// What a recording includes. Missing for a picture from the history.
    extras: Option<Extras>,
    /// A video of the area instead of a picture.
    video: bool,
    editor: Editor,
    drawing: bool,
    hovered_cmd: Option<ToolbarCmd>,
    toolbar_hit: Option<ToolbarHit>,
    ink: Rc<Ink>,
    accent: Color,
    on_done: Hear,
}

impl OverlayState {
    fn enter_editing(&mut self) {
        if self.sel.phase == Phase::Editing
            && let Some(region) = self.sel.region
            && self.base_crop.is_none()
        {
            self.base_crop = Some(Arc::new(crop_virtual(&self.shots, region)));
        }
    }

    fn export_bitmap(&mut self) -> Option<(Bitmap, Rect)> {
        self.editor.commit_text();
        let region = self.sel.region?;
        let base = self.base_crop.get_or_insert_with(|| Arc::new(crop_virtual(&self.shots, region)));
        Some((snap_view::render_export(base, &self.editor, &self.ink), region))
    }

    fn toolbar_monitor_index(&self) -> usize {
        let Some(r) = self.sel.region else { return 0 };
        let cx = r.x + r.w / 2;
        let cy = r.y + r.h - 1;
        self.shots
            .iter()
            .position(|s| pilune_core::snap::rect_contains(s.info.rect, cx, cy))
            .or_else(|| {
                self.shots
                    .iter()
                    .position(|s| pilune_core::snap::rect_intersect(s.info.rect, r).is_some())
            })
            .unwrap_or(0)
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
    static PINS: RefCell<HashMap<isize, PinState>> = RefCell::new(HashMap::new());
}

/// Cửa sổ chụp đang mở. Khi thả (`Drop`), toàn bộ ảnh các màn hình và cửa sổ được giải phóng ngay.
pub struct SnapOverlay {
    hwnd: HWND,
    back: HWND,
}

impl SnapOverlay {
    pub fn start(
        shots: Vec<MonitorShot>,
        windows: Vec<WindowBox>,
        ink: Rc<Ink>,
        accent: Color,
        extras: Extras,
        video: bool,
        on_done: impl Fn(SnapOut) + 'static,
    ) -> windows::core::Result<Self> {
        let monitors = shots.iter().map(|s| s.info.clone()).collect();
        let mut sel = SelectionState::new(monitors, windows);
        let mut pt = POINT::default();
        // SAFETY: Chỉ đọc vị trí con trỏ hiện tại để khởi tạo kính lúp và cửa sổ dưới trỏ.
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            sel.pointer_move(pt.x, pt.y);
        }
        Self::open_with(shots, sel, None, ink, accent, true, Some(extras), video, on_done)
    }

    /// Khởi tạo phiên chụp đầy đủ bộ nhớ và cửa sổ nhưng không hiện/cướp focus (dùng cho test đo bộ nhớ).
    pub fn start_hidden(
        shots: Vec<MonitorShot>,
        windows: Vec<WindowBox>,
        ink: Rc<Ink>,
        accent: Color,
        extras: Extras,
        video: bool,
        on_done: impl Fn(SnapOut) + 'static,
    ) -> windows::core::Result<Self> {
        let monitors = shots.iter().map(|s| s.info.clone()).collect();
        let sel = SelectionState::new(monitors, windows);
        Self::open_with(shots, sel, None, ink, accent, false, Some(extras), video, on_done)
    }

    /// Mở lại một ảnh đã chụp (từ pill hoặc thẻ lịch sử) ngay trong chế độ vẽ chú thích.
    pub fn reopen(
        bitmap: Bitmap,
        monitor: MonitorInfo,
        ink: Rc<Ink>,
        accent: Color,
        on_done: impl Fn(SnapOut) + 'static,
    ) -> windows::core::Result<Self> {
        let mr = monitor.rect;
        // Nền tối một màn hình đặt ảnh chụp ở chính giữa để có chỗ cho thanh công cụ bên dưới.
        let mut bg = vec![0u8; (mr.w.max(1) as usize) * (mr.h.max(1) as usize) * 4];
        for p in bg.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[24, 24, 28, 255]);
        }
        let shots = vec![MonitorShot {
            info: monitor.clone(),
            bitmap: Bitmap { w: mr.w.max(1) as u32, h: mr.h.max(1) as u32, px: bg },
        }];
        let bw = (bitmap.w as i32).min(mr.w.max(1));
        let bh = (bitmap.h as i32).min(mr.h.max(1));
        let rx = mr.x + (mr.w - bw) / 2;
        let ry = mr.y + ((mr.h - bh) / 2).max(24);
        let region = Rect { x: rx, y: ry, w: bw, h: bh };
        let mut sel = SelectionState::new(vec![monitor], vec![]);
        sel.phase = Phase::Editing;
        sel.region = Some(region);
        Self::open_with(shots, sel, Some(bitmap), ink, accent, true, None, false, on_done)
    }

    #[allow(clippy::too_many_arguments)]
    fn open_with(
        shots: Vec<MonitorShot>,
        sel: SelectionState,
        base_crop: Option<Bitmap>,
        ink: Rc<Ink>,
        accent: Color,
        visible: bool,
        extras: Option<Extras>,
        video: bool,
        on_done: impl Fn(SnapOut) + 'static,
    ) -> windows::core::Result<Self> {
        static CLASS: Once = Once::new();
        let bounds = sel.bounds;
        if bounds.w <= 0 || bounds.h <= 0 {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }

        // SAFETY: Đăng ký lớp cửa sổ lớp phủ một lần, tạo cửa sổ phủ toàn bộ màn hình ảo theo pixel thật.
        unsafe {
            let hinst = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    style: CS_DBLCLKS,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: hinst,
                    hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                    lpszClassName: SNAP_CLASS,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
            });

            let back = if visible { GetForegroundWindow() } else { HWND::default() };
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SNAP_CLASS,
                w!("Pilune Snap"),
                WS_POPUP,
                bounds.x,
                bounds.y,
                bounds.w,
                bounds.h,
                None,
                None,
                Some(hinst),
                None,
            )?;

            ACTIVE.set(Some(OverlayState {
                hwnd,
                shots,
                sel,
                base_crop: base_crop.map(Arc::new),
                inspection: None,
                extras,
                video,
                editor: Editor::default(),
                drawing: false,
                hovered_cmd: None,
                toolbar_hit: None,
                ink,
                accent,
                on_done: Rc::new(on_done),
            }));

            if visible {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            Ok(Self { hwnd, back })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for SnapOverlay {
    fn drop(&mut self) {
        // Giải phóng ngay toàn bộ ảnh màn hình trong TLS trước khi huỷ cửa sổ.
        ACTIVE.set(None);
        // SAFETY: Cửa sổ thuộc luồng giao diện hiện tại; trả focus về cửa sổ trước đó nếu còn mở.
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.back.0.is_null() && IsWindow(Some(self.back)).as_bool() {
                let _ = SetForegroundWindow(self.back);
            }
        }
    }
}

fn finish(out: SnapOut) {
    if let Some(st) = ACTIVE.take() {
        (st.on_done)(out);
    }
}

fn client_to_virtual(lp: LPARAM, bounds: Rect) -> (i32, i32) {
    let lx = (lp.0 as i32) as i16 as i32;
    let ly = ((lp.0 >> 16) as i32) as i16 as i32;
    (bounds.x + lx, bounds.y + ly)
}

fn key_down(vk: u16) -> bool {
    // SAFETY: Chỉ đọc bit cao của trạng thái phím phụ trên luồng sự kiện.
    unsafe { GetKeyState(i32::from(vk)) < 0 }
}

fn paint_overlay(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: Vẽ từng màn hình bằng một lệnh `SetDIBitsToDevice` top-down để không nhấp nháy.
    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        ACTIVE.with_borrow_mut(|slot| {
            let Some(st) = slot.as_mut() else { return };
            let bounds = st.sel.bounds;
            if st.sel.phase == Phase::Editing {
                st.enter_editing();
                let Some(region) = st.sel.region else { return };
                let Some(base) = &st.base_crop else { return };
                let rendered;
                let annotated = if st.inspection.is_some() || st.video {
                    base.as_ref()
                } else {
                    rendered = snap_view::render_export(base, &st.editor, &st.ink);
                    &rendered
                };
                let tb_mon = st.toolbar_monitor_index();
                let bar = match (&st.inspection, st.extras) {
                    (Some(s), _) => Bar::Scan(&s.scan, s.notice),
                    (_, Some(extras)) if st.video => Bar::Video(extras),
                    (_, extras) => Bar::Draw { record: extras.is_some() },
                };
                st.toolbar_hit = None;
                for (idx, shot) in st.shots.iter().enumerate() {
                    let mr = shot.info.rect;
                    let (bmp, hit) = snap_view::compose_frame(
                        &st.shots,
                        region,
                        annotated,
                        &st.editor,
                        st.hovered_cmd,
                        &st.ink,
                        st.accent,
                        mr,
                        shot.info.scale.max(1.0),
                        idx == tb_mon,
                        bar,
                    );
                    if hit.is_some() {
                        st.toolbar_hit = hit;
                    }
                    blit_bitmap(hdc, mr.x - bounds.x, mr.y - bounds.y, &bmp);
                }
            } else {
                for shot in &st.shots {
                    let mr = shot.info.rect;
                    let bmp = snap_view::compose_selection(
                        &st.shots,
                        &st.sel,
                        &st.ink,
                        st.accent,
                        mr,
                        shot.info.scale.max(1.0),
                        st.video,
                    );
                    blit_bitmap(hdc, mr.x - bounds.x, mr.y - bounds.y, &bmp);
                }
            }
        });
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn blit_bitmap(hdc: windows::Win32::Graphics::Gdi::HDC, x: i32, y: i32, bmp: &Bitmap) {
    if bmp.w == 0 || bmp.h == 0 {
        return;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bmp.w as i32,
            biHeight: -(bmp.h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `bmp.px` chứa đúng `w * h * 4` byte 32bpp top-down khớp `info`.
    unsafe {
        let _ = SetDIBitsToDevice(
            hdc,
            x,
            y,
            bmp.w,
            bmp.h,
            0,
            0,
            0,
            bmp.h,
            bmp.px.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

fn repaint(hwnd: HWND) {
    // SAFETY: Yêu cầu vẽ lại vùng khách không xoá nền.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn show_notice(hwnd: HWND, message: &'static str) {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(st) = slot.as_mut().filter(|s| s.hwnd == hwnd)
            && let Some(scan) = &mut st.inspection
        {
            scan.notice = Some(message);
            // SAFETY: Chỉ báo trong 1,4 giây. WM_TIMER huỷ ngay lần đầu, Esc cũng huỷ.
            unsafe { SetTimer(Some(hwnd), NOTICE_TIMER, 1400, None) };
            repaint(hwnd);
        }
    });
}

fn run_toolbar_cmd(cmd: ToolbarCmd) {
    enum Next {
        Repaint(HWND),
        Finish(SnapOut),
        Clipboard(HWND, String),
        Open(HWND, String),
        Exit(HWND),
    }
    let next = ACTIVE.with_borrow_mut(|slot| {
        let st = slot.as_mut()?;
        match cmd {
            ToolbarCmd::Tool(t) => {
                st.editor.commit_text();
                st.editor.tool = t;
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Color(i) => {
                st.editor.color_idx = i;
                let color = st.editor.color();
                if let Some(t) = &mut st.editor.typing {
                    t.color = color;
                }
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Stroke(sz) => {
                st.editor.stroke = sz;
                if let Some(t) = &mut st.editor.typing {
                    t.size = sz.font_size();
                }
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Undo => {
                st.editor.undo();
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Redo => {
                st.editor.redo();
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Copy => st.export_bitmap().map(|(b, _)| Next::Finish(SnapOut::Copy(b))),
            ToolbarCmd::Save => st.export_bitmap().map(|(b, _)| Next::Finish(SnapOut::Save(b))),
            ToolbarCmd::Ocr | ToolbarCmd::Qr => {
                st.editor.commit_text();
                st.inspection = Some(Inspection::start(st.hwnd, st.base_crop.as_ref()?, cmd == ToolbarCmd::Qr));
                st.toolbar_hit = None;
                st.hovered_cmd = None;
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::ExitScan => {
                st.inspection = None;
                st.toolbar_hit = None;
                st.hovered_cmd = None;
                Some(Next::Exit(st.hwnd))
            }
            ToolbarCmd::SelectAll => {
                if let Scan::Text { layout, selection, .. } = &mut st.inspection.as_mut()?.scan {
                    *selection = layout.select_all();
                }
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::NextQr => {
                let inspection = st.inspection.as_mut()?;
                if let Scan::Qr { hits, active } = &mut inspection.scan {
                    *active = (*active + 1) % hits.len();
                    inspection.notice = None;
                }
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::CopySelection | ToolbarCmd::CopyAll => {
                let payload = st.inspection.as_ref()?.payload(cmd == ToolbarCmd::CopyAll)?;
                Some(Next::Clipboard(st.hwnd, payload))
            }
            ToolbarCmd::OpenLink => {
                let Scan::Qr { hits, active } = &st.inspection.as_ref()?.scan else { return None };
                let url = safe_qr_url(&hits.get(*active)?.text)?;
                Some(Next::Open(st.hwnd, url.to_owned()))
            }
            ToolbarCmd::Pin => st.export_bitmap().map(|(bitmap, region)| Next::Finish(SnapOut::Pin { bitmap, region })),
            ToolbarCmd::Cancel => Some(Next::Finish(SnapOut::Cancel)),
            ToolbarCmd::Video => {
                st.editor.commit_text();
                st.video = !st.video && st.extras.is_some();
                st.toolbar_hit = None;
                st.hovered_cmd = None;
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Sound | ToolbarCmd::Microphone | ToolbarCmd::Pointer => {
                let extras = st.extras.as_mut()?;
                let value = match cmd {
                    ToolbarCmd::Sound => &mut extras.sound,
                    ToolbarCmd::Microphone => &mut extras.microphone,
                    _ => &mut extras.pointer,
                };
                *value = !*value;
                Some(Next::Repaint(st.hwnd))
            }
            ToolbarCmd::Record => Some(Next::Finish(SnapOut::Record(st.sel.region?, st.extras?))),
        }
    });
    match next {
        Some(Next::Repaint(h)) => repaint(h),
        Some(Next::Finish(out)) => finish(out),
        Some(Next::Exit(hwnd)) => {
            // SAFETY: Đang ở luồng giao diện của lớp phủ, kết thúc cả thao tác kéo còn dở.
            unsafe {
                let _ = KillTimer(Some(hwnd), NOTICE_TIMER);
                let _ = ReleaseCapture();
            }
            repaint(hwnd);
        }
        Some(Next::Clipboard(hwnd, payload)) => {
            let message = if desktop::copy(hwnd, &payload).is_ok() {
                t!("Đã chép", "Copied")
            } else {
                t!("Không thể chép", "Copy failed")
            };
            show_notice(hwnd, message);
        }
        Some(Next::Open(hwnd, url)) => {
            let target = HSTRING::from(url.as_str());
            // SAFETY: Chỉ sau khi người dùng bấm mở URL HTTP(S) đã kiểm tra. HSTRING còn sống,
            // không truyền tham số hay dòng lệnh. Không giữ mượn ACTIVE trong khi gọi Shell.
            let result = unsafe { ShellExecuteW(Some(hwnd), w!("open"), &target, None, None, SW_SHOWNORMAL) };
            if result.0 as isize <= 32 {
                show_notice(hwnd, t!("Không mở được liên kết", "Could not open link"));
            }
        }
        None => {}
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SCAN_DONE => {
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(st) = slot.as_mut().filter(|s| s.hwnd == hwnd)
                    && let Some(scan) = &mut st.inspection
                    && scan.complete(wp.0)
                {
                    st.toolbar_hit = None;
                    st.hovered_cmd = None;
                    repaint(hwnd);
                }
            });
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == NOTICE_TIMER => {
            // SAFETY: Bộ hẹn giờ thông báo chỉ thuộc cửa sổ này và chỉ chạy một lần.
            let _ = unsafe { KillTimer(Some(hwnd), NOTICE_TIMER) };
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(scan) = slot.as_mut().and_then(|st| st.inspection.as_mut()) {
                    scan.notice = None;
                    repaint(hwnd);
                }
            });
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(scan) = slot.as_mut().and_then(|st| st.inspection.as_mut()) {
                    scan.dragging = false;
                }
            });
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR => {
            let cursor_id = ACTIVE.with_borrow(|slot| {
                let Some(st) = slot.as_ref() else { return IDC_CROSS };
                if st.hovered_cmd.is_some() {
                    IDC_HAND
                } else if let Some(scan) = &st.inspection {
                    if matches!(scan.scan, Scan::Text { .. }) { IDC_IBEAM } else { IDC_ARROW }
                } else if st.sel.phase == Phase::Editing && st.editor.tool == ToolKind::Text && !st.video {
                    IDC_IBEAM
                } else {
                    IDC_CROSS
                }
            });
            // SAFETY: Đặt con trỏ chuẩn của Windows theo vùng đang trỏ.
            unsafe {
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    SetCursor(Some(cur));
                }
            }
            return LRESULT(1);
        }
        WM_PAINT => {
            paint_overlay(hwnd);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let need = ACTIVE.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let (vx, vy) = client_to_virtual(lp, st.sel.bounds);
                if st.sel.phase == Phase::Selecting {
                    st.sel.pointer_move(vx, vy);
                    return Some(st.hwnd);
                }
                if let Some(scan) = &mut st.inspection
                    && scan.dragging
                    && let Some(r) = st.sel.region
                {
                    return scan.drag(vx - r.x, vy - r.y).then_some(st.hwnd);
                }
                if st.drawing
                    && let Some(r) = st.sel.region
                {
                    st.editor.pointer_move((vx - r.x) as f32, (vy - r.y) as f32);
                    return Some(st.hwnd);
                }
                let next_hover = st.toolbar_hit.as_ref().and_then(|tb| tb.hit_at(vx, vy));
                if next_hover != st.hovered_cmd {
                    st.hovered_cmd = next_hover;
                    return Some(st.hwnd);
                }
                None
            });
            if let Some(h) = need {
                repaint(h);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            enum Action {
                CaptureAndPaint(HWND),
                Toolbar(ToolbarCmd),
                Repaint(HWND),
            }
            let act = ACTIVE.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let (vx, vy) = client_to_virtual(lp, st.sel.bounds);
                if st.sel.phase == Phase::Selecting {
                    st.sel.pointer_down(vx, vy);
                    return Some(Action::CaptureAndPaint(st.hwnd));
                }
                if let Some(tb) = &st.toolbar_hit
                    && tb.contains(vx, vy)
                {
                    return tb.hit_at(vx, vy).map(Action::Toolbar);
                }
                if st.video {
                    // Nothing is drawn on a video, so another drag chooses another area.
                    st.sel.phase = Phase::Selecting;
                    st.sel.region = None;
                    st.base_crop = None;
                    st.toolbar_hit = None;
                    st.sel.pointer_down(vx, vy);
                    return Some(Action::CaptureAndPaint(st.hwnd));
                }
                if let Some(r) = st.sel.region
                    && pilune_core::snap::rect_contains(r, vx, vy)
                {
                    if let Some(scan) = &mut st.inspection {
                        scan.pointer_down(vx - r.x, vy - r.y, msg == WM_LBUTTONDBLCLK, key_down(VK_SHIFT.0));
                        return Some(if scan.dragging { Action::CaptureAndPaint(hwnd) } else { Action::Repaint(hwnd) });
                    }
                    st.editor.pointer_down((vx - r.x) as f32, (vy - r.y) as f32);
                    st.drawing = !matches!(st.editor.tool, ToolKind::Number | ToolKind::Text);
                    return Some(if st.drawing { Action::CaptureAndPaint(st.hwnd) } else { Action::Repaint(st.hwnd) });
                }
                None
            });
            match act {
                Some(Action::CaptureAndPaint(h)) => {
                    // SAFETY: Giữ chuột trong lúc kéo vùng chọn hoặc kéo hình vẽ.
                    unsafe { SetCapture(hwnd) };
                    repaint(h);
                }
                Some(Action::Toolbar(cmd)) => run_toolbar_cmd(cmd),
                Some(Action::Repaint(h)) => repaint(h),
                None => {}
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let need = ACTIVE.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let (vx, vy) = client_to_virtual(lp, st.sel.bounds);
                if st.sel.phase == Phase::Selecting {
                    st.sel.pointer_up(vx, vy);
                    st.enter_editing();
                    return Some(st.hwnd);
                }
                if let Some(scan) = &mut st.inspection {
                    let r = st.sel.region?;
                    let moved = scan.drag(vx - r.x, vy - r.y);
                    scan.dragging = false;
                    return moved.then_some(st.hwnd);
                }
                if st.drawing {
                    st.drawing = false;
                    if let Some(r) = st.sel.region {
                        st.editor.pointer_up((vx - r.x) as f32, (vy - r.y) as f32);
                    }
                    return Some(st.hwnd);
                }
                None
            });
            // SAFETY: Trả chuột sau khi cập nhật từ cuối. WM_CAPTURECHANGED có thể đến đồng bộ.
            let _ = unsafe { ReleaseCapture() };
            if let Some(h) = need {
                repaint(h);
            }
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            finish(SnapOut::Cancel);
            return LRESULT(0);
        }
        WM_CHAR => {
            let need = ACTIVE.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                if st.sel.phase != Phase::Editing || st.editor.typing.is_none() {
                    return None;
                }
                let code = wp.0 as u32;
                let ch = char::from_u32(code)?;
                if !ch.is_control() {
                    st.editor.type_char(ch);
                    return Some(st.hwnd);
                }
                None
            });
            if let Some(h) = need {
                repaint(h);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            let ctrl = key_down(VK_CONTROL.0);
            let shift = key_down(VK_SHIFT.0);

            if ACTIVE.with_borrow(|s| s.as_ref().is_some_and(|st| st.inspection.is_some())) {
                if vk == VK_ESCAPE.0 {
                    run_toolbar_cmd(ToolbarCmd::ExitScan);
                } else if ctrl && vk == VK_A {
                    run_toolbar_cmd(ToolbarCmd::SelectAll);
                } else if ctrl && vk == VK_C {
                    run_toolbar_cmd(ToolbarCmd::CopySelection);
                }
                return LRESULT(0);
            }

            // Khi đang gõ chữ trên ảnh: Enter xác nhận chữ, Esc huỷ ô chữ, Backspace xoá ký tự cuối.
            let typing = ACTIVE.with_borrow(|s| s.as_ref().is_some_and(|st| st.editor.typing.is_some()));
            if typing {
                if vk == VK_ESCAPE.0 {
                    let h = ACTIVE.with_borrow_mut(|s| {
                        let st = s.as_mut()?;
                        st.editor.cancel_text();
                        Some(st.hwnd)
                    });
                    if let Some(h) = h {
                        repaint(h);
                    }
                    return LRESULT(0);
                }
                if vk == VK_RETURN.0 {
                    let h = ACTIVE.with_borrow_mut(|s| {
                        let st = s.as_mut()?;
                        st.editor.commit_text();
                        Some(st.hwnd)
                    });
                    if let Some(h) = h {
                        repaint(h);
                    }
                    return LRESULT(0);
                }
                if vk == VK_BACK.0 {
                    let h = ACTIVE.with_borrow_mut(|s| {
                        let st = s.as_mut()?;
                        st.editor.backspace();
                        Some(st.hwnd)
                    });
                    if let Some(h) = h {
                        repaint(h);
                    }
                    return LRESULT(0);
                }
            }

            if vk == VK_ESCAPE.0 {
                finish(SnapOut::Cancel);
                return LRESULT(0);
            }
            let editing = ACTIVE.with_borrow(|s| s.as_ref().is_some_and(|st| st.sel.phase == Phase::Editing));
            if !editing {
                if vk == VK_F {
                    let need = ACTIVE.with_borrow_mut(|slot| {
                        let st = slot.as_mut()?;
                        if st.sel.select_current_monitor() {
                            st.enter_editing();
                            return Some(st.hwnd);
                        }
                        None
                    });
                    if let Some(h) = need {
                        repaint(h);
                    }
                }
                return LRESULT(0);
            }

            if ACTIVE.with_borrow(|s| s.as_ref().is_some_and(|st| st.video)) {
                if vk == VK_RETURN.0 { run_toolbar_cmd(ToolbarCmd::Record); }
                return LRESULT(0);
            }

            if ctrl && vk == VK_Z {
                run_toolbar_cmd(if shift { ToolbarCmd::Redo } else { ToolbarCmd::Undo });
                return LRESULT(0);
            }
            if ctrl && vk == VK_Y {
                run_toolbar_cmd(ToolbarCmd::Redo);
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 || (ctrl && vk == VK_C) {
                run_toolbar_cmd(ToolbarCmd::Copy);
                return LRESULT(0);
            }
            if ctrl && vk == VK_S {
                run_toolbar_cmd(ToolbarCmd::Save);
                return LRESULT(0);
            }
        }
        _ => {}
    }
    // SAFETY: Chuyển tiếp thông điệp khác cho Windows.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

// ---- Ghim ảnh nổi lên màn hình ----

static NEXT_PIN_ID: AtomicU64 = AtomicU64::new(1);

pub enum PinEvent {
    Close(u64),
    Copy(Bitmap),
}

struct PinState {
    id: u64,
    bitmap: Bitmap,
    accent: Color,
    dragging: Option<(POINT, POINT)>,
    hover_close: bool,
    on_event: Rc<dyn Fn(PinEvent)>,
}

impl PinState {
    fn close_rect(&self) -> Rect {
        let sz = 24;
        Rect { x: (self.bitmap.w as i32 - sz - 6).max(2), y: 6, w: sz, h: sz }
    }
}

/// Một ảnh đã ghim nổi trên mọi cửa sổ. Kéo chuột trái để dời, bấm `×`, chuột phải hoặc `Esc` để đóng.
pub struct PinnedSnap {
    pub id: u64,
    hwnd: HWND,
}

impl PinnedSnap {
    pub fn open(
        bitmap: Bitmap,
        at: Rect,
        accent: Color,
        on_event: impl Fn(PinEvent) + 'static,
    ) -> windows::core::Result<Self> {
        static CLASS: Once = Once::new();
        let id = NEXT_PIN_ID.fetch_add(1, Ordering::Relaxed);
        let w = bitmap.w.max(1) as i32;
        let h = bitmap.h.max(1) as i32;

        // SAFETY: Đăng ký lớp cửa sổ ghim một lần rồi tạo cửa sổ nổi không viền theo đúng cỡ ảnh.
        unsafe {
            let hinst = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(pin_wnd_proc),
                    hInstance: hinst,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: PIN_CLASS,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
            });

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PIN_CLASS,
                w!("Pilune Pin"),
                WS_POPUP,
                at.x,
                at.y,
                w,
                h,
                None,
                None,
                Some(hinst),
                None,
            )?;

            PINS.with_borrow_mut(|map| {
                map.insert(
                    hwnd.0 as isize,
                    PinState {
                        id,
                        bitmap,
                        accent,
                        dragging: None,
                        hover_close: false,
                        on_event: Rc::new(on_event),
                    },
                );
            });

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = InvalidateRect(Some(hwnd), None, false);
            Ok(Self { id, hwnd })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for PinnedSnap {
    fn drop(&mut self) {
        PINS.with_borrow_mut(|map| {
            map.remove(&(self.hwnd.0 as isize));
        });
        // SAFETY: Huỷ cửa sổ ghim của chính luồng giao diện này.
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn draw_pin_frame(st: &PinState) -> Bitmap {
    let mut out = Bitmap { w: st.bitmap.w, h: st.bitmap.h, px: st.bitmap.px.clone() };
    let (w, h) = (out.w as i32, out.h as i32);
    let bgr = [st.accent.b, st.accent.g, st.accent.r, 255];
    for x in 0..w {
        for y in [0, 1, h - 2, h - 1].into_iter().filter(|&y| y >= 0 && y < h) {
            let i = ((y as usize) * (out.w as usize) + (x as usize)) * 4;
            out.px[i..i + 4].copy_from_slice(&bgr);
        }
    }
    for y in 0..h {
        for x in [0, 1, w - 2, w - 1].into_iter().filter(|&x| x >= 0 && x < w) {
            let i = ((y as usize) * (out.w as usize) + (x as usize)) * 4;
            out.px[i..i + 4].copy_from_slice(&bgr);
        }
    }
    // Nút đóng tròn ở góc trên phải khi ảnh đủ lớn.
    if w >= 48 && h >= 48 {
        let cr = st.close_rect();
        let cx = cr.x as f32 + cr.w as f32 * 0.5;
        let cy = cr.y as f32 + cr.h as f32 * 0.5;
        let r = cr.w as f32 * 0.5;
        let bg = if st.hover_close { Color::rgb(0xef4444) } else { Color::rgb(0x18181b) };
        for y in cr.y.max(0)..(cr.y + cr.h).min(h) {
            for x in cr.x.max(0)..(cr.x + cr.w).min(w) {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                if dx * dx + dy * dy <= r * r {
                    let i = ((y as usize) * (out.w as usize) + (x as usize)) * 4;
                    let on_x = dx.abs() <= 5.5 && dy.abs() <= 5.5 && ((dx - dy).abs() <= 1.2 || (dx + dy).abs() <= 1.2);
                    let col = if on_x { WHITE } else { bg };
                    out.px[i..i + 4].copy_from_slice(&[col.b, col.g, col.r, 255]);
                }
            }
        }
    }
    out
}

unsafe extern "system" fn pin_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: Vẽ ảnh ghim bằng một lần `SetDIBitsToDevice` top-down.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                PINS.with_borrow(|map| {
                    if let Some(st) = map.get(&key) {
                        let bmp = draw_pin_frame(st);
                        blit_bitmap(hdc, 0, 0, &bmp);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let lx = (lp.0 as i32) as i16 as i32;
            let ly = ((lp.0 >> 16) as i32) as i16 as i32;
            let mut move_to = None;
            let mut dirty = false;
            PINS.with_borrow_mut(|map| {
                let Some(st) = map.get_mut(&key) else { return };
                if let Some((start_cur, start_win)) = st.dragging {
                    let mut cur = POINT::default();
                    // SAFETY: Đọc vị trí con trỏ màn hình khi đang kéo cửa sổ ghim.
                    if unsafe { GetCursorPos(&mut cur) }.is_ok() {
                        move_to = Some((start_win.x + cur.x - start_cur.x, start_win.y + cur.y - start_cur.y));
                    }
                } else {
                    let over = pilune_core::snap::rect_contains(st.close_rect(), lx, ly);
                    if over != st.hover_close {
                        st.hover_close = over;
                        dirty = true;
                    }
                }
            });
            if let Some((nx, ny)) = move_to {
                // SAFETY: Dời cửa sổ ghim của chính luồng này theo con trỏ kéo.
                unsafe {
                    let _ = SetWindowPos(hwnd, None, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            if dirty {
                repaint(hwnd);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let lx = (lp.0 as i32) as i16 as i32;
            let ly = ((lp.0 >> 16) as i32) as i16 as i32;
            let close = PINS.with_borrow_mut(|map| {
                let st = map.get_mut(&key)?;
                if pilune_core::snap::rect_contains(st.close_rect(), lx, ly) {
                    return Some((st.on_event.clone(), st.id));
                }
                let mut cur = POINT::default();
                let mut wr = windows::Win32::Foundation::RECT::default();
                // SAFETY: Đọc vị trí chuột và cửa sổ hiện tại để kéo đi.
                if unsafe { GetCursorPos(&mut cur).is_ok() && GetWindowRect(hwnd, &mut wr).is_ok() } {
                    st.dragging = Some((cur, POINT { x: wr.left, y: wr.top }));
                    // SAFETY: Giữ chuột trong suốt lúc kéo cửa sổ ghim.
                    unsafe { SetCapture(hwnd) };
                }
                None
            });
            if let Some((cb, id)) = close {
                cb(PinEvent::Close(id));
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            // SAFETY: Trả chuột sau khi kéo xong.
            let _ = unsafe { ReleaseCapture() };
            PINS.with_borrow_mut(|map| {
                if let Some(st) = map.get_mut(&key) {
                    st.dragging = None;
                }
            });
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            let cb = PINS.with_borrow(|map| map.get(&key).map(|st| (st.on_event.clone(), st.id)));
            if let Some((cb, id)) = cb {
                cb(PinEvent::Close(id));
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            if vk == VK_ESCAPE.0 {
                let cb = PINS.with_borrow(|map| map.get(&key).map(|st| (st.on_event.clone(), st.id)));
                if let Some((cb, id)) = cb {
                    cb(PinEvent::Close(id));
                }
                return LRESULT(0);
            }
            if vk == VK_C && key_down(VK_CONTROL.0) {
                let cb = PINS.with_borrow(|map| {
                    let st = map.get(&key)?;
                    Some((
                        st.on_event.clone(),
                        Bitmap { w: st.bitmap.w, h: st.bitmap.h, px: st.bitmap.px.clone() },
                    ))
                });
                if let Some((cb, bmp)) = cb {
                    cb(PinEvent::Copy(bmp));
                }
                return LRESULT(0);
            }
        }
        _ => {}
    }
    // SAFETY: Chuyển tiếp thông điệp khác cho Windows.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

#[cfg(test)]
mod scan_tests {
    use super::*;
    use pilune_core::snap::{OcrLineBox, OcrWordBox};

    #[test]
    fn preserves_unboxed_lines_and_rtl_reading_order() {
        let rect = Rect { x: 0, y: 0, w: 50, h: 12 };
        let words = [(30, "שלום"), (0, "עולם")].map(|(x, text)| OcrWordBox {
            text: text.into(), rect: Rect { x, w: 20, ..rect },
        });
        let text = "שלום עולם\r\n2026";
        let scan = recognized_text(recognition::OcrOut {
            text: text.into(), lines: vec![OcrLineBox { rect, words: words.into() }],
            language: "he".into(), words: 3, prominent: None,
        });
        let mut session = Inspection { scan, pending: None, dragging: false, notice: None };
        session.pointer_down(35, 5, false, false);
        assert!(session.drag(-200, 5));
        assert_eq!(session.payload(false).as_deref(), Some("שלום עולם"));
        assert_eq!(session.payload(true).as_deref(), Some(text));
    }

    #[test]
    fn stale_completion_is_ignored_and_click_drag_copy_work_without_clipboard() {
        let word = |x, s: &str| OcrWordBox {
            text: s.into(), rect: Rect { x, y: 5, w: 20, h: 10 },
        };
        let layout = OcrLayout { lines: vec![OcrLineBox {
            rect: Rect { x: 0, y: 5, w: 80, h: 10 },
            words: vec![word(0, "a"), word(30, "b"), word(60, "c")],
        }] };
        let result = Scan::Text { layout, selection: None, full: "a b c".into() };
        let mut session = Inspection {
            scan: Scan::Message(String::new()),
            pending: Some(Arc::new(PendingScan { id: 2, result: Mutex::new(Some(result)) })),
            dragging: false,
            notice: None,
        };
        assert!(!session.complete(1));
        assert_eq!(session.payload(false), None);
        assert!(session.complete(2));
        assert!(!session.complete(2));
        assert_eq!(session.payload(false).as_deref(), Some("a b c"));
        session.pointer_down(35, 10, false, false);
        assert_eq!(session.payload(false).as_deref(), Some("b"));
        assert_eq!(session.payload(true).as_deref(), Some("a b c"));
        assert!(session.drag(-12, 10));
        assert_eq!(session.payload(false).as_deref(), Some("a b"));
        session.pointer_down(70, 10, false, true);
        assert_eq!(session.payload(false).as_deref(), Some("b c"));
        session.pointer_down(40, 10, true, false);
        assert_eq!(session.payload(false).as_deref(), Some("a b c"));
        assert!(!session.drag(35, 10));
    }
}

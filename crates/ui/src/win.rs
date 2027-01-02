//! Cửa sổ `Windows.UI.Composition`, điều phối khung chuyển động lò xo, chuột, phím và IME.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{ManuallyDrop, size_of};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use pilune_core::color::{Color, WHITE};
use pilune_core::data::{GlassBlock, Bitmap, Pic};
use pilune_core::config::Edge;
use pilune_core::msg::{Nav, Sorted, TrayNav};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::System::DispatcherQueueController;
use windows::UI::Color as UiColor;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBackdropBrush, CompositionBitmapInterpolationMode, CompositionBorderMode,
    CompositionBrush, CompositionDrawingSurface, CompositionEffectSourceParameter,
    CompositionGeometricClip, CompositionMappingMode, CompositionNineGridBrush,
    CompositionRoundedRectangleGeometry, CompositionStretch, CompositionSurfaceBrush, Compositor,
    ContainerVisual, DropShadow, ShapeVisual, SpriteVisual, Visual,
};
use windows::Win32::Foundation::{
    DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_FORMATETC, E_INVALIDARG, E_NOTIMPL, GlobalFree, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT,
    OLE_E_ADVISENOTSUPPORTED, POINT, POINTL, RECT, S_OK, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_BORDER_MODE_HARD};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Blend, CLSID_D2D1Border, CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation, CLSID_D2D12DAffineTransform, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
};
use windows::Win32::Graphics::Gdi::{ClientToScreen, 
    CreateRectRgn, DeleteObject, GetMonitorInfoW, HBRUSH, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SetWindowRgn,
};
use windows::Win32::System::Com::{
    DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject, IDataObject_Impl,
    IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
    DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, OleInitialize,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    BHID_DataObject, BHID_SFUIObject, DROPFILES, DragQueryFileW, HDROP, IShellItem, SHCreateItemFromParsingName,
    SHCreateStdEnumFmtEtc,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
    RO_INIT_SINGLETHREADED, RoInitialize,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, GCS_COMPSTR, GCS_RESULTSTR, HIMC, IACE_DEFAULT, ISC_SHOWUICOMPOSITIONWINDOW,
    ImmAssociateContextEx, ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_APPS, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F, VK_F3, VK_F10, VK_HOME, VK_LWIN, VK_RWIN,
    VK_A, VK_C, VK_INSERT, VK_LEFT, VK_MENU, VK_NUMPAD1, VK_NUMPAD9, VK_P, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP, VK_V, VK_X,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HWND_MESSAGE, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZEALL,
    GetWindowRect, HTCAPTION, HTCLIENT, IsIconic, SM_REMOTESESSION, SW_MINIMIZE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
    GetClientRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed, MINMAXINFO,
    NCCALCSIZE_PARAMS, SW_MAXIMIZE, SW_RESTORE, WINDOW_STYLE, WM_GETMINMAXINFO, WS_MAXIMIZEBOX, WS_THICKFRAME,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_WINDOWPOSCHANGED, WS_CAPTION, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_SYSMENU,
    IsWindow, KillTimer, LoadCursorW, LoadIconW, SendMessageW, MA_NOACTIVATE, MSG, PostMessageW, RegisterClassExW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    GetQueueStatus, HTTRANSPARENT, QS_KEY, UNICODE_NOCHAR, WM_ERASEBKGND, WM_IME_COMPOSITION, WM_IME_SETCONTEXT, WM_UNICHAR, WM_NCHITTEST, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOUSEHWHEEL, WM_NCDESTROY, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SYSKEYDOWN,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{AgileReference, BOOL, GUID, HRESULT, HSTRING, Interface, PCWSTR, Ref, h, implement, w};

use crate::hit::{self, Dir, HitTree};
use crate::layer::{self, LAYER_PAD_PX, LayerSet, jump_to, start_scalar_fade, to_ui_color};
use crate::layout::{Laid, RectF, layout};
use crate::node::{Follow, Align, Fill, Gesture, INK, Key, Kick, Kind, Lens, Live, Motion, Node, TextStyle};
use crate::paint::{Ink, draw_layer_to_target, draw_pic_cover, draw_rrect_mask, draw_text_in, solid_brush};
use crate::painter::WarpPainter;
use crate::spring::{Spring, TrackedSpring, TrackedSpring2};
use crate::thumbs::{self, Thumbs};

const HOST_CLASS: PCWSTR = w!("PiluneUiWin");
const LISTENER_CLASS: PCWSTR = w!("PiluneUiDisplayListener");
const TRIM_CLASS: PCWSTR = w!("PiluneUiTrimHost");
const WM_APP_DISPLAY_CHANGE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Thứ đang kéo được thả lên một cửa sổ khác của Pilune: `wparam` là giá trị `carry`, `lparam` là toạ độ màn hình.
const WM_APP_DROP: u32 = WM_APP + 2;
/// Hỏi một cửa sổ khác của Pilune có khung nào ở toạ độ màn hình `lparam` không.
const WM_APP_COVERS: u32 = WM_APP + 3;

type DropHook = Rc<dyn Fn(FileDrop)>;
#[derive(PartialEq)]
pub enum DropSite {
    App(String),
    PinFolder,
}

type DragHook = Rc<dyn Fn(Option<(i32, i32)>) -> Option<DropSite>>;

thread_local! {
    /// Các cửa sổ `Win` đang sống trên luồng này, để thả qua lại giữa thẻ và thanh.
    static HOSTS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static APP_DRAGS: RefCell<HashMap<isize, AppDrag>> = RefCell::new(HashMap::new());
    static DRAG_HOOKS: RefCell<HashMap<isize, DragHook>> = RefCell::new(HashMap::new());
    static DROP_HOOKS: RefCell<HashMap<isize, DropHook>> = RefCell::new(HashMap::new());
}

const TIMER_SETTLE: usize = 1;
const TIMER_TIP: usize = 2;
const TIMER_HIDDEN_DISCARD: usize = 3;
const TIMER_THUMBS: usize = 4;
/// Hết tràng phím mà bộ gõ gửi dồn thì mới vẽ và báo chữ mới ra ngoài.
const TIMER_TYPED: usize = 5;
/// Tự cuộn vùng cuộn chứa các mốc khi đang kéo một món sát mép trên hoặc dưới.
const TIMER_SORT_SCROLL: usize = 6;
mod access;
mod paging;
mod probe;
pub use probe::GlassProbe;
mod resize;
mod region;
mod tilt;
const TIMER_PAGE: usize = 7;
/// Nhấn giữ một nút có [`Node::on_hold`].
const TIMER_HOLD: usize = 8;
const FIRST_FRAME_WAIT: Duration = Duration::from_millis(2);
const TIMER_TRIM: usize = 10;
const HOLD_DELAY_MS: u32 = 500;

const TRIM_DELAY_MS: u32 = 15_000;
const TIP_DELAY_MS: u32 = 400;
const SORT_SCROLL_MS: u32 = 16;
/// Kéo tới sát mép trên hoặc dưới vùng cuộn trong khoảng này thì vùng đó tự cuộn.
const SORT_SCROLL_EDGE: f32 = 36.0;
/// Dải trên cùng của cửa sổ thường, dùng để kéo đi.
const GRIP_H: f32 = 52.0;
/// The smallest a resizable window gets, in pixels.
const MIN_SIZE: (i32, i32) = (480, 320);
const CARRY_THRESHOLD_PX: f32 = 6.0;
/// Kéo một món cách hàng của nó xa hơn chừng này là đã ra khỏi hàng.
const SORT_AWAY: f32 = 64.0;
/// Khung đang được nhấc lên to thêm chừng này.
const LIFT: f32 = 1.05;
/// Dán cả một file vào ô tìm thì chỉ lấy phần đầu.
const PASTE_MAX: usize = 16_000;
/// Con được cuộn tới cách mép khung từng này.
const REVEAL_MARGIN: f32 = 8.0;

static DPI_INIT: Once = Once::new();
static REGISTER_CLASSES: Once = Once::new();

thread_local! {
    static DISPATCHER: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
    static OLE_READY: Cell<bool> = const { Cell::new(false) };
}

fn ensure_ole() -> windows::core::Result<()> {
    OLE_READY.with(|ready| {
        if ready.get() {
            return Ok(());
        }
        // SAFETY: Khởi tạo OLE trên luồng STA hiện tại cho `RegisterDragDrop` và `DoDragDrop`.
        unsafe { OleInitialize(None)? };
        ready.set(true);
        Ok(())
    })
}

fn ensure_dpi_aware() {
    DPI_INIT.call_once(|| {
        // SAFETY: Bật nhận biết DPI từng màn hình V2 cho tiến trình một lần.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    });
}

fn ensure_dispatcher() -> windows::core::Result<()> {
    // Mỗi bài thử chạy trên một luồng riêng. Giữ COM sống đến khi tiến trình thử
    // kết thúc để factory WinRT dùng chung không mất hiệu lực giữa hai luồng.
    #[cfg(test)]
    {
        static KEEP_COM: std::sync::Once = std::sync::Once::new();
        KEEP_COM.call_once(|| {
            // SAFETY: Tăng đúng một lần cho toàn bộ vòng đời tiến trình thử.
            unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.unwrap();
        });
    }
    ensure_dpi_aware();
    DISPATCHER.with(|slot| {
        if slot.borrow().is_some() {
            return Ok(());
        }
        // SAFETY: Khởi tạo WinRT/COM STA trên luồng giao diện hiện tại.
        unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        }
        let _ = ensure_ole();
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        // SAFETY: options.dwSize khớp DispatcherQueueOptions và luồng chưa có DispatcherQueueController.
        let controller = unsafe { CreateDispatcherQueueController(options)? };
        *slot.borrow_mut() = Some(controller);
        Ok(())
    })
}

fn ensure_window_classes() -> windows::core::Result<HINSTANCE> {
    // SAFETY: GetModuleHandleW(None) trả module của tiến trình hiện tại.
    let hmodule = unsafe { GetModuleHandleW(None)? };
    let hinstance: HINSTANCE = hmodule.into();

    REGISTER_CLASSES.call_once(|| {
        // SAFETY: Tải con trỏ mũi tên mặc định của hệ thống.
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };
        // SAFETY: Số 1 là tên của icon trong file chạy. File không có icon thì hàm báo lỗi và dùng icon trống.
        let icon = unsafe { LoadIconW(Some(hinstance), PCWSTR(1 as _)).unwrap_or_default() };

        let host_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(win_wnd_proc),
            hInstance: hinstance,
            hIcon: icon,
            hCursor: cursor,
            hbrBackground: HBRUSH::default(),
            lpszClassName: HOST_CLASS,
            ..Default::default()
        };
        // SAFETY: host_wc có cbSize khớp kích thước struct và lpszClassName là chuỗi tĩnh hợp lệ.
        unsafe {
            RegisterClassExW(&host_wc);
        }

        let listener_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(listener_wnd_proc),
            hInstance: hinstance,
            lpszClassName: LISTENER_CLASS,
            ..Default::default()
        };
        // SAFETY: listener_wc hợp lệ.
        unsafe {
            RegisterClassExW(&listener_wc);
        }

        let trim_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(trim_wnd_proc),
            hInstance: hinstance,
            lpszClassName: TRIM_CLASS,
            ..Default::default()
        };
        // SAFETY: trim_wc hợp lệ.
        unsafe {
            RegisterClassExW(&trim_wc);
        }
    });

    Ok(hinstance)
}

fn glass_supported(build: u32, failed: bool) -> bool {
    build >= 22000 && !failed
}

fn windows_build() -> u32 {
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32;
    }
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: info đúng kích thước và còn hiệu lực đến khi RtlGetVersion trả về.
    if unsafe { RtlGetVersion(&mut info) } == 0 { info.dwBuildNumber } else { 0 }
}

/// The taskbar follows the shell preference. Older profiles may only have the app value.
pub fn windows_light() -> bool {
    [w!("SystemUsesLightTheme"), w!("AppsUseLightTheme")].into_iter().find_map(|name| {
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: Both strings live through the call and the buffer holds one DWORD.
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size))
        }.is_ok().then_some(value != 0)
    }).unwrap_or(false)
}

/// Thứ đang ngăn Windows hiện kính mờ, `None` là dùng được.
pub fn glass_block() -> Option<GlassBlock> {
    glass_block_for(windows_build(), false)
}

fn glass_block_for(build: u32, failed: bool) -> Option<GlassBlock> {
    if !glass_supported(build, failed) {
        return Some(GlassBlock::Unsupported);
    }
    // SAFETY: `GetSystemMetrics(SM_REMOTESESSION)` không cần con trỏ và an toàn mọi lúc.
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        return Some(GlassBlock::Remote);
    }
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: `power` là vùng ghi hợp lệ. `SystemStatusFlag == 1` là đang bật tiết kiệm pin.
    if unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1 {
        return Some(GlassBlock::Saver);
    }
    use windows::Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW},
    };
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: SPI_GETHIGHCONTRAST writes the sized structure supplied here.
    if unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some((&raw mut contrast).cast()), Default::default()) }.is_ok()
        && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
    {
        return Some(GlassBlock::Transparency);
    }
    let mut val = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: Đọc khoá DWORD `EnableTransparency` từ HKCU; không có khoá thì mặc định bật (1).
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut val).cast()),
            Some(&mut size),
        )
    };
    (ok.is_ok() && val == 0).then_some(GlassBlock::Transparency)
}

/// Độ mờ Gaussian Blur mặc định cho lớp kính mờ (DIP).
const GLASS_BLUR_AMOUNT: f32 = 18.0;
/// Thời lượng chuyển màu nền khi đổi chủ đề (200–250 ms).
const THEME_FADE_MS: u64 = 220;

/// Hiệu ứng Gaussian Blur của Direct2D bọc trong `IGraphicsEffect` / `IGraphicsEffectD2D1Interop`
/// để `Windows.UI.Composition` làm mờ trực tiếp `HostBackdropBrush`.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct GlassEffect {
    name: Mutex<HSTRING>,
    blur_amount: f32,
    effect_id: GUID,
    source: AgileReference<IGraphicsEffectSource>,
    second: Option<AgileReference<IGraphicsEffectSource>>,
}

impl IGraphicsEffectSource_Impl for GlassEffect_Impl {}

impl IGraphicsEffect_Impl for GlassEffect_Impl {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(self.name.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    fn SetName(&self, name: &HSTRING) -> windows::core::Result<()> {
        *self.name.lock().unwrap_or_else(|e| e.into_inner()) = name.clone();
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for GlassEffect_Impl {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(self.effect_id)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> windows::core::Result<()> {
        if name.is_null() || index.is_null() || mapping.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: `name` là chuỗi UTF-16 kết thúc NUL do Composition truyền vào; `index` và `mapping` đã kiểm tra khác null.
        let prop = unsafe { name.to_string() }.unwrap_or_default();
        let idx = match prop.as_str() {
            "BlurAmount" => D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
            "Optimization" => D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION.0 as u32,
            "BorderMode" => D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
            _ => return Err(E_INVALIDARG.into()),
        };
        // SAFETY: Con trỏ đầu ra hợp lệ theo hợp đồng COM của `IGraphicsEffectD2D1Interop`.
        unsafe {
            *index = idx;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        if self.effect_id == CLSID_D2D1Border { return Ok(2); }
        Ok(if self.effect_id == CLSID_D2D1Saturation || self.effect_id == CLSID_D2D1Blend { 1 } else if self.effect_id == CLSID_D2D12DAffineTransform { 4 } else { 3 })
    }

    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        if self.effect_id == CLSID_D2D1Blend && index == 0 {
            use windows::Win32::Graphics::Direct2D::Common::D2D1_BLEND_MODE_LUMINOSITY;
            return PropertyValue::CreateUInt32(D2D1_BLEND_MODE_LUMINOSITY.0 as u32)?.cast();
        }
        if self.effect_id == CLSID_D2D1Border && index < 2 {
            return PropertyValue::CreateUInt32(1)?.cast(); // Wrap both axes.
        }
        if self.effect_id == CLSID_D2D1Saturation && index == 0 {
            return PropertyValue::CreateSingle(1.15)?.cast();
        }
        if self.effect_id == CLSID_D2D12DAffineTransform {
            return match index {
                0 | 1 => PropertyValue::CreateUInt32(1)?.cast(),
                2 => PropertyValue::CreateSingleArray(&[1., 0., 0., 1., 2.5, 1.75])?.cast(),
                3 => PropertyValue::CreateSingle(0.)?.cast(),
                _ => Err(E_INVALIDARG.into()),
            };
        }
        match index {
            0 => PropertyValue::CreateSingle(self.blur_amount)?.cast(),
            1 => PropertyValue::CreateUInt32(D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED.0 as u32)?.cast(),
            2 => PropertyValue::CreateUInt32(D2D1_BORDER_MODE_HARD.0 as u32)?.cast(),
            _ => Err(E_INVALIDARG.into()),
        }
    }

    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        if index == 0 {
            self.source.resolve()
        } else if index == 1 && let Some(second) = &self.second {
            second.resolve()
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1 + u32::from(self.second.is_some()))
    }
}

fn optical_brush(comp: &Compositor, backdrop: &CompositionBackdropBrush, sigma: f32, bend: bool) -> windows::core::Result<CompositionBrush> {
    let parameter = CompositionEffectSourceParameter::Create(h!("source"))?;
    let mut source: IGraphicsEffectSource = parameter.cast()?;
    for (effect_id, name) in [(CLSID_D2D1Saturation, "Color"), (CLSID_D2D1GaussianBlur, "Blur"), (CLSID_D2D12DAffineTransform, "Rim")] {
        if !bend && effect_id == CLSID_D2D12DAffineTransform { break; }
        let effect: IGraphicsEffect = GlassEffect {
            effect_id, name: Mutex::new(HSTRING::from(name)),
            blur_amount: sigma, second: None, source: AgileReference::new(&source)?,
        }.into();
        source = effect.cast()?;
    }
    let effect: IGraphicsEffect = source.cast()?;
    let brush = comp.CreateEffectFactory(&effect)?.CreateBrush()?;
    brush.SetSourceParameter(h!("source"), backdrop)?;
    brush.cast()
}

struct GlassBrush {
    rim: Option<CompositionBrush>,
    backdrop: CompositionBackdropBrush,
    brush: CompositionBrush,
}

impl GlassBrush {
    fn acrylic(ui: &Ui, blur: f32) -> windows::core::Result<Self> {
        let comp = ui.compositor();
        let backdrop = comp.CreateHostBackdropBrush()?;
        let layer = |effect_id, name: &str, source: &IGraphicsEffectSource, second: Option<&IGraphicsEffectSource>| {
            let effect: IGraphicsEffect = GlassEffect {
                effect_id, name: Mutex::new(HSTRING::from(name)),
                blur_amount: blur.clamp(1., 48.),
                source: AgileReference::new(source)?,
                second: second.map(AgileReference::new).transpose()?,
            }.into();
            effect.cast::<IGraphicsEffectSource>()
        };
        let input = CompositionEffectSourceParameter::Create(h!("source"))?.cast()?;
        let blur = layer(CLSID_D2D1GaussianBlur, "Blur", &input, None)?;
        let color = layer(CLSID_D2D1Saturation, "Color", &blur, None)?;
        let grain = CompositionEffectSourceParameter::Create(h!("grain"))?.cast()?;
        let tile = layer(CLSID_D2D1Border, "Wrap", &grain, None)?;
        let blend: IGraphicsEffect = layer(CLSID_D2D1Blend, "Light", &color, Some(&tile))?.cast()?;
        let effect = comp.CreateEffectFactory(&blend)?.CreateBrush()?;
        effect.SetSourceParameter(h!("source"), &backdrop)?;

        // Fold fine grain into the luminosity layer. One 64px tile per compositor.
        let mut seed = 0x4172u32;
        let mut px = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..64 * 64 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = if ui.light() { 137 } else { 25 } + (seed >> 28) as u8;
            px.extend([v, v, v, 160]);
        }
        let pic = Pic(Arc::new(Bitmap { w: 64, h: 64, px }));
        let (surface, _, _) = ui.painter().paint_surface(64., 64., 0, 1., &|rt| {
            draw_pic_cover(rt, &pic, RectF { x: 0., y: 0., w: 64., h: 64. }, 1.);
        })?;
        let noise = comp.CreateSurfaceBrushWithSurface(&surface)?;
        noise.SetStretch(CompositionStretch::None)?;
        noise.SetHorizontalAlignmentRatio(0.)?;
        noise.SetVerticalAlignmentRatio(0.)?;
        effect.SetSourceParameter(h!("grain"), &noise)?;
        Ok(Self { backdrop, brush: effect.cast()?, rim: None })
    }

    fn create(comp: &Compositor, blur_amount: f32, liquid: bool) -> windows::core::Result<Self> {
        if liquid {
            let backdrop = comp.CreateHostBackdropBrush()?;
            let sigma = (blur_amount * 0.24).max(1.);
            let brush = optical_brush(comp, &backdrop, sigma, false)?;
            let rim = optical_brush(comp, &backdrop, sigma.min(1.5), true).ok();
            return Ok(Self { backdrop, brush, rim });
        }
        let src_param = CompositionEffectSourceParameter::Create(h!("source"))?;
        let source: IGraphicsEffectSource = src_param.cast()?;
        let effect: IGraphicsEffect = GlassEffect {
            effect_id: CLSID_D2D1GaussianBlur,
            name: Mutex::new(HSTRING::from("PiluneGlassBlur")),
            blur_amount: blur_amount.clamp(1.0, 48.0),
            second: None, source: AgileReference::new(&source)?,
        }
        .into();
        let factory = comp.CreateEffectFactory(&effect)?;
        let effect_brush = factory.CreateBrush()?;
        let backdrop = comp.CreateHostBackdropBrush()?;
        effect_brush.SetSourceParameter(h!("source"), &backdrop)?;
        let brush: CompositionBrush = effect_brush.cast()?;
        Ok(Self { backdrop, brush, rim: None })
    }

    fn close(self) {
        let _ = self.brush.Close();
        let _ = self.backdrop.Close();
    }
}

mod privacy;

/// Compositor, thiết bị vẽ D3D11 WARP và `Ink`; một cái dùng chung cho cả tiến trình.
pub struct Ui {
    capture: privacy::Capture,
    compositor: Compositor,
    painter: Rc<WarpPainter>,
    ink: Rc<Ink>,
    reduced_motion: Cell<bool>,
    ui_scale: Cell<f32>,
    glass: RefCell<Option<GlassBrush>>,
    light: Cell<bool>,
    liquid: Cell<bool>,
    acrylic: Cell<bool>,
    mica: RefCell<Vec<(std::sync::Weak<Bitmap>, CompositionDrawingSurface)>>,
    glass_blur: Cell<f32>,
    glass_gen: Cell<u32>,
    build: u32,
    glass_failed: Cell<bool>,
    backdrop_black: Cell<bool>,
    trim_hwnd: HWND,
    trim_armed: Rc<Cell<Trim>>,
    /// Đang kéo file từ kệ ra. Chung cho mọi cửa sổ, để thả lại vào pill ở màn hình khác cũng không nhận.
    dragging_out: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq)]
enum Trim {
    Idle,
    Armed,
    Again,
}

struct TrimState {
    painter: Weak<WarpPainter>,
    armed: Rc<Cell<Trim>>,
}

impl Ui {
    /// Temporary files can only be copied, never moved or linked.
    pub fn drag_copy(&self, paths: &[String]) -> bool {
        self.drag_file_out(paths, true, DROPEFFECT_COPY)
    }

    fn drag_file_out(&self, paths: &[String], paths_only: bool, effects: DROPEFFECT) -> bool {
        let Some(path) = paths.first() else { return false };
        // File ở máy khác mà máy đó đang tắt thì hỏi có còn hay không cũng treo hàng chục giây.
        let direct = paths_only || path.starts_with(r"\\");
        if (!direct && !std::path::Path::new(path).exists()) || ensure_ole().is_err() {
            return false;
        }
        struct DragGuard<'a>(&'a AtomicBool);
        impl Drop for DragGuard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        self.dragging_out.store(true, Ordering::Release);
        let _guard = DragGuard(&self.dragging_out);
        let data_obj = if direct || paths.len() > 1 { hdrop_data_object(paths) } else { file_data_object(path) };
        let source: IDropSource = FileDropSource.into();
        let mut effect = DROPEFFECT_NONE;
        // SAFETY: Luồng STA đã `OleInitialize`; chỉ cho phép chép và tạo liên kết, không cho chuyển đi.
        let result = unsafe { DoDragDrop(&data_obj, &source, effects, &mut effect) };
        result == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE
    }

    pub fn set_liquid(&self, liquid: bool) -> bool {
        self.set_glass_kind(liquid, false)
    }

    pub fn set_glass_kind(&self, liquid: bool, acrylic: bool) -> bool {
        let old = (self.liquid.replace(liquid), self.acrylic.replace(acrylic));
        if old == (liquid, acrylic) { return false; }
        self.glass_gen.set(self.glass_gen.get().wrapping_add(1));
        self.release_glass();
        true
    }

    pub fn set_light(&self, light: bool) -> bool {
        if self.light.replace(light) == light { return false; }
        if self.acrylic.get() {
            self.glass_gen.set(self.glass_gen.get().wrapping_add(1));
            self.release_glass();
        }
        true
    }

    pub fn light(&self) -> bool {
        self.light.get()
    }

    fn ink_color(&self) -> Color {
        if self.light() { pilune_core::color::LIGHT_INK } else { WHITE }
    }

    pub fn new() -> windows::core::Result<Rc<Self>> {
        Self::new_for_build(windows_build())
    }

    fn new_for_build(build: u32) -> windows::core::Result<Rc<Self>> {
        ensure_dispatcher()?;
        let hinstance = ensure_window_classes()?;
        let ink = Ink::new()?;
        let compositor = Compositor::new()?;
        let painter = Rc::new(WarpPainter::new(&compositor, &ink.d2d)?);

        // SAFETY: Tạo cửa sổ chỉ nhận tin nhắn (`HWND_MESSAGE`) để hẹn dọn bộ nhớ một lần sau 15 giây.
        let trim_hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                TRIM_CLASS,
                w!(""),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance),
                None,
            )?
        };
        let trim_armed = Rc::new(Cell::new(Trim::Idle));
        let state = Box::into_raw(Box::new(TrimState {
            painter: Rc::downgrade(&painter),
            armed: trim_armed.clone(),
        }));
        // SAFETY: Lưu con trỏ `TrimState` vào `GWLP_USERDATA`; giải phóng trong `WM_NCDESTROY`.
        unsafe {
            SetWindowLongPtrW(trim_hwnd, GWLP_USERDATA, state as isize);
        }

        Ok(Rc::new(Self {
            compositor,
            painter,
            ink,
            reduced_motion: Cell::new(false),
            ui_scale: Cell::new(1.0),
            glass: RefCell::new(None),
            capture: Default::default(),
            light: Cell::new(false),
            liquid: Cell::new(false),
            acrylic: Cell::new(false),
            mica: RefCell::new(Vec::new()),
            glass_blur: Cell::new(GLASS_BLUR_AMOUNT),
            glass_gen: Cell::new(0),
            build,
            glass_failed: Cell::new(false),
            backdrop_black: Cell::new(false),
            trim_hwnd,
            trim_armed,
            dragging_out: Arc::default(),
        }))
    }

    pub fn ink(&self) -> &Rc<Ink> {
        &self.ink
    }

    pub fn reduced_motion(&self, on: bool) {
        self.reduced_motion.set(on);
    }

    pub fn set_motion(&self, smooth: bool, period_scale: f32) {
        crate::spring::set_tune(smooth, period_scale);
    }

    pub fn set_weight_shift(&self, delta: i32) {
        crate::text::set_weight_shift(delta);
    }

    pub fn set_ui_scale(&self, factor: f32) {
        let f = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
        self.ui_scale.set(f);
    }

    pub(crate) fn ui_scale(&self) -> f32 {
        self.ui_scale.get()
    }

    pub fn compositor(&self) -> &Compositor {
        &self.compositor
    }

    pub fn painter(&self) -> &WarpPainter {
        &self.painter
    }

    pub(crate) fn is_reduced_motion(&self) -> bool {
        self.reduced_motion.get()
    }

    /// Đổi độ mờ Gaussian Blur của kính mờ (DIP). Chỉ dựng lại cọ khi số thực sự đổi.
    pub fn set_glass_blur(&self, sigma: f32) -> bool {
        #[cfg(feature = "measure")]
        let _span = crate::measure::span("glass");
        let sigma = if sigma.is_finite() { sigma.clamp(1.0, 48.0) } else { GLASS_BLUR_AMOUNT };
        if (self.glass_blur.get() - sigma).abs() < 0.25 {
            return false;
        }
        self.glass_blur.set(sigma);
        self.glass_gen.set(self.glass_gen.get().wrapping_add(1));
        self.release_glass();
        true
    }

    pub(crate) fn glass_gen(&self) -> u32 {
        self.glass_gen.get()
    }

    /// Lấy (hoặc tạo một lần) cọ nền kính mờ cho toàn tiến trình. Lỗi trên hệ thống không hỗ trợ thì trả `None`.
    pub fn glass_failed(&self) -> bool {
        self.glass_failed.get()
    }

    /// Windows shows black behind glass, see [`GlassProbe`]. Glass without a picture of its own turns solid.
    pub fn set_backdrop_black(&self, on: bool) {
        if self.backdrop_black.replace(on) != on {
            self.glass_gen.set(self.glass_gen.get().wrapping_add(1));
            self.release_glass();
        }
    }

    pub fn glass_block(&self) -> Option<GlassBlock> {
        glass_block_for(self.build, self.glass_failed())
    }

    pub(crate) fn glass_brush(&self) -> Option<CompositionBrush> {
        if !glass_supported(self.build, self.glass_failed.get()) || self.backdrop_black.get() {
            return None;
        }
        let mut slot = self.glass.borrow_mut();
        if let Some(g) = slot.as_ref() {
            return Some(g.brush.clone());
        }
        let make = |liquid| GlassBrush::create(&self.compositor, self.glass_blur.get(), liquid);
        let result = if self.acrylic.get() {
            GlassBrush::acrylic(self, self.glass_blur.get())
        } else if self.liquid.get() {
            make(true).or_else(|_| make(false))
        } else { make(false) };
        match result {
            Ok(g) => {
                let brush = g.brush.clone();
                *slot = Some(g);
                Some(brush)
            }
            Err(_) => {
                self.glass_failed.set(true);
                None
            }
        }
    }

    /// Giải phóng cọ kính mờ khi người dùng tắt hoặc Windows không còn hỗ trợ.
    pub fn release_glass(&self) {
        if let Some(g) = self.glass.borrow_mut().take() {
            g.close();
        }
    }

    /// Ghi nhận có mặt vẽ vừa được bỏ: hẹn dọn một lần. Đã hẹn rồi thì giữ nguyên giờ cũ, vì thanh đổi con số mỗi
    /// giây cũng bỏ mặt vẽ, lùi hẹn theo nó thì không bao giờ tới lượt.
    pub(crate) fn schedule_trim(&self) {
        if self.trim_armed.get() != Trim::Idle {
            // Những chữ vừa dùng chưa đủ 15 giây ở lượt dọn đầu.
            self.trim_armed.set(Trim::Again);
            return;
        }
        // SAFETY: `trim_hwnd` sống suốt vòng đời của `Ui`.
        if unsafe { SetTimer(Some(self.trim_hwnd), TIMER_TRIM, TRIM_DELAY_MS, None) } != 0 {
            self.trim_armed.set(Trim::Armed);
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.release_glass();
        // SAFETY: Hủy cửa sổ hẹn Trim khi `Ui` kết thúc.
        unsafe {
            if IsWindow(Some(self.trim_hwnd)).as_bool() {
                let _ = KillTimer(Some(self.trim_hwnd), TIMER_TRIM);
                let _ = DestroyWindow(self.trim_hwnd);
            }
        }
    }
}

unsafe extern "system" fn trim_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER_TRIM => {
            // SAFETY: Hủy timer ngay để chỉ chạy đúng một lần, không đánh thức CPU khi rảnh.
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_TRIM);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrimState;
                if !ptr.is_null()
                    && let Some(painter) = (*ptr).painter.upgrade()
                {
                    let again = (*ptr).armed.replace(Trim::Idle) == Trim::Again;
                    painter.trim(Duration::from_millis(TRIM_DELAY_MS.into()));
                    // Chỉ hẹn bù khi có thêm mặt vẽ bị bỏ trong lúc chờ.
                    if again && SetTimer(Some(hwnd), TIMER_TRIM, TRIM_DELAY_MS, None) != 0 {
                        (*ptr).armed.set(Trim::Armed);
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // SAFETY: Thu hồi `Box<TrimState>` đúng một lần khi cửa sổ bị hủy.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrimState;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: Chuyển tiếp thông điệp khác cho Windows.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---- Kiểu công khai theo hợp đồng Task 3 ----

/// `Small`: `0 2 10` đen 18%. `Large`: `0 22 60` đen 42%.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shadow {
    #[default]
    None,
    Small,
    Bar(u8),
    Large,
    /// Under a desktop widget, with room around it to rise and lean. Zero keeps the room without a shadow.
    Tile(u8),
}

impl Shadow {
    /// Phần đệm (trái, trên, phải, dưới) theo DIP để bóng đổ không bị mép cửa sổ cắt mất.
    pub fn margin(self) -> [f32; 4] {
        match self {
            Self::None => [0.0; 4],
            Self::Small | Self::Bar(_) => [20.0, 14.0, 20.0, 22.0],
            Self::Large => [64.0, 38.0, 64.0, 90.0],
            Self::Tile(_) => [18.0, 14.0, 18.0, 24.0],
        }
    }

    fn params(self) -> Option<(f32, f32, u8)> {
        match self {
            Self::None => None,
            Self::Bar(p) => Some((2., 10., (f32::from(p) * 2.55).round() as u8)),
            Self::Small => Some((2.0, 10.0, 46)),  // 0 2 10 đen 18%
            Self::Large => Some((22.0, 60.0, 107)), // 0 22 60 đen 42%
            Self::Tile(0) => None,
            Self::Tile(alpha) => Some((6.0, 20.0, alpha)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame<A> {
    pub id: Key,
    pub rect: RectF,
    /// Trên trái, trên phải, dưới phải, dưới trái.
    pub radius: [f32; 4],
    pub fill: Fill,
    pub shadow: Shadow,
    pub background_opacity: f32,
    pub opacity: f32,
    /// Lần đầu hiện thì chảy ra từ đây.
    pub from: Option<RectF>,
    /// Khi biến mất thì thu về đây.
    pub into: Option<RectF>,
    pub content: Node<A>,
    pub enter: Option<A>,
    pub leave: Option<A>,
}

/// Kéo thả file từ Explorer hoặc ứng dụng khác vào cửa sổ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDrop {
    Enter,
    Leave,
    Drop(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input<A> {
    /// Dựng đúng một trang đích khi bắt đầu chuyển.
    PreparePage(usize),
    Do(A),
    FocusLost,
    Activated,
    /// Người dùng bấm vào ô gõ khi cửa sổ đang chưa nhận phím (như bảng mở bằng rê chuột).
    WantKeys,
    /// Cửa sổ thường bị đóng bằng Alt+F4 hoặc từ thanh.
    Close,
    Escape,
    /// Kéo thả file từ bên ngoài vào cửa sổ đã đăng ký [`Win::accept_files`].
    FileDrop(FileDrop),
}

// ---- Nội bộ từng khung hình trong cửa sổ ----

struct FadingView {
    set: LayerSet,
    expires_at: Instant,
}

struct OwnedMask {
    surface: CompositionDrawingSurface,
    source: CompositionSurfaceBrush,
    nine_grid: CompositionNineGridBrush,
    key: ([i32; 4], i32),
}

impl OwnedMask {
    fn close(self) {
        let _ = self.nine_grid.SetSource(None::<&CompositionBrush>);
        let _ = self.nine_grid.Close();
        let _ = self.source.Close();
        let _ = self.surface.Close();
    }
}

struct BgSurface {
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
}

impl BgSurface {
    fn close(self) {
        let _ = self.brush.Close();
        let _ = self.surface.Close();
    }
}

/// Nền cũ đang chờ lớp nền mới mờ chồng lên (220 ms) để chuyển màu chủ đề êm, không nháy.
struct FadingBg {
    visual: SpriteVisual,
    brush: CompositionBrush,
    surface: Option<BgSurface>,
    expires_at: Instant,
}

impl FadingBg {
    fn close(self, shell: &ContainerVisual) {
        let _ = self.visual.StopAnimation(h!("Size"));
        let _ = self.visual.StopAnimation(h!("Opacity"));
        let _ = self.visual.SetBrush(None::<&CompositionBrush>);
        if let Ok(kids) = shell.Children() {
            let _ = kids.Remove(&self.visual);
        }
        let _ = self.visual.Close();
        let _ = self.brush.Close();
        if let Some(s) = self.surface {
            s.close();
        }
    }
}

struct FrameVisual<A> {
    id: Key,
    frame: Frame<A>,
    laid: Laid,
    hit: HitTree<A>,
    root: ContainerVisual,
    shadow_visual: SpriteVisual,
    shadow: DropShadow,
    shadow_mask: Option<OwnedMask>,
    shell_outer: ContainerVisual,
    outer_clip: windows::UI::Composition::InsetClip,
    shell: ContainerVisual,
    clip_geom: CompositionRoundedRectangleGeometry,
    _clip: CompositionGeometricClip,
    bg_visual: SpriteVisual,
    bg_brush: CompositionBrush,
    bg_surface: Option<BgSurface>,
    fading_bgs: Vec<FadingBg>,
    glass_visual: Option<SpriteVisual>,
    glass_gen: u32,
    view: LayerSet,
    fading_views: Vec<FadingView>,
    pos_track: TrackedSpring2,
    size_track: TrackedSpring2,
    rad_track: TrackedSpring2,
    clip_off_track: TrackedSpring2,
    clip_size_track: TrackedSpring2,
    press_track: TrackedSpring,
    opacity_until: Option<Instant>,
    exiting_until: Option<Instant>,
    /// Đang bị kéo đi: khung nằm ở đây, chỗ của nó trong `frame` chỉ để trống chờ thả.
    held: Option<RectF>,
}

/// Tham số hình cắt bo góc cho cả bo đều `[r, r, r, r]` và notch `[0, 0, r, r]`.
fn clip_geom_target(w_px: f32, h_px: f32, rad: [f32; 4], scale: f32) -> (Vector2, Vector2, Vector2) {
    let r_tl = (rad[0] * scale).max(0.0);
    let r_tr = (rad[1] * scale).max(0.0);
    let r_br = (rad[2] * scale).max(0.0);
    let r_bl = (rad[3] * scale).max(0.0);

    let top_zero = r_tl < 0.01 && r_tr < 0.01;
    let bot_zero = r_br < 0.01 && r_bl < 0.01;

    if top_zero && !bot_zero {
        let r = r_br.max(r_bl).min(w_px * 0.5).min(h_px);
        (
            Vector2 { x: 0.0, y: -r },
            Vector2 { x: w_px, y: h_px + r },
            Vector2 { x: r, y: r },
        )
    } else if bot_zero && !top_zero {
        let r = r_tl.max(r_tr).min(w_px * 0.5).min(h_px);
        (
            Vector2::zero(),
            Vector2 { x: w_px, y: h_px + r },
            Vector2 { x: r, y: r },
        )
    } else {
        let r = r_tl
            .max(r_tr)
            .max(r_br)
            .max(r_bl)
            .min(w_px * 0.5)
            .min(h_px * 0.5);
        (
            Vector2::zero(),
            Vector2 { x: w_px, y: h_px },
            Vector2 { x: r, y: r },
        )
    }
}

fn attach_top_center_expr(
    comp: &Compositor,
    shell_outer: &ContainerVisual,
    view_root: &ContainerVisual,
    view_w_px: f32,
) -> windows::core::Result<()> {
    let expr = comp.CreateExpressionAnimationWithExpression(h!(
        "Vector3((outer.Size.X - vw) * 0.5, 0.0, 0.0)"
    ))?;
    expr.SetReferenceParameter(h!("outer"), shell_outer)?;
    expr.SetScalarParameter(h!("vw"), view_w_px)?;
    view_root.StartAnimation(h!("Offset"), &expr)?;
    Ok(())
}

/// Nền không cho nhìn xuyên qua. Chỉ nền loại này mới mờ chồng được: hai lớp trong suốt chồng nhau sẽ sậm lên
/// rồi nhạt lại, thấy rõ nhất lúc kéo thanh chỉnh kính mờ.
fn is_opaque(fill: &Fill) -> bool {
    match fill {
        Fill::Color(c) => c.a >= 1.0,
        Fill::Down(stops) | Fill::Fade(stops) => stops.iter().all(|s| s.1.a >= 1.0),
        Fill::Pic(_) | Fill::Mica(..) => true,
        Fill::Glass(_) | Fill::Lens(..) => false,
    }
}

fn opaque_fill(fill: &Fill) -> Fill {
    match fill {
        Fill::Glass(inner) | Fill::Lens(_, inner) => opaque_fill(inner),
        Fill::Color(c) => Fill::Color(c.alpha(1.0)),
        Fill::Down(stops) => Fill::Down(stops.iter().map(|&(y, c)| (y, c.alpha(1.0))).collect()),
        Fill::Fade(stops) => Fill::Fade(stops.iter().map(|&(t, c)| (t, c.alpha(1.0))).collect()),
        Fill::Pic(_) | Fill::Mica(..) => fill.clone(),
    }
}

fn attach_glass_visual(
    ui: &Ui,
    lens: Option<&Lens>,
    scale: f32,
    outer: &ContainerVisual,
    shell: &ContainerVisual,
    size: Vector2,
) -> Option<SpriteVisual> {
    try_attach_glass_visual(ui, lens, scale, outer, shell, size).unwrap_or_else(|_| {
        ui.glass_failed.set(true);
        None
    })
}

fn try_attach_glass_visual(
    ui: &Ui,
    lens: Option<&Lens>,
    scale: f32,
    shell_outer: &ContainerVisual,
    shell: &ContainerVisual,
    size: Vector2,
) -> windows::core::Result<Option<SpriteVisual>> {
    let brush = match lens {
        Some(lens) => lens_brush(ui, lens, scale)?,
        None => match ui.glass_brush() { Some(brush) => brush, None => return Ok(None) },
    };
    let comp = ui.compositor();
    let vis = comp.CreateSpriteVisual()?;
    vis.SetSize(size)?;
    vis.SetBrush(&brush)?;
    let expr = comp.CreateExpressionAnimationWithExpression(h!("outer.Size"))?;
    expr.SetReferenceParameter(h!("outer"), shell_outer)?;
    vis.StartAnimation(h!("Size"), &expr)?;
    shell.Children()?.InsertAtBottom(&vis)?;
    Ok(Some(vis))
}

fn lens_brush(ui: &Ui, lens: &Lens, scale: f32) -> windows::core::Result<CompositionBrush> {
    Ok(build_fill_brush(ui, &Fill::Mica(lens.pic.clone(), lens.bounds), scale)?.0)
}

/// Whether this glass bends the light at its rim.
fn is_liquid(ui: &Ui, lens: Option<&Lens>) -> bool {
    lens.map_or(ui.liquid.get(), |l| l.rim)
}

/// Share the animated clip so the inner half of each stroke tracks the rim,
/// including the two square corners of a notch. No extra drawing surfaces.
fn liquid_edge(ui: &Ui, lens: Option<&Lens>, parent: &SpriteVisual, geometry: &CompositionRoundedRectangleGeometry) -> windows::core::Result<()> {
    let comp = ui.compositor();
    let edge = comp.CreateShapeVisual()?;
    edge.SetRelativeSizeAdjustment(Vector2 { x: 1., y: 1. })?;
    let stroke = |width, brush: &CompositionBrush| -> windows::core::Result<()> {
        let shape = comp.CreateSpriteShapeWithGeometry(geometry)?;
        shape.SetStrokeThickness(width)?;
        shape.SetStrokeBrush(brush)?;
        edge.Shapes()?.Append(&shape)
    };
    if lens.is_none() && let Some(rim) = ui.glass.borrow().as_ref().and_then(|g| g.rim.clone()) {
        let _ = stroke(6., &rim);
    }
    let gradient = |colors: [Color; 3]| -> windows::core::Result<CompositionBrush> {
        let brush = comp.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2::zero())?;
        brush.SetEndPoint(Vector2 { x: 1., y: 1. })?;
        for (offset, c) in [0., 0.5, 1.].into_iter().zip(colors) {
            brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(offset, to_ui_color(c))?)?;
        }
        brush.cast()
    };
    let shade = Color::rgb(0x101925);
    stroke(9., &gradient([shade.alpha(0.02), shade.alpha(0.06), shade.alpha(0.12)])?)?;
    stroke(5., &gradient([WHITE.alpha(0.18), WHITE.alpha(0.04), shade.alpha(0.10)])?)?;
    stroke(2., &gradient([WHITE.alpha(0.79), WHITE.alpha(0.37), WHITE.alpha(0.14)])?)?;
    parent.Children()?.InsertAtTop(&edge)
}

fn remove_glass_visual(shell: &ContainerVisual, vis: SpriteVisual) {
    let _ = vis.StopAnimation(h!("Size"));
    let _ = vis.SetBrush(None::<&CompositionBrush>);
    if let Ok(kids) = shell.Children() {
        let _ = kids.Remove(&vis);
    }
    let _ = vis.Close();
}

// The decorated surface and the clip must share a clock, including on a spring reversal.
fn open_surface(comp: &Compositor, outer: &ContainerVisual, view: &LayerSet) -> windows::core::Result<()> {
    let ratio = "Max(Max(outer.Size.X / w, outer.Size.Y / h), 0.86 + 0.14 * Min(outer.Size.X / w, outer.Size.Y / h))";
    let expr = comp.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3({ratio}, {ratio}, 1.0)")))?;
    expr.SetReferenceParameter(h!("outer"), outer)?;
    expr.SetScalarParameter(h!("w"), view.width_px.max(1.))?;
    expr.SetScalarParameter(h!("h"), view.height_px.max(1.))?;
    view.root.StartAnimation(h!("Scale"), &expr)
}

// Leaving keyframe zero implicit lets Composition sample the interrupted animation.
fn retint(comp: &Compositor, brush: &CompositionBrush, old: &Fill, next: &Fill) -> windows::core::Result<bool> {
    use windows::UI::Composition::{CompositionColorBrush, CompositionLinearGradientBrush};
    let fade = |c| -> windows::core::Result<_> {
        let anim = comp.CreateColorKeyFrameAnimation()?;
        anim.SetDuration(windows::Foundation::TimeSpan { duration: 2_000_000 })?;
        anim.InsertKeyFrame(1., to_ui_color(c))?;
        Ok(anim)
    };
    match (old, next) {
        (Fill::Glass(a), Fill::Glass(b)) => return retint(comp, brush, a, b),
        (Fill::Lens(_, a), Fill::Lens(_, b)) => return retint(comp, brush, a, b),
        (Fill::Color(_), Fill::Color(c)) => {
            brush.cast::<CompositionColorBrush>()?.StartAnimation(h!("Color"), &fade(*c)?)?;
        }
        (Fill::Down(a), Fill::Down(b)) | (Fill::Fade(a), Fill::Fade(b))
            if a.len() == b.len() && a.len() > 1 && a.iter().zip(b).all(|(a, b)| a.0 == b.0) => {
            let Ok(gradient) = brush.cast::<CompositionLinearGradientBrush>() else { return Ok(false) };
            let stops = gradient.ColorStops()?;
            if stops.Size()? as usize != b.len() { return Ok(false); }
            for (i, &(_, c)) in b.iter().enumerate() {
                stops.GetAt(i as u32)?.StartAnimation(h!("Color"), &fade(c)?)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn build_fill_brush(
    ui: &Ui,
    fill: &Fill,
    scale: f32,
) -> windows::core::Result<(CompositionBrush, Option<BgSurface>)> {
    let comp = ui.compositor();
    match fill {
        Fill::Glass(inner) | Fill::Lens(_, inner) => build_fill_brush(ui, inner, scale),
        Fill::Color(c) => Ok((comp.CreateColorBrushWithColor(to_ui_color(*c))?.cast()?, None)),
        Fill::Down(stops) => {
            if stops.is_empty() {
                return Ok((
                    comp.CreateColorBrushWithColor(UiColor { A: 0, R: 0, G: 0, B: 0 })?
                        .cast()?,
                    None,
                ));
            }
            if stops.len() == 1 || (stops.last().unwrap().0 - stops[0].0).abs() < 1e-4 {
                return Ok((
                    comp.CreateColorBrushWithColor(to_ui_color(stops.last().unwrap().1))?
                        .cast()?,
                    None,
                ));
            }
            let y0 = stops[0].0;
            let span = stops.last().unwrap().0 - y0;
            let brush = comp.CreateLinearGradientBrush()?;
            brush.SetMappingMode(CompositionMappingMode::Absolute)?;
            brush.SetStartPoint(Vector2 { x: 0.0, y: y0 * scale })?;
            brush.SetEndPoint(Vector2 {
                x: 0.0,
                y: (y0 + span) * scale,
            })?;
            let list = brush.ColorStops()?;
            for &(y, c) in stops {
                let off = ((y - y0) / span).clamp(0.0, 1.0);
                let stop = comp.CreateColorGradientStopWithOffsetAndColor(off, to_ui_color(c))?;
                list.Append(&stop)?;
            }
            Ok((brush.cast()?, None))
        }
        Fill::Fade(stops) => {
            if stops.is_empty() {
                return Ok((
                    comp.CreateColorBrushWithColor(UiColor { A: 0, R: 0, G: 0, B: 0 })?
                        .cast()?,
                    None,
                ));
            }
            let brush = comp.CreateLinearGradientBrush()?;
            brush.SetMappingMode(CompositionMappingMode::Relative)?;
            brush.SetStartPoint(Vector2 { x: 0.0, y: 0.0 })?;
            brush.SetEndPoint(Vector2 { x: 0.0, y: 1.0 })?;
            let list = brush.ColorStops()?;
            for &(t, c) in stops {
                let stop =
                    comp.CreateColorGradientStopWithOffsetAndColor(t.clamp(0.0, 1.0), to_ui_color(c))?;
                list.Append(&stop)?;
            }
            Ok((brush.cast()?, None))
        }
        Fill::Mica(pic, [x, y, w, h]) => {
            let mut cache = ui.mica.borrow_mut();
            cache.retain(|(key, _)| key.strong_count() != 0);
            let pw = pic.0.w as f32;
            let ph = pic.0.h as f32;
            let surface = if let Some((_, s)) = cache.iter().find(|(key, _)| key.as_ptr() == Arc::as_ptr(&pic.0)) {
                s.clone()
            } else {
                let (s, _, _) = ui.painter().paint_surface(pw, ph, 0, 1., &|rt| {
                    draw_pic_cover(rt, pic, RectF { x: 0., y: 0., w: pw, h: ph }, 1.);
                })?;
                cache.push((Arc::downgrade(&pic.0), s.clone()));
                s
            };
            let sb = comp.CreateSurfaceBrushWithSurface(&surface)?;
            sb.SetStretch(CompositionStretch::None)?;
            sb.SetHorizontalAlignmentRatio(0.)?;
            sb.SetVerticalAlignmentRatio(0.)?;
            let k = (w / pw).max(h / ph);
            sb.SetScale(Vector2 { x: k * scale, y: k * scale })?;
            sb.SetOffset(Vector2 { x: (x + (w - pw * k) * 0.5) * scale, y: (y + (h - ph * k) * 0.5) * scale })?;
            sb.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;
            Ok((sb.cast()?, None))
        }
        Fill::Pic(pic) => {
            let pw = pic.0.w.max(1) as f32;
            let ph = pic.0.h.max(1) as f32;
            let (surface, _, _) = ui.painter().paint_surface(pw, ph, 0, 1.0, &|rt| {
                draw_pic_cover(rt, pic, RectF { x: 0.0, y: 0.0, w: pw, h: ph }, 1.0);
            })?;
            let sb = comp.CreateSurfaceBrushWithSurface(&surface)?;
            sb.SetStretch(CompositionStretch::UniformToFill)?;
            sb.SetHorizontalAlignmentRatio(0.5)?;
            sb.SetVerticalAlignmentRatio(0.0)?;
            sb.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;
            let cast_brush: CompositionBrush = sb.cast()?;
            Ok((cast_brush, Some(BgSurface { surface, brush: sb })))
        }
    }
}

fn build_shadow_mask(
    ui: &Ui,
    rad: [f32; 4],
    scale: f32,
) -> windows::core::Result<OwnedMask> {
    let key = (
        [
            (rad[0] * 10.0).round() as i32,
            (rad[1] * 10.0).round() as i32,
            (rad[2] * 10.0).round() as i32,
            (rad[3] * 10.0).round() as i32,
        ],
        (scale * 100.0).round() as i32,
    );
    // Dùng mặt nạ 9 lưới cỡ `(2r+2)×(2r+2)` thay vì toàn khung để tiết kiệm ~50 lần bộ nhớ
    // và giữ nguyên bán kính góc khi khung co giãn.
    let left = (rad[0].max(rad[3]) * scale).ceil().max(0.0);
    let right = (rad[1].max(rad[2]) * scale).ceil().max(0.0);
    let top = (rad[0].max(rad[1]) * scale).ceil().max(0.0);
    let bottom = (rad[2].max(rad[3]) * scale).ceil().max(0.0);
    let pw = (left + right + 2.0).max(4.0);
    let ph = (top + bottom + 2.0).max(4.0);
    let lw = pw / scale;
    let lh = ph / scale;

    let ink = ui.ink();
    let (surface, _, _) = ui.painter().paint_surface(lw, lh, 0, scale, &|rt| {
        draw_rrect_mask(ink, rt, lw, lh, rad);
    })?;
    let comp = ui.compositor();
    let source = comp.CreateSurfaceBrushWithSurface(&surface)?;
    source.SetStretch(CompositionStretch::Fill)?;
    let nine_grid = comp.CreateNineGridBrush()?;
    nine_grid.SetSource(&source)?;
    nine_grid.SetInsetsWithValues(left, top, right, bottom)?;
    Ok(OwnedMask {
        surface,
        source,
        nine_grid,
        key,
    })
}

// Hit testing already clamps each viewport. Use the same offset for painting,
// virtualized layers and subsequent wheel events when a list gets shorter.
fn clamp_scrolls<A>(hit: &hit::HitTree<A>, scrolls: &mut HashMap<Key, f32>) {
    if scrolls.is_empty() { return; }
    for t in &hit.targets {
        if let Some(y) = t.scroll_key.and_then(|key| scrolls.get_mut(&key)) {
            *y = y.clamp(0., t.scroll_max);
        }
    }
}

impl<A: Clone + PartialEq> FrameVisual<A> {
    // A scrollable list can reflow while its cards are still sliding. Sample once per
    // press, including in gaps where there is no target in the destination layout.
    fn press_target(&self, x: f32, y: f32, now: Instant) -> Option<hit::Target<A>> {
        let target = hit::at(&self.hit, x, y);
        let card = |t: &hit::Target<A>| {
            t.clip.is_some() && t.key.is_some() && t.sort.as_ref().is_some_and(|s| s.make.is_some())
        };
        if target.is_some_and(|t| !card(t)) {
            return target.cloned();
        }
        let mut best = None;
        for t in self.hit.targets.iter().filter(|t| card(t)) {
            let key = t.key?;
            if !hit::rect_contains(t.clip?, x, y) { continue; }
            let Some(rect) = self.view.scrolled_rect(key, self.frame.rect, now) else { continue };
            if hit::rect_contains(rect, x, y) && best.is_none_or(|(prev, _, _)| self.view.above(key, prev)) {
                best = Some((key, t, rect));
            }
        }
        best.map(|(_, t, rect)| hit::Target { rect, ..t.clone() })
    }

    fn new(
        ui: &Ui,
        parent: &ContainerVisual,
        frame: Frame<A>,
        scale: f32,
        scrolls: &mut HashMap<Key, f32>,
    ) -> windows::core::Result<Self> {
        let comp = ui.compositor();
        let now = Instant::now();
        let reduced = ui.is_reduced_motion();

        let laid = layout(ui.ink(), &frame.content, frame.rect.w, frame.rect.h);
        let hit = hit::build_with_root(
            frame.id,
            &frame.content,
            &laid,
            (frame.rect.x, frame.rect.y),
            scrolls,
        );

        clamp_scrolls(&hit, scrolls);
        let start_rect = if !reduced {
            frame.from.unwrap_or(frame.rect)
        } else {
            frame.rect
        };
        let sx = (start_rect.x * scale).round();
        let sy = (start_rect.y * scale).round();
        let sw = (start_rect.w * scale).round().max(1.0);
        let sh = (start_rect.h * scale).round().max(1.0);

        let tx = (frame.rect.x * scale).round();
        let ty = (frame.rect.y * scale).round();
        let tw = (frame.rect.w * scale).round().max(1.0);
        let th = (frame.rect.h * scale).round().max(1.0);

        let root = comp.CreateContainerVisual()?;
        root.SetOpacity(frame.opacity)?;

        // Bóng đổ nằm phía sau `shell_outer`.
        let shadow = comp.CreateDropShadow()?;
        let shadow_visual = comp.CreateSpriteVisual()?;
        shadow_visual.SetOffset(Vector3 { x: sx, y: sy, z: 0.0 })?;
        shadow_visual.SetSize(Vector2 { x: sw, y: sh })?;
        let shadow_mask = if let Some((off_y, blur, alpha)) = frame.shadow.params() {
            let mask = build_shadow_mask(ui, frame.radius, scale)?;
            shadow.SetMask(&mask.nine_grid)?;
            shadow.SetColor(UiColor {
                A: alpha,
                R: 0,
                G: 0,
                B: 0,
            })?;
            shadow.SetBlurRadius((blur * scale).min(100.0))?;
            shadow.SetOffset(Vector3 {
                x: 0.0,
                y: off_y * scale,
                z: 0.0,
            })?;
            shadow_visual.SetShadow(&shadow)?;
            shadow_visual.SetOpacity(frame.background_opacity)?;
            Some(mask)
        } else {
            shadow_visual.SetOpacity(0.0)?;
            None
        };
        root.Children()?.InsertAtTop(&shadow_visual)?;

        // Khung cắt ngoài (`InsetClip`) bảo đảm cạnh phẳng (notch) sắc nét, và cung cấp `Size` cho biểu thức.
        let shell_outer = comp.CreateContainerVisual()?;
        shell_outer.SetOffset(Vector3 { x: sx, y: sy, z: 0.0 })?;
        shell_outer.SetSize(Vector2 { x: sw, y: sh })?;
        let outer_clip = comp.CreateInsetClip()?;
        shell_outer.SetClip(&outer_clip)?;

        let shell = comp.CreateContainerVisual()?;
        shell.SetSize(Vector2 {
            x: sw.max(tw),
            y: sh.max(th),
        })?;
        shell.SetBorderMode(CompositionBorderMode::Soft)?;

        let (start_coff, start_csize, start_crad) = clip_geom_target(sw, sh, frame.radius, scale);
        let (tgt_coff, tgt_csize, tgt_crad) = clip_geom_target(tw, th, frame.radius, scale);

        let clip_geom = comp.CreateRoundedRectangleGeometry()?;
        clip_geom.SetOffset(start_coff)?;
        clip_geom.SetSize(start_csize)?;
        clip_geom.SetCornerRadius(start_crad)?;
        let clip = comp.CreateGeometricClipWithGeometry(&clip_geom)?;
        shell.SetClip(&clip)?;
        shell_outer.Children()?.InsertAtTop(&shell)?;

        // Nền của khung: gắn biểu thức theo kích thước `shell_outer`, không vẽ lại khi đổi cỡ.
        let lens = frame.fill.glass().and_then(|(lens, _)| lens);
        let want_glass = frame.fill.glass().is_some();
        let glass_visual = if want_glass {
            attach_glass_visual(ui, lens, scale, &shell_outer, &shell, Vector2 { x: sw, y: sh })
        } else {
            None
        };
        let effective_fill = if want_glass && glass_visual.is_none() {
            opaque_fill(&frame.fill)
        } else {
            frame.fill.clone()
        };
        let (bg_brush, bg_surface) = build_fill_brush(ui, &effective_fill, scale)?;
        let bg_visual = comp.CreateSpriteVisual()?;
        bg_visual.SetSize(Vector2 { x: sw, y: sh })?;
        bg_visual.SetBrush(&bg_brush)?;
        if glass_visual.is_some() && is_liquid(ui, lens) {
            let _ = liquid_edge(ui, lens, &bg_visual, &clip_geom);
        }
        if frame.background_opacity < 1. {
            bg_visual.SetOpacity(frame.background_opacity)?;
            if let Some(glass) = &glass_visual { glass.SetOpacity(frame.background_opacity)?; }
        }
        let bg_size_expr = comp.CreateExpressionAnimationWithExpression(h!("outer.Size"))?;
        bg_size_expr.SetReferenceParameter(h!("outer"), &shell_outer)?;
        bg_visual.StartAnimation(h!("Size"), &bg_size_expr)?;
        if let Some(gv) = &glass_visual {
            shell.Children()?.InsertAbove(&bg_visual, gv)?;
        } else {
            shell.Children()?.InsertAtBottom(&bg_visual)?;
        }

        // Nội dung lớp, luôn canh giữa mép trên theo `shell_outer.Size.X`.
        let view = LayerSet::new(
            comp,
            ui.painter(),
            ui.ink(),
            frame.id,
            &frame.content,
            &laid,
            scale,
            scrolls,
        )?;
        // Dock slots already include the spread from the left edge. Centering against
        // the new width would instantly shift every icon by half the width change.
        if frame.content.follow.is_none() {
            attach_top_center_expr(comp, &shell_outer, &view.root, view.width_px)?;
        }
        shell.Children()?.InsertAtTop(&view.root)?;

        root.Children()?.InsertAtTop(&shell_outer)?;
        parent.Children()?.InsertAtTop(&root)?;

        let mut pos_track = TrackedSpring2::settled(Vector2 { x: sx, y: sy });
        let mut size_track = TrackedSpring2::settled(Vector2 { x: sw, y: sh });
        let mut rad_track = TrackedSpring2::settled(start_crad);
        let mut clip_off_track = TrackedSpring2::settled(start_coff);
        let mut clip_size_track = TrackedSpring2::settled(start_csize);
        let mut opacity_until = None;

        // Nếu có `from` (chảy ra từ cụm), chạy lò xo Mở từ `from` tới `rect` + `.v` vào.
        if !reduced && frame.from.is_some() {
            let opening = if frame.content.motion == Motion::QuickOpen { Spring::Slide } else { Spring::Open };
            let t_pos = Vector2 { x: tx, y: ty };
            let t_size = Vector2 { x: tw, y: th };
            pos_track.retarget(opening, t_pos, now);
            size_track.retarget(opening, t_size, now);
            rad_track.retarget(opening, tgt_crad, now);
            clip_off_track.retarget(opening, tgt_coff, now);
            clip_size_track.retarget(opening, tgt_csize, now);

            shell_outer.StartAnimation(
                h!("Offset"),
                &opening.vector3(comp, Vector3 { x: tx, y: ty, z: 0.0 }, None)?,
            )?;
            shell_outer.StartAnimation(h!("Size"), &opening.vector2(comp, t_size, None)?)?;
            shadow_visual.StartAnimation(
                h!("Offset"),
                &opening.vector3(comp, Vector3 { x: tx, y: ty, z: 0.0 }, None)?,
            )?;
            shadow_visual.StartAnimation(h!("Size"), &opening.vector2(comp, t_size, None)?)?;

            clip_geom.StartAnimation(h!("Offset"), &opening.vector2(comp, tgt_coff, None)?)?;
            clip_geom.StartAnimation(h!("Size"), &opening.vector2(comp, tgt_csize, None)?)?;
            clip_geom.StartAnimation(
                h!("CornerRadius"),
                &opening.vector2(comp, tgt_crad, None)?,
            )?;

            // Nội dung vào: scale 0.86 -> 1 quanh đỉnh giữa + mờ 0 -> 1 trong 190ms (không blur).
            view.root.SetCenterPoint(Vector3 {
                x: view.width_px * 0.5,
                y: 0.0,
                z: 0.0,
            })?;
            view.root.SetScale(Vector3 {
                x: 0.86,
                y: 0.86,
                z: 1.0,
            })?;
            view.root.SetOpacity(0.0)?;
            open_surface(comp, &shell_outer, &view)?;
            let vv: Visual = view.root.cast()?;
            start_scalar_fade(comp, &vv, h!("Opacity"), Some(0.0), 1.0, 190, 0);
            opacity_until = Some(now + Duration::from_millis(200));
        }

        Ok(Self {
            id: frame.id,
            frame,
            laid,
            hit,
            root,
            shadow_visual,
            shadow,
            shadow_mask,
            shell_outer,
            outer_clip,
            shell,
            clip_geom,
            _clip: clip,
            bg_visual,
            bg_brush,
            bg_surface,
            fading_bgs: Vec::new(),
            glass_visual,
            glass_gen: ui.glass_gen(),
            view,
            fading_views: Vec::new(),
            pos_track,
            size_track,
            rad_track,
            clip_off_track,
            clip_size_track,
            press_track: TrackedSpring::settled(1.0),
            opacity_until,
            exiting_until: None,
            held: None,
        })
    }

    fn update(
        &mut self,
        ui: &Ui,
        next: Frame<A>,
        scale: f32,
        scale_changed: bool,
        revived: bool,
        scrolls: &mut HashMap<Key, f32>,
    ) -> windows::core::Result<bool> {
        let comp = ui.compositor();
        let now = Instant::now();
        let reduced = ui.is_reduced_motion();
        let mut discarded = false;

        let old_rect = self.frame.rect;
        let old_rad = self.frame.radius;
        let old_fill = self.frame.fill.clone();
        let old_shadow = self.frame.shadow;
        let old_opacity = self.frame.opacity;

        let new_laid = layout(ui.ink(), &next.content, next.rect.w, next.rect.h);
        let new_hit =
            hit::build_with_root(next.id, &next.content, &new_laid, (next.rect.x, next.rect.y), scrolls);
        clamp_scrolls(&new_hit, scrolls);

        // Khung đang bị kéo thì đứng nguyên dưới chuột, chỉ cỡ và nội dung đổi theo.
        let at = self.held.map_or((next.rect.x, next.rect.y), |h| (h.x, h.y));
        let tx = (at.0 * scale).round();
        let ty = (at.1 * scale).round();
        let tw = (next.rect.w * scale).round().max(1.0);
        let th = (next.rect.h * scale).round().max(1.0);

        // Small dock movements accumulate even when consecutive layouts differ by less than half a DIP.
        let t_pos = Vector2 { x: tx, y: ty };
        let t_size = Vector2 { x: tw, y: th };
        let geom_changed = revived
            || self.pos_track.target != t_pos
            || self.size_track.target != t_size
            || old_rad != next.radius
            || scale_changed;

        // Khung lớn lên (hoặc đang đóng thì mở lại) dùng lò xo Mở, nhỏ đi dùng lò xo Đóng.
        let old_area = old_rect.w * old_rect.h;
        let new_area = next.rect.w * next.rect.h;
        let horizontal = !revived && old_rect.y == next.rect.y && old_rect.h == next.rect.h;
        let pointer = next.content.pointer_x;
        let vertical = !revived && old_rect.x == next.rect.x && old_rect.w == next.rect.w;
        let tracking = (horizontal || vertical) && pointer.is_some() && pointer != self.frame.content.pointer_x;
        let leaving = self.frame.content.pointer_x.is_some() && pointer.is_none();
        // Settle the dock, its background and displaced clusters together on exit.
        let spring = if horizontal && (next.content.follow.is_some() || leaving) {
            Spring::Slide
        } else if !revived && new_area < old_area - 1.0 {
            Spring::Close
        } else {
            Spring::Open
        };

        // 1. Nền khung và lớp kính mờ phía dưới: chỉ đổi khi `fill`, `scale` hoặc độ mờ kính đổi.
        let old_lens = old_fill.glass().and_then(|(lens, _)| lens);
        let lens = next.fill.glass().and_then(|(lens, _)| lens);
        let want_glass = next.fill.glass().is_some();
        // Another piece of the picture, as while dragging, needs only another brush.
        let same_kind = matches!((lens, old_lens), (Some(a), Some(b)) if a.rim == b.rim);
        if same_kind && (lens != old_lens || scale_changed) && let (Some(gv), Some(lens)) = (&self.glass_visual, lens) {
            gv.SetBrush(&lens_brush(ui, lens, scale)?)?;
        }
        let glass_blur_changed = want_glass && !same_kind && (lens != old_lens || lens.is_none() && self.glass_gen != ui.glass_gen());
        if next.fill != old_fill || scale_changed || glass_blur_changed {
            let rebuild_edge = glass_blur_changed || want_glass != self.glass_visual.is_some();
            if want_glass && (self.glass_visual.is_none() || glass_blur_changed) {
                if let Some(old_gv) = self.glass_visual.take() {
                    remove_glass_visual(&self.shell, old_gv);
                }
                self.glass_visual =
                    attach_glass_visual(ui, lens, scale, &self.shell_outer, &self.shell, Vector2 { x: tw, y: th });
                self.glass_gen = ui.glass_gen();
            } else if !want_glass
                && let Some(gv) = self.glass_visual.take()
            {
                remove_glass_visual(&self.shell, gv);
            }
            if rebuild_edge {
                self.bg_visual.Children()?.RemoveAll()?;
                if self.glass_visual.is_some() && is_liquid(ui, lens) {
                    let _ = liquid_edge(ui, lens, &self.bg_visual, &self.clip_geom);
                }
            }
            let tinted = !reduced && !scale_changed && !rebuild_edge && next.fill != old_fill
                && (!want_glass || self.glass_visual.is_some())
                && retint(comp, &self.bg_brush, &old_fill, &next.fill).unwrap_or(false);
            if !tinted && (next.fill != old_fill || scale_changed) {
                let effective_fill = if want_glass && self.glass_visual.is_none() {
                    opaque_fill(&next.fill)
                } else {
                    next.fill.clone()
                };
                let (brush, surf) = build_fill_brush(ui, &effective_fill, scale)?;
                let moved = matches!((&next.fill, &old_fill), (Fill::Mica(a, _), Fill::Mica(b, _)) if a == b);
                if !moved && !reduced && !scale_changed && next.background_opacity == 1. && is_opaque(&next.fill) && is_opaque(&old_fill) {
                    // Phủ lớp nền mới mờ dần 0 -> 1 trong 220 ms trên nền cũ để đổi chủ đề mượt không nháy.
                    let new_vis = comp.CreateSpriteVisual()?;
                    new_vis.SetSize(Vector2 { x: tw, y: th })?;
                    new_vis.SetBrush(&brush)?;
                    new_vis.SetOpacity(0.0)?;
                    let size_expr = comp.CreateExpressionAnimationWithExpression(h!("outer.Size"))?;
                    size_expr.SetReferenceParameter(h!("outer"), &self.shell_outer)?;
                    new_vis.StartAnimation(h!("Size"), &size_expr)?;
                    self.shell.Children()?.InsertAbove(&new_vis, &self.bg_visual)?;
                    let nv: Visual = new_vis.cast()?;
                    start_scalar_fade(comp, &nv, h!("Opacity"), Some(0.0), 1.0, THEME_FADE_MS, 0);

                    let old_vis = std::mem::replace(&mut self.bg_visual, new_vis);
                    let old_brush = std::mem::replace(&mut self.bg_brush, brush);
                    let old_surf = std::mem::replace(&mut self.bg_surface, surf);
                    self.fading_bgs.push(FadingBg {
                        visual: old_vis,
                        brush: old_brush,
                        surface: old_surf,
                        expires_at: now + Duration::from_millis(THEME_FADE_MS + 16),
                    });
                } else {
                    for fb in self.fading_bgs.drain(..) {
                        fb.close(&self.shell);
                        discarded = true;
                    }
                    self.bg_visual.SetBrush(&brush)?;
                    self.bg_visual.SetOpacity(next.background_opacity)?;
                    let old_brush = std::mem::replace(&mut self.bg_brush, brush);
                    let _ = old_brush.Close();
                    if let Some(old_bg) = std::mem::replace(&mut self.bg_surface, surf) {
                        old_bg.close();
                        discarded = true;
                    }
                }
            }
        }

        // 2. Bóng đổ khung.
        if next.background_opacity != self.frame.background_opacity || glass_blur_changed || next.fill != old_fill {
            self.bg_visual.SetOpacity(next.background_opacity)?;
            if next.shadow != Shadow::None { self.shadow_visual.SetOpacity(next.background_opacity)?; }
            if let Some(glass) = &self.glass_visual { glass.SetOpacity(next.background_opacity)?; }
        }
        if next.shadow != old_shadow || next.radius != old_rad || scale_changed {
            if let Some((off_y, blur, alpha)) = next.shadow.params() {
                let want_key = (
                    [
                        (next.radius[0] * 10.0).round() as i32,
                        (next.radius[1] * 10.0).round() as i32,
                        (next.radius[2] * 10.0).round() as i32,
                        (next.radius[3] * 10.0).round() as i32,
                    ],
                    (scale * 100.0).round() as i32,
                );
                if self.shadow_mask.as_ref().is_none_or(|m| m.key != want_key) {
                    let mask = build_shadow_mask(ui, next.radius, scale)?;
                    self.shadow.SetMask(&mask.nine_grid)?;
                    if let Some(old_m) = self.shadow_mask.replace(mask) {
                        old_m.close();
                        discarded = true;
                    }
                }
                self.shadow.SetColor(UiColor {
                    A: alpha,
                    R: 0,
                    G: 0,
                    B: 0,
                })?;
                self.shadow.SetOffset(Vector3 {
                    x: 0.0,
                    y: off_y * scale,
                    z: 0.0,
                })?;
                if reduced {
                    jump_to(comp, &self.shadow, h!("BlurRadius"), (blur * scale).min(100.0))?;
                } else {
                    let ba = spring.scalar(comp, (blur * scale).min(100.0), None)?;
                    self.shadow.StartAnimation(h!("BlurRadius"), &ba)?;
                }
                self.shadow_visual.SetShadow(&self.shadow)?;
                self.shadow_visual.SetOpacity(next.background_opacity)?;
            } else {
                self.shadow_visual.SetOpacity(0.0)?;
                if let Some(old_m) = self.shadow_mask.take() {
                    let _ = self.shadow.SetMask(None::<&CompositionBrush>);
                    old_m.close();
                    discarded = true;
                }
            }
        }

        // 3. Hình học khung (Offset, Size, CornerRadius) với giữ vận tốc giải tích.
        if geom_changed {
            let (tgt_coff, tgt_csize, tgt_crad) = clip_geom_target(tw, th, next.radius, scale);

            // Đảm bảo shell đủ rộng chứa cả kích thước đang chuyển và đích.
            let (cur_sz, _) = self.size_track.current(now);
            self.shell.SetSize(Vector2 {
                x: cur_sz.x.max(tw) + 64.0,
                y: cur_sz.y.max(th) + 64.0,
            })?;

            if reduced || scale_changed || tracking {
                self.pos_track.snap(t_pos);
                self.size_track.snap(t_size);
                self.rad_track.snap(tgt_crad);
                self.clip_off_track.snap(tgt_coff);
                self.clip_size_track.snap(tgt_csize);

                let at = Vector3 { x: tx, y: ty, z: 0.0 };
                jump_to(comp, &self.shell_outer, h!("Offset"), at)?;
                jump_to(comp, &self.shell_outer, h!("Size"), t_size)?;
                jump_to(comp, &self.shadow_visual, h!("Offset"), at)?;
                jump_to(comp, &self.shadow_visual, h!("Size"), t_size)?;
                jump_to(comp, &self.clip_geom, h!("Offset"), tgt_coff)?;
                jump_to(comp, &self.clip_geom, h!("Size"), tgt_csize)?;
                jump_to(comp, &self.clip_geom, h!("CornerRadius"), tgt_crad)?;
            } else {
                let v_pos = self.pos_track.retarget(spring, t_pos, now);
                let v_size = self.size_track.retarget(spring, t_size, now);
                let v_rad = self.rad_track.retarget(spring, tgt_crad, now);
                let v_coff = self.clip_off_track.retarget(spring, tgt_coff, now);
                let v_csize = self.clip_size_track.retarget(spring, tgt_csize, now);

                self.shell_outer.StartAnimation(
                    h!("Offset"),
                    &spring.vector3(
                        comp,
                        Vector3 { x: tx, y: ty, z: 0.0 },
                        Some(Vector3 {
                            x: v_pos.x,
                            y: v_pos.y,
                            z: 0.0,
                        }),
                    )?,
                )?;
                self.shell_outer.StartAnimation(
                    h!("Size"),
                    &spring.vector2(comp, t_size, Some(v_size))?,
                )?;
                self.shadow_visual.StartAnimation(
                    h!("Offset"),
                    &spring.vector3(
                        comp,
                        Vector3 { x: tx, y: ty, z: 0.0 },
                        Some(Vector3 {
                            x: v_pos.x,
                            y: v_pos.y,
                            z: 0.0,
                        }),
                    )?,
                )?;
                self.shadow_visual.StartAnimation(
                    h!("Size"),
                    &spring.vector2(comp, t_size, Some(v_size))?,
                )?;

                self.clip_geom.StartAnimation(
                    h!("Offset"),
                    &spring.vector2(comp, tgt_coff, Some(v_coff))?,
                )?;
                self.clip_geom.StartAnimation(
                    h!("Size"),
                    &spring.vector2(comp, tgt_csize, Some(v_csize))?,
                )?;
                self.clip_geom.StartAnimation(
                    h!("CornerRadius"),
                    &spring.vector2(comp, tgt_crad, Some(v_rad))?,
                )?;
            }
        }

        // 4. Opacity khung.
        if revived || (next.opacity - old_opacity).abs() > 1e-3 {
            if reduced {
                jump_to(comp, &self.root, h!("Opacity"), next.opacity)?;
                self.opacity_until = None;
            } else {
                let rv: Visual = self.root.cast()?;
                start_scalar_fade(comp, &rv, h!("Opacity"), None, next.opacity, 150, 0);
                self.opacity_until = Some(now + Duration::from_millis(160));
            }
        }

        // 5. Nội dung khung:
        // Khoá của nút gốc đổi là sang nội dung khác hẳn -> canh giữa mép trên và mờ chéo như `.v` và `.v.out`
        // (không blur). Cùng khoá thì chỉ so từng lớp, dù số liệu làm khung rộng hẹp vài pixel.
        if !reduced && next.content.key != self.frame.content.key {
            // Đóng ngay các bản mờ cũ hơn để đổi nhanh 50 lần không tích lũy mặt vẽ.
            for old_f in self.fading_views.drain(..) {
                old_f.set.close(&self.shell);
                discarded = true;
            }

            let new_view = LayerSet::new(
                comp,
                ui.painter(),
                ui.ink(),
                next.id,
                &next.content,
                &new_laid,
                scale,
                scrolls,
            )?;
            if next.content.follow.is_none() {
                attach_top_center_expr(comp, &self.shell_outer, &new_view.root, new_view.width_px)?;
            }
            self.shell.Children()?.InsertAtTop(&new_view.root)?;

            let mut old_view = std::mem::replace(&mut self.view, new_view);
            old_view.cover_visible(comp, false);

            // Chiều trượt trang con (nếu gốc đặt PageForward/PageBack) hoặc scale `.v`/`.v.out`.
            match next.content.motion {
                Motion::PageForward | Motion::PageBack => {
                    let dx = if next.content.motion == Motion::PageForward {
                        34.0 * scale
                    } else {
                        -34.0 * scale
                    };
                    if let Ok(p_out) = comp.CreatePropertySet() {
                        let _ = p_out.InsertScalar(h!("dx"), 0.0);
                        if let Ok(expr) = comp.CreateExpressionAnimationWithExpression(h!(
                            "Vector3((outer.Size.X - vw) * 0.5 + p.dx, 0.0, 0.0)"
                        )) {
                            let _ = expr.SetReferenceParameter(h!("outer"), &self.shell_outer);
                            let _ = expr.SetScalarParameter(h!("vw"), old_view.width_px);
                            let _ = expr.SetReferenceParameter(h!("p"), &p_out);
                            let _ = old_view.root.StartAnimation(h!("Offset"), &expr);
                        }
                        if let Ok(anim) = comp.CreateScalarKeyFrameAnimation() {
                            let _ = anim.SetDuration(windows::Foundation::TimeSpan {
                                duration: 2_000_000,
                            });
                            let _ = anim.InsertKeyFrame(0.0, 0.0);
                            let _ = anim.InsertKeyFrame(1.0, -dx);
                            let _ = p_out.StartAnimation(h!("dx"), &anim);
                        }
                    }
                    let ov: Visual = old_view.root.cast()?;
                    start_scalar_fade(comp, &ov, h!("Opacity"), None, 0.0, 200, 0);

                    if let Ok(p_in) = comp.CreatePropertySet() {
                        let _ = p_in.InsertScalar(h!("dx"), dx);
                        if let Ok(expr) = comp.CreateExpressionAnimationWithExpression(h!(
                            "Vector3((outer.Size.X - vw) * 0.5 + p.dx, 0.0, 0.0)"
                        )) {
                            let _ = expr.SetReferenceParameter(h!("outer"), &self.shell_outer);
                            let _ = expr.SetScalarParameter(h!("vw"), self.view.width_px);
                            let _ = expr.SetReferenceParameter(h!("p"), &p_in);
                            let _ = self.view.root.StartAnimation(h!("Offset"), &expr);
                        }
                        if let Ok(anim) = Spring::Slide.scalar(comp, 0.0, None) {
                            let _ = p_in.StartAnimation(h!("dx"), &anim);
                        }
                    }
                    let nv: Visual = self.view.root.cast()?;
                    self.view.root.SetOpacity(0.0)?;
                    start_scalar_fade(comp, &nv, h!("Opacity"), Some(0.0), 1.0, 220, 30);
                }
                _ => {
                    // `.v.out`: mờ 0 và thu nhẹ 0.94 trong 180 ms (không blur).
                    old_view.root.SetCenterPoint(Vector3 {
                        x: old_view.width_px * 0.5,
                        y: 0.0,
                        z: 0.0,
                    })?;
                    let ov: Visual = old_view.root.cast()?;
                    start_scalar_fade(comp, &ov, h!("Opacity"), None, 0.0, 180, 0);
                    start_scalar_fade(comp, &ov, h!("Scale.X"), None, 0.94, 180, 0);
                    start_scalar_fade(comp, &ov, h!("Scale.Y"), None, 0.94, 180, 0);

                    // `.v`: scale 0.86 -> 1 quanh đỉnh giữa bằng lò xo khung, mờ 0 -> 1 trong 190 ms.
                    self.view.root.SetCenterPoint(Vector3 {
                        x: self.view.width_px * 0.5,
                        y: 0.0,
                        z: 0.0,
                    })?;
                    self.view.root.SetScale(Vector3 {
                        x: 0.86,
                        y: 0.86,
                        z: 1.0,
                    })?;
                    self.view.root.SetOpacity(0.0)?;
                    if new_area >= old_area {
                        open_surface(comp, &self.shell_outer, &self.view)?;
                    } else {
                        self.view.root.StartAnimation(
                            h!("Scale"),
                            &spring.vector3(comp, Vector3 { x: 1.0, y: 1.0, z: 1.0 }, None)?,
                        )?;
                    }
                    let nv: Visual = self.view.root.cast()?;
                    start_scalar_fade(comp, &nv, h!("Opacity"), Some(0.0), 1.0, 190, 0);
                }
            }

            self.fading_views.push(FadingView {
                set: old_view,
                expires_at: now + Duration::from_millis(210),
            });
        } else {
            if geom_changed {
                self.view.root.StopAnimation(h!("Scale"))?;
                self.view.root.SetScale(Vector3 { x: 1., y: 1., z: 1. })?;
            }
            let old_w = self.view.width_px;
            let d = self.view.sync(
                comp,
                ui.painter(),
                ui.ink(),
                &next.content,
                &new_laid,
                scale,
                scrolls,
                reduced,
                false,
            )?;
            discarded |= d;
            let was_following = self.frame.content.follow.is_some();
            if next.content.follow.is_some() {
                if !was_following {
                    // A reused dock frame must stop centering when it starts tracking the pointer.
                    self.view.root.StopAnimation(h!("Offset"))?;
                    self.view.root.SetOffset(Vector3::default())?;
                }
            } else if was_following || (self.view.width_px - old_w).abs() > 0.5 {
                attach_top_center_expr(comp, &self.shell_outer, &self.view.root, self.view.width_px)?;
            }
        }

        self.frame = next;
        self.laid = new_laid;
        self.hit = new_hit;
        Ok(discarded)
    }

    fn begin_exit(&mut self, ui: &Ui, scale: f32) -> windows::core::Result<()> {
        self.view.cover_visible(ui.compositor(), false);
        let comp = ui.compositor();
        let now = Instant::now();
        let rv: Visual = self.root.cast()?;

        if let Some(into) = self.frame.into {
            let tx = (into.x * scale).round();
            let ty = (into.y * scale).round();
            let tw = (into.w * scale).round().max(1.0);
            let th = (into.h * scale).round().max(1.0);
            let (tgt_coff, tgt_csize, tgt_crad) = clip_geom_target(tw, th, self.frame.radius, scale);
            let t_pos = Vector2 { x: tx, y: ty };
            let t_size = Vector2 { x: tw, y: th };

            let v_pos = self.pos_track.retarget(Spring::Close, t_pos, now);
            let v_size = self.size_track.retarget(Spring::Close, t_size, now);
            let v_rad = self.rad_track.retarget(Spring::Close, tgt_crad, now);
            let v_coff = self.clip_off_track.retarget(Spring::Close, tgt_coff, now);
            let v_csize = self.clip_size_track.retarget(Spring::Close, tgt_csize, now);

            self.shell_outer.StartAnimation(
                h!("Offset"),
                &Spring::Close.vector3(
                    comp,
                    Vector3 { x: tx, y: ty, z: 0.0 },
                    Some(Vector3 {
                        x: v_pos.x,
                        y: v_pos.y,
                        z: 0.0,
                    }),
                )?,
            )?;
            self.shell_outer.StartAnimation(
                h!("Size"),
                &Spring::Close.vector2(comp, t_size, Some(v_size))?,
            )?;
            self.shadow_visual.StartAnimation(
                h!("Offset"),
                &Spring::Close.vector3(
                    comp,
                    Vector3 { x: tx, y: ty, z: 0.0 },
                    Some(Vector3 {
                        x: v_pos.x,
                        y: v_pos.y,
                        z: 0.0,
                    }),
                )?,
            )?;
            self.shadow_visual.StartAnimation(
                h!("Size"),
                &Spring::Close.vector2(comp, t_size, Some(v_size))?,
            )?;
            self.clip_geom.StartAnimation(
                h!("Offset"),
                &Spring::Close.vector2(comp, tgt_coff, Some(v_coff))?,
            )?;
            self.clip_geom.StartAnimation(
                h!("Size"),
                &Spring::Close.vector2(comp, tgt_csize, Some(v_csize))?,
            )?;
            self.clip_geom.StartAnimation(
                h!("CornerRadius"),
                &Spring::Close.vector2(comp, tgt_crad, Some(v_rad))?,
            )?;
            start_scalar_fade(comp, &rv, h!("Opacity"), None, 0.0, 200, 0);
            self.exiting_until = Some(now + Duration::from_millis(Spring::Close.max_settle_ms()));
        } else {
            start_scalar_fade(comp, &rv, h!("Opacity"), None, 0.0, 160, 0);
            self.exiting_until = Some(now + Duration::from_millis(180));
        }
        Ok(())
    }

    /// Đặt cả khung ở `(x, y)` ngay lập tức, bỏ qua chỗ của nó trong bố cục cho tới khi [`Self::let_go`].
    fn hold_at(&mut self, x: f32, y: f32, scale: f32) {
        self.held = Some(RectF { x, y, ..self.frame.rect });
        let at = Vector2 { x: (x * scale).round(), y: (y * scale).round() };
        self.pos_track.snap(at);
        for v in [self.shell_outer.cast::<Visual>(), self.shadow_visual.cast()].into_iter().flatten() {
            if let Ok(comp) = v.Compositor() {
                let _ = jump_to(&comp, &v, h!("Offset"), Vector3 { x: at.x, y: at.y, z: 0.0 });
            }
        }
    }

    /// Thả ra: khung trượt từ dưới chuột về chỗ của nó.
    fn let_go(&mut self, comp: &Compositor, scale: f32, reduced: bool) {
        self.held = None;
        let RectF { x, y, .. } = self.frame.rect;
        let to = Vector2 { x: (x * scale).round(), y: (y * scale).round() };
        if reduced {
            self.pos_track.snap(to);
            let at = Vector3 { x: to.x, y: to.y, z: 0.0 };
            let _ = jump_to(comp, &self.shell_outer, h!("Offset"), at);
            let _ = jump_to(comp, &self.shadow_visual, h!("Offset"), at);
            return;
        }
        self.pos_track.retarget(Spring::Open, to, Instant::now());
        if let Ok(anim) = Spring::Open.vector3(comp, Vector3 { x: to.x, y: to.y, z: 0.0 }, None) {
            let _ = self.shell_outer.StartAnimation(h!("Offset"), &anim);
            let _ = self.shadow_visual.StartAnimation(h!("Offset"), &anim);
        }
    }

    fn set_frame_press(&mut self, comp: &Compositor, target_scale: f32, reduced: bool) {
        let now = Instant::now();
        let sz = self.size_track.target;
        let _ = self.shell_outer.SetCenterPoint(Vector3 {
            x: sz.x * 0.5,
            y: 0.0,
            z: 0.0,
        });
        if reduced {
            self.press_track.snap(target_scale);
            let _ = jump_to(comp, &self.shell_outer, h!("Scale"), Vector3 { x: target_scale, y: target_scale, z: 1.0 });
            return;
        }
        let vel = self.press_track.retarget(Spring::Press, target_scale, now);
        if let Ok(anim) = Spring::Press.vector3(
            comp,
            Vector3 {
                x: target_scale,
                y: target_scale,
                z: 1.0,
            },
            Some(Vector3 {
                x: vel,
                y: vel,
                z: 0.0,
            }),
        ) {
            let _ = self.shell_outer.StartAnimation(h!("Scale"), &anim);
        }
    }

    fn cleanup(&mut self, painter: &WarpPainter, now: Instant) -> bool {
        let mut discarded = self.view.cleanup(painter, now);
        if self.opacity_until.is_some_and(|t| now >= t) {
            self.opacity_until = None;
        }
        let mut keep = Vec::new();
        for fv in self.fading_views.drain(..) {
            if now >= fv.expires_at {
                fv.set.close(&self.shell);
                discarded = true;
            } else {
                keep.push(fv);
            }
        }
        self.fading_views = keep;
        let mut keep_bgs = Vec::new();
        for fb in self.fading_bgs.drain(..) {
            if now >= fb.expires_at {
                fb.close(&self.shell);
                discarded = true;
            } else {
                keep_bgs.push(fb);
            }
        }
        self.fading_bgs = keep_bgs;
        discarded
    }

    fn is_settled(&self, now: Instant) -> bool {
        self.pos_track.is_settled(now)
            && self.size_track.is_settled(now)
            && self.rad_track.is_settled(now)
            && self.clip_off_track.is_settled(now)
            && self.clip_size_track.is_settled(now)
            && self.press_track.is_settled(now, 0.002, 0.02)
            && self.opacity_until.is_none_or(|t| now >= t)
            && self.fading_views.is_empty()
            && self.fading_bgs.is_empty()
            && self.view.is_settled(now)
    }

    fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let mut best: Option<Instant> = None;
        let mut consider = |d: Option<Instant>| {
            if let Some(t) = d
                && t > now
            {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        };
        if !self.pos_track.is_settled(now) {
            consider(self.pos_track.settle_deadline());
        }
        if !self.size_track.is_settled(now) {
            consider(self.size_track.settle_deadline());
        }
        if !self.rad_track.is_settled(now) {
            consider(self.rad_track.settle_deadline());
        }
        if !self.press_track.is_settled(now, 0.002, 0.02) {
            consider(self.press_track.settle_deadline());
        }
        consider(self.opacity_until);
        consider(self.exiting_until);
        for fv in &self.fading_views {
            consider(Some(fv.expires_at));
        }
        for fb in &self.fading_bgs {
            consider(Some(fb.expires_at));
        }
        consider(self.view.next_deadline(now));
        best
    }

    /// Còn cách chỗ đích một khoảng nhìn thấy được.
    fn is_travelling(&self, now: Instant) -> bool {
        [&self.pos_track, &self.size_track].iter().any(|t| {
            let (at, _) = t.current(now);
            (at.x - t.target.x).abs() > 3.0 || (at.y - t.target.y).abs() > 3.0
        })
    }

    fn padded_rect(&self) -> RectF {
        let m = self.frame.shadow.margin();
        let mut r = self.frame.rect;
        if let Some(from) = self.frame.from {
            r = rect_union(r, from);
        }
        if let Some(into) = self.frame.into {
            r = rect_union(r, into);
        }
        // Dư nhẹ khi lò xo Mở nảy vượt biên (~3%), sẽ thu về đúng mép khi đứng yên.
        let ox = (r.w * 0.04).max(8.0);
        let oy = (r.h * 0.04).max(8.0);
        RectF {
            x: r.x - m[0].max(ox),
            y: r.y - m[1].max(oy),
            w: r.w + m[0].max(ox) + m[2].max(ox),
            h: r.h + m[1].max(oy) + m[3].max(oy),
        }
    }

    fn settled_padded_rect(&self) -> RectF {
        let m = self.frame.shadow.margin();
        let r = self.frame.rect;
        RectF {
            x: r.x - m[0],
            y: r.y - m[1],
            w: r.w + m[0] + m[2],
            h: r.h + m[1] + m[3],
        }
    }

    fn close(mut self, parent: &ContainerVisual) {
        let _ = self.bg_visual.StopAnimation(h!("Size"));
        let _ = self.shell_outer.StopAnimation(h!("Offset"));
        let _ = self.shell_outer.StopAnimation(h!("Size"));
        let _ = self.shell_outer.StopAnimation(h!("Scale"));
        let _ = self.shadow_visual.StopAnimation(h!("Offset"));
        let _ = self.shadow_visual.StopAnimation(h!("Size"));
        let _ = self.clip_geom.StopAnimation(h!("Offset"));
        let _ = self.clip_geom.StopAnimation(h!("Size"));
        let _ = self.clip_geom.StopAnimation(h!("CornerRadius"));
        let _ = self.shadow.StopAnimation(h!("BlurRadius"));
        let _ = self.root.StopAnimation(h!("Opacity"));

        for fv in self.fading_views.drain(..) {
            fv.set.close(&self.shell);
        }
        for fb in self.fading_bgs.drain(..) {
            fb.close(&self.shell);
        }
        self.view.close(&self.shell);
        if let Some(gv) = self.glass_visual.take() {
            remove_glass_visual(&self.shell, gv);
        }
        let _ = self.bg_visual.SetBrush(None::<&CompositionBrush>);
        let _ = self.bg_brush.Close();
        if let Some(bg) = self.bg_surface.take() {
            bg.close();
        }
        let _ = self.shadow.SetMask(None::<&CompositionBrush>);
        if let Some(m) = self.shadow_mask.take() {
            m.close();
        }
        let _ = self.shell.SetClip(None::<&windows::UI::Composition::CompositionClip>);
        let _ = self
            .shell_outer
            .SetClip(None::<&windows::UI::Composition::CompositionClip>);
        let _ = self.shadow_visual.SetShadow(None::<&windows::UI::Composition::CompositionShadow>);
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.root);
        }
        let _ = self.bg_visual.Close();
        let _ = self._clip.Close();
        let _ = self.clip_geom.Close();
        let _ = self.outer_clip.Close();
        let _ = self.shell.Close();
        let _ = self.shell_outer.Close();
        let _ = self.shadow.Close();
        let _ = self.shadow_visual.Close();
        let _ = self.root.Close();
    }
}

/// Khung không cập nhật được thì đứng hình ở trạng thái cũ, nên lúc thử phải lộ ra ngay.
fn updated(result: windows::core::Result<bool>) -> bool {
    debug_assert!(result.is_ok(), "không cập nhật được khung: {result:?}");
    result.unwrap_or(false)
}

fn rect_union(a: RectF, b: RectF) -> RectF {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    RectF {
        x: x0,
        y: y0,
        w: (x1 - x0).max(0.0),
        h: (y1 - y0).max(0.0),
    }
}

fn find_key_rect<A>(
    node: &Node<A>,
    laid: &Laid,
    id: Key,
    offset: (f32, f32),
    scrolls: &HashMap<Key, f32>,
) -> Option<RectF> {
    let rect = RectF {
        x: laid.rect.x + offset.0,
        y: laid.rect.y + offset.1,
        w: laid.rect.w,
        h: laid.rect.h,
    };
    if node.key == Some(id) {
        return Some(rect);
    }
    let scroll_y = if node.scroll {
        node.key.and_then(|k| scrolls.get(&k).copied()).unwrap_or(0.0)
    } else {
        0.0
    };
    let child_off = (offset.0, offset.1 - scroll_y);
    match &node.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(laid.kids.iter()) {
                if let Some(found) = find_key_rect(c, cl, id, child_off, scrolls) {
                    return Some(found);
                }
            }
        }
        _ => {}
    }
    None
}

/// Vị trí của con mà một nút cuộn muốn cho thấy, tính từ đầu nội dung.
struct Want {
    follow_end: bool,
    turn: u32,
    top: bool,
    y0: f32,
    y1: f32,
    view_h: f32,
    max: f32,
    /// Keep window thumbnails and draggable items in sync with the hit tree.
    instant: bool,
}

impl Want {
    fn scroll_from(&self, cur: f32) -> f32 {
        let to = if self.top {
            self.y0
        } else if self.y0 >= cur && self.y1 <= cur + self.view_h {
            cur
        } else if self.y0 < cur || self.y1 - self.y0 > self.view_h - 2.0 * REVEAL_MARGIN {
            self.y0 - REVEAL_MARGIN
        } else {
            self.y1 - self.view_h + REVEAL_MARGIN
        };
        to.clamp(0.0, self.max)
    }
}

/// Mọi nút cuộn trong cây, kèm con mà nút đó muốn cho thấy.
fn find_scrolls<A>(n: &Node<A>, l: &Laid, out: &mut Vec<(Key, Option<Want>)>) {
    if n.scroll
        && let Some(key) = n.key
    {
        let top = l.rect.y + n.pad[1];
        let bottom = l.kids.iter().map(|k| k.rect.y + k.rect.h).fold(top, f32::max);
        let view_h = (l.rect.h - n.pad[1] - n.pad[3]).max(0.0);
        let want = n.reveal.and_then(|r| {
            let at = find_key_rect(n, l, r.key, (0.0, 0.0), &HashMap::new())?;
            Some(Want {
                follow_end: r.follow_end,
                turn: r.turn,
                top: r.top,
                y0: at.y - top,
                y1: at.y + at.h - top,
                view_h,
                max: (bottom - top - view_h).max(0.0),
                instant: needs_instant_reveal(n),
            })
        });
        out.push((key, want));
    }
    if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &n.kind {
        for (n, l) in kids.iter().zip(&l.kids) {
            find_scrolls(n, l, out);
        }
    }
}

fn needs_instant_reveal<A>(n: &Node<A>) -> bool {
    // Scroll animations have no position tracker for a press during reveal.
    if n.sort.is_some() { return true; }
    match &n.kind {
        Kind::Window(_) => true,
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => kids.iter().any(needs_instant_reveal),
        _ => false,
    }
}

/// Chữ trong clipboard. App khác đang giữ clipboard thì thôi, không chờ.
pub fn clipboard_text(hwnd: HWND) -> Option<String> {
    // SAFETY: Vùng nhớ chỉ đọc giữa `GlobalLock` và `GlobalUnlock`, không quá `GlobalSize`, trước khi đóng clipboard.
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0.into()).ok().and_then(|h| {
            let mem = HGLOBAL(h.0);
            let p = GlobalLock(mem).cast::<u16>();
            if p.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(p, GlobalSize(mem) / 2);
            // Mỗi ký tự dài nhất hai đơn vị, nên không cần giải mã cả file.
            let end = all.iter().take(PASTE_MAX * 4).take_while(|c| **c != 0).count();
            let text = String::from_utf16_lossy(&all[..end]);
            _ = GlobalUnlock(mem);
            Some(text)
        });
        _ = CloseClipboard();
        text
    }
}

/// Chép chữ đang bôi đen trong ô gõ.
fn set_clipboard_text(hwnd: HWND, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: Vùng nhớ đủ chỗ cho `units`, ghi giữa `GlobalLock` và `GlobalUnlock`. Đặt vào clipboard xong thì Windows giữ nó.
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        if EmptyClipboard().is_ok()
            && let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2)
        {
            let p = GlobalLock(mem).cast::<u16>();
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
                _ = GlobalUnlock(mem);
                _ = SetClipboardData(CF_UNICODETEXT.0.into(), Some(windows::Win32::Foundation::HANDLE(mem.0)));
            }
        }
        _ = CloseClipboard();
    }
}

/// The client area in screen pixels. Same as the window, except when it is maximized.
fn client_on_screen(hwnd: HWND) -> Option<RECT> {
    let (mut r, mut at) = (RECT::default(), POINT::default());
    // SAFETY: Both are valid places to write to.
    unsafe {
        GetClientRect(hwnd, &mut r).ok()?;
        ClientToScreen(hwnd, &mut at).as_bool().then_some(())?;
    }
    Some(RECT { left: at.x, top: at.y, right: at.x + r.right, bottom: at.y + r.bottom })
}

/// Which edge or corner of a resizable window is under the pointer.
fn resize_edge(r: RECT, at: LPARAM, dpi: u32) -> Option<u32> {
    let grab = (8 * dpi.max(96) / 96) as i32;
    let (x, y) = ((at.0 & 0xffff) as i16 as i32, ((at.0 >> 16) & 0xffff) as i16 as i32);
    let side = |v: i32, from: i32, to: i32| if v < from + grab { 0 } else if v >= to - grab { 2 } else { 1 };
    let edges = [[HTTOPLEFT, HTTOP, HTTOPRIGHT], [HTLEFT, HTCLIENT, HTRIGHT], [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT]];
    Some(edges[side(y, r.top, r.bottom)][side(x, r.left, r.right)]).filter(|e| *e != HTCLIENT)
}

#[test]
fn quick_access_uses_virtual_keys_and_ignores_auto_repeat() {
    assert_eq!(menu_key(0x55, 1, || false), Some(b'U'));
    assert_eq!(menu_key(0x55, 1 << 30 | 1, || false), None);
    assert_eq!(menu_key(0x55, 1, || true), None);
    assert_eq!(menu_key(VK_RETURN.0, 1, || false), None);
    assert_eq!(menu_key(VK_ESCAPE.0, 1, || false), None);
    assert_eq!(menu_key(VK_BACK.0, 1, || false), Some(8));
}

fn menu_key(vk: u16, flags: isize, modified: impl FnOnce() -> bool) -> Option<u8> {
    let key = u8::try_from(vk).ok()?;
    // Bit 30 means the key was already down, even when the repeat count is one.
    ((key.is_ascii_uppercase() || vk == VK_BACK.0) && flags & (1 << 30) == 0 && !modified()).then_some(key)
}

fn escape_down() -> bool {
    // SAFETY: Chỉ đọc trạng thái phím. Thanh không bao giờ giữ bàn phím nên không nhận được `WM_KEYDOWN`.
    unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) < 0 }
}

/// Món mà chuột đang ở gần nhất trong cùng nhóm. `None` khi đó chính là chỗ của món đang kéo.
fn sort_near<A>(st: &WinState<A>, id: u64, group: u64, x: f32, y: f32, bounded_x: bool) -> Option<Sorted> {
    let sp = st.active_press.as_ref()?.sort.as_ref()?;
    let exclude_self = matches!(sp.last, Some(Sorted::Away | Sorted::Over(_)));
    let marks = st.frames.iter().flat_map(|f| &f.hit.targets).filter_map(|t| {
        let s = t.sort.as_ref().filter(|s| s.group == group && !s.source)?;
        let rect = match t.clip {
            Some(c) => hit::rect_intersect(t.rect, c)?,
            None => t.rect,
        };
        Some((s.id, rect))
    });
    let mut marks: Vec<(u64, RectF)> = marks.filter(|m| !exclude_self || m.0 != id).collect();
    if group == 0 && let Some(other) = st.sort_sibling.upgrade()
        && let Ok(peer) = other.state.try_borrow()
        && peer.origin == st.origin && peer.scale == st.scale
    {
        for t in peer.frames.iter().flat_map(|f| &f.hit.targets) {
            if let Some(s) = &t.sort && s.group == group && !s.source && s.id != id {
                marks.push((s.id, t.rect));
            }
        }
    }
    let result = if st.bar_edge.vertical() {
        let marks: Vec<_> = marks.iter().map(|&(id, r)| (id, RectF { x: r.y, y: r.x, w: r.h, h: r.w })).collect();
        nearest(&marks, y, x, bounded_x, sp.away, sp.nest)
    } else {
        nearest(&marks, x, y, bounded_x, sp.away, sp.nest)
    };
    result
        .filter(|n| !matches!(n, Sorted::Near(near, _) | Sorted::Over(near) if *near == id))
}

/// Bước cuộn tự động khi kéo tới gần mép trên hoặc dưới (`SORT_SCROLL_EDGE`) của vùng cuộn.
fn edge_scroll_delta(rect: RectF, x: f32, y: f32, cur: f32, max: f32) -> f32 {
    if max <= 0.0 || x < rect.x || x > rect.x + rect.w || y < rect.y || y > rect.y + rect.h {
        return 0.0;
    }
    let edge = SORT_SCROLL_EDGE.min(rect.h * 0.5);
    if edge <= 0.0 {
        return 0.0;
    }
    let top = rect.y + edge;
    let bottom = rect.y + rect.h - edge;
    if y < top && cur > 0.0 {
        let t = ((top - y) / edge).clamp(0.0, 1.0);
        -(1.5 + 12.5 * t * t)
    } else if y > bottom && cur < max {
        let t = ((y - bottom) / edge).clamp(0.0, 1.0);
        1.5 + 12.5 * t * t
    } else {
        0.0
    }
}

/// Chỗ gần `(x, y)` nhất trong các món xếp thành một hay nhiều hàng.
fn nearest(marks: &[(u64, RectF)], x: f32, y: f32, bounded_x: bool, away: f32, nest: bool) -> Option<Sorted> {
    let off_x = |r: RectF| (r.x - x).max(x - r.x - r.w).max(0.0);
    let off_y = |r: RectF| (r.y - y).max(y - r.y - r.h).max(0.0);
    let same_row = |a: RectF, b: RectF| a.y < b.y + b.h && b.y < a.y + a.h;
    // Hàng gần nhất trước, rồi mới tới món gần nhất trong hàng đó: một hàng thì chỉ còn xét chiều ngang.
    let row = marks.iter().min_by(|a, b| off_y(a.1).total_cmp(&off_y(b.1)))?.1;
    let in_row = || marks.iter().filter(|m| same_row(m.1, row));
    let &(near, r) = in_row().min_by(|a, b| off_x(a.1).total_cmp(&off_x(b.1)))?;
    if off_y(r) > away || (bounded_x && off_x(r) > away) {
        return Some(Sorted::Away);
    }
    // Phần giữa của món cùng hàng: báo `Over` để giữ đủ lâu thì gộp thành nhóm.
    if nest && off_y(r) <= 6.0 && x >= r.x + r.w * 0.25 && x <= r.x + r.w * 0.75 {
        return Some(Sorted::Over(near));
    }
    // Món chiếm trọn một hàng giữa các hàng khác thì trước hay sau là ở trên hay ở dưới nó.
    let after = if in_row().count() == 1 && marks.len() > 1 { y > r.y + r.h * 0.5 } else { x > r.x + r.w * 0.5 };
    Some(Sorted::Near(near, after))
}

/// Phần cửa sổ mà một khung đang được nhấc lên chiếm, kể cả bóng đổ.
fn lifted_rect(r: RectF) -> RectF {
    RectF { x: r.x - 32.0, y: r.y - 24.0, w: r.w + 64.0, h: r.h + 64.0 }
}

/// Nút có [`crate::node::Sort`] mang mã `id` trong nhóm `group`.
fn find_sort<'a, A>(
    n: &'a Node<A>,
    l: &'a Laid,
    id: u64,
    group: u64,
    inherited: Color,
) -> Option<(&'a Node<A>, &'a Laid, Color)> {
    let color = n.color.unwrap_or(inherited);
    if n.sort.as_ref().is_some_and(|s| s.id == id && s.group == group) {
        return Some((n, l, color));
    }
    let (Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids)) = &n.kind else { return None };
    kids.iter().zip(&l.kids).find_map(|(n, l)| find_sort(n, l, id, group, color))
}

fn find_node_by_rect<'a, A>(
    node: &'a Node<A>,
    laid: &'a Laid,
    target_rect: RectF,
    offset: (f32, f32),
    scrolls: &HashMap<Key, f32>,
) -> Option<(&'a Node<A>, &'a Laid, Color)> {
    find_node_by_rect_rec(node, laid, target_rect, offset, scrolls, INK)
}

fn find_node_by_rect_rec<'a, A>(
    node: &'a Node<A>,
    laid: &'a Laid,
    target_rect: RectF,
    offset: (f32, f32),
    scrolls: &HashMap<Key, f32>,
    inherited: Color,
) -> Option<(&'a Node<A>, &'a Laid, Color)> {
    let color = node.color.unwrap_or(inherited);
    let r = RectF {
        x: laid.rect.x + offset.0,
        y: laid.rect.y + offset.1,
        w: laid.rect.w,
        h: laid.rect.h,
    };
    if (node.carry.is_some() || node.sort.is_some())
        && (r.x - target_rect.x).abs() < 0.5
        && (r.y - target_rect.y).abs() < 0.5
        && (r.w - target_rect.w).abs() < 0.5
        && (r.h - target_rect.h).abs() < 0.5
    {
        return Some((node, laid, color));
    }
    let scroll_y = if node.scroll {
        node.key.and_then(|k| scrolls.get(&k).copied()).unwrap_or(0.0)
    } else {
        0.0
    };
    let child_off = (offset.0, offset.1 - scroll_y);
    match &node.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(laid.kids.iter()) {
                if let Some(hit) = find_node_by_rect_rec(c, cl, target_rect, child_off, scrolls, color)
                {
                    return Some(hit);
                }
            }
        }
        _ => {}
    }
    None
}

// ---- Lớp phụ (rê chuột, vòng chọn phím, tooltip, bóng kéo thả, ô gõ IME) ----

/// The light under the pointer. Two plates take turns, so that going to the next button fades one out while the other
/// fades in, instead of one that leaps.
struct HoverOverlay {
    root: ContainerVisual,
    // Source visual, snapped destination and width of the centered content.
    follow: Option<(ContainerVisual, Vector2, Option<f32>)>,
    plates: [HoverPlate; 2],
    fade_in: windows::UI::Composition::ScalarKeyFrameAnimation,
    fade_out: windows::UI::Composition::ScalarKeyFrameAnimation,
    /// The plate that is lit, or was last.
    at: usize,
    visible: bool,
    trailing: bool,
    instant: bool,
    pressed: bool,
    /// Chỗ, vùng cắt, góc bo, màu và tỉ lệ đang vẽ.
    drawn: Option<(RectF, Option<RectF>, f32, Color, f32)>,
}

const HOVER_IN_MS: i64 = 110;
/// Longer than coming in: the light leaves a short trail behind a moving pointer.
const HOVER_OUT_MS: i64 = 220;

struct HoverPlate {
    root: ContainerVisual,
    visual: ShapeVisual,
    geom: CompositionRoundedRectangleGeometry,
    brush: windows::UI::Composition::CompositionColorBrush,
}

impl HoverPlate {
    fn new(comp: &Compositor, parent: &ContainerVisual) -> windows::core::Result<Self> {
        let root = comp.CreateContainerVisual()?;
        root.SetOpacity(0.0)?;
        let geom = comp.CreateRoundedRectangleGeometry()?;
        let sprite = comp.CreateSpriteShapeWithGeometry(&geom)?;
        let brush = comp.CreateColorBrush()?;
        sprite.SetFillBrush(&brush)?;
        let visual = comp.CreateShapeVisual()?;
        visual.SetBorderMode(CompositionBorderMode::Soft)?;
        visual.Shapes()?.Append(&sprite)?;
        root.Children()?.InsertAtTop(&visual)?;
        parent.Children()?.InsertAtTop(&root)?;
        Ok(Self { root, visual, geom, brush })
    }

    fn place(&self, comp: &Compositor, rect: RectF, clip: Option<RectF>, radius: f32, color: Color, scale: f32) {
        // Shared boundaries must land on the same pixel at fractional DPI.
        let x = (rect.x * scale).round();
        let y = (rect.y * scale).round();
        let w = (((rect.x + rect.w) * scale).round() - x).max(1.0);
        let h = (((rect.y + rect.h) * scale).round() - y).max(1.0);
        let r = (radius * scale).min(w * 0.5).min(h * 0.5).max(0.0);

        if let Some(c) = clip {
            let cx = (c.x * scale).round();
            let cy = (c.y * scale).round();
            let cw = (((c.x + c.w) * scale).round() - cx).max(1.0);
            let ch = (((c.y + c.h) * scale).round() - cy).max(1.0);
            let _ = self.root.SetOffset(Vector3 { x: cx, y: cy, z: 0.0 });
            let _ = self.root.SetSize(Vector2 { x: cw, y: ch });
            if let Ok(ic) = comp.CreateInsetClip() {
                let _ = self.root.SetClip(&ic);
            }
            let _ = self.visual.SetOffset(Vector3 {
                x: x - cx,
                y: y - cy,
                z: 0.0,
            });
        } else {
            let _ = self.root.SetClip(None::<&windows::UI::Composition::CompositionClip>);
            let _ = self.root.SetOffset(Vector3::zero());
            let _ = self.root.SetSize(Vector2 { x: 4096.0, y: 4096.0 });
            let _ = self.visual.SetOffset(Vector3 { x, y, z: 0.0 });
        }
        let _ = self.visual.SetSize(Vector2 { x: w, y: h });
        let _ = self.geom.SetSize(Vector2 { x: w, y: h });
        let _ = self.geom.SetCornerRadius(Vector2 { x: r, y: r });
        let _ = self.brush.SetColor(to_ui_color(color));
    }

    fn close(self) {
        let _ = self.geom.Close();
        let _ = self.visual.Close();
        let _ = self.root.Close();
    }
}

impl HoverOverlay {
    fn new(comp: &Compositor, parent: &ContainerVisual, ring: &FocusRingOverlay) -> windows::core::Result<Self> {
        let root = comp.CreateContainerVisual()?;
        let plates = [HoverPlate::new(comp, &root)?, HoverPlate::new(comp, &root)?];
        // Composition snapshots keyframes on StartAnimation. Reuse both templates across sweeps.
        let fade_in = comp.CreateScalarKeyFrameAnimation()?;
        fade_in.SetDuration(windows::Foundation::TimeSpan { duration: HOVER_IN_MS * 10_000 })?;
        fade_in.InsertKeyFrame(0.0, 0.0)?;
        fade_in.InsertKeyFrame(1.0, 1.0)?;
        let fade_out = comp.CreateScalarKeyFrameAnimation()?;
        fade_out.SetDuration(windows::Foundation::TimeSpan { duration: HOVER_OUT_MS * 10_000 })?;
        fade_out.InsertKeyFrame(1.0, 0.0)?;
        parent.Children()?.InsertBelow(&root, &ring.visual)?;
        Ok(Self { root, follow: None, plates, fade_in, fade_out, at: 0, visible: false, trailing: false, instant: false, pressed: false, drawn: None })
    }

    // The overlay lives above all frames. Follow the same compositor spring
    // and horizontal centering as the content, including between layout passes.
    fn follow_frame<A>(&mut self, comp: &Compositor, frame: &FrameVisual<A>) -> windows::core::Result<()> {
        let outer = &frame.shell_outer;
        let pos = frame.pos_track.target;
        // Pointer-follow content stays at the leading edge while the shell resizes.
        let width = frame.frame.content.follow.is_none().then_some(frame.view.width_px);
        if let Some((source, dest, w)) = &self.follow {
            if source == outer && *dest == pos && *w == width {
                return Ok(());
            }
            if source != outer {
                self.hide(comp, true);
            }
        }
        let center = if width.is_some() { 0.5 } else { 0.0 };
        let expr = comp.CreateExpressionAnimationWithExpression(h!(
            "Vector3(shell.Offset.X - tx + (shell.Size.X - vw) * center, shell.Offset.Y - ty, 0.0)"
        ))?;
        expr.SetReferenceParameter(h!("shell"), outer)?;
        expr.SetScalarParameter(h!("tx"), pos.x)?;
        expr.SetScalarParameter(h!("ty"), pos.y)?;
        expr.SetScalarParameter(h!("vw"), width.unwrap_or_default())?;
        expr.SetScalarParameter(h!("center"), center)?;
        // Both hover plates share the frame's animated corners. Undo the content
        // centering in clip coordinates so the mask stays on the outer edge.
        let clip = comp.CreateGeometricClipWithGeometry(&frame.clip_geom)?;
        let offset = comp.CreateExpressionAnimationWithExpression(h!(
            "Vector2(tx - (shell.Size.X - vw) * center, ty)"
        ))?;
        offset.SetReferenceParameter(h!("shell"), outer)?;
        offset.SetScalarParameter(h!("tx"), pos.x)?;
        offset.SetScalarParameter(h!("ty"), pos.y)?;
        offset.SetScalarParameter(h!("vw"), width.unwrap_or_default())?;
        offset.SetScalarParameter(h!("center"), center)?;
        clip.StartAnimation(h!("Offset"), &offset)?;
        self.root.SetClip(&clip)?;
        self.root.StartAnimation(h!("Offset"), &expr)?;
        self.follow = Some((outer.clone(), pos, width));
        Ok(())
    }

    fn light(&self, comp: &Compositor, index: usize, on: bool, immediate: bool) {
        let root = &self.plates[index].root;
        if immediate {
            let _ = jump_to(comp, root, h!("Opacity"), if on { 1.0 } else { 0.0 });
        } else {
            let _ = root.StartAnimation(h!("Opacity"), if on { &self.fade_in } else { &self.fade_out });
        }
    }

    /// `next`: the pointer has gone to another button. Otherwise the light stays with the one it is on.
    #[allow(clippy::too_many_arguments)]
    fn show(
        &mut self,
        comp: &Compositor,
        rect: RectF,
        clip: Option<RectF>,
        radius: f32,
        color: Color,
        scale: f32,
        reduced: bool,
        next: bool,
    ) {
        let now = Some((rect, clip, radius, color, scale));
        if !next || reduced {
            self.clear_trail(comp);
        }
        if next {
            self.press(1.0);
        }
        if self.visible && self.drawn == now {
            if reduced && !self.instant {
                self.light(comp, self.at, true, true);
                self.instant = true;
            }
            return;
        }
        let fresh = next || !self.visible;
        if fresh && self.drawn.is_some() {
            if self.visible || reduced {
                self.light(comp, self.at, false, reduced);
            }
            self.trailing = !reduced;
            self.at = 1 - self.at;
        }
        self.drawn = now;
        self.visible = true;
        self.plates[self.at].place(comp, rect, clip, radius, color, scale);
        if fresh || (reduced && !self.instant) {
            self.light(comp, self.at, true, reduced);
            self.instant = reduced;
        }
    }

    // The light follows a press even when a list paints many rows into one shared surface.
    fn press(&mut self, scale: f32) {
        if !self.visible || self.pressed == (scale < 1.0) {
            return;
        }
        let visual = &self.plates[self.at].visual;
        if let Ok(size) = visual.Size() {
            let _ = visual.SetCenterPoint(Vector3 { x: size.x * 0.5, y: size.y * 0.5, z: 0.0 });
            let _ = visual.SetScale(Vector3 { x: scale, y: scale, z: 1.0 });
            self.pressed = scale < 1.0;
        }
    }

    fn clear_trail(&mut self, comp: &Compositor) {
        if self.trailing {
            self.light(comp, 1 - self.at, false, true);
            self.trailing = false;
        }
    }

    fn hide(&mut self, comp: &Compositor, immediate: bool) {
        self.press(1.0);
        if immediate {
            self.clear_trail(comp);
            if self.follow.take().is_some() {
                let _ = self.root.SetClip(None::<&windows::UI::Composition::CompositionClip>);
                let _ = self.root.StopAnimation(h!("Offset"));
                let _ = self.root.SetOffset(Vector3::zero());
            }
            if self.drawn.take().is_some() {
                self.light(comp, self.at, false, true);
            }
        } else if self.visible {
            self.light(comp, self.at, false, false);
        }
        self.visible = false;
    }

    fn close(self, parent: &ContainerVisual) {
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.root);
        }
        self.plates.into_iter().for_each(HoverPlate::close);
        let _ = self.root.Close();
    }
}

struct FocusRingOverlay {
    brush: windows::UI::Composition::CompositionColorBrush,
    visual: ShapeVisual,
    geom: CompositionRoundedRectangleGeometry,
}

impl FocusRingOverlay {
    fn new(comp: &Compositor, parent: &ContainerVisual) -> windows::core::Result<Self> {
        let geom = comp.CreateRoundedRectangleGeometry()?;
        let sprite = comp.CreateSpriteShapeWithGeometry(&geom)?;
        let brush = comp.CreateColorBrushWithColor(UiColor {
            A: 210,
            R: 255,
            G: 255,
            B: 255,
        })?;
        sprite.SetStrokeBrush(&brush)?;
        sprite.SetStrokeThickness(2.0)?;
        let visual = comp.CreateShapeVisual()?;
        visual.SetBorderMode(CompositionBorderMode::Soft)?;
        visual.SetOpacity(0.0)?;
        visual.Shapes()?.Append(&sprite)?;
        parent.Children()?.InsertAtTop(&visual)?;
        Ok(Self { visual, geom, brush })
    }

    fn show(&self, rect: RectF, radius: f32, scale: f32) {
        let x = (rect.x * scale).round();
        let y = (rect.y * scale).round();
        let w = (rect.w * scale).round().max(1.0);
        let h = (rect.h * scale).round().max(1.0);
        let r = (radius * scale).max(6.0 * scale).min(w * 0.5).min(h * 0.5);
        let thick = (2.0 * scale).max(1.5);
        let _ = self.visual.SetOffset(Vector3 { x, y, z: 0.0 });
        let _ = self.visual.SetSize(Vector2 { x: w, y: h });
        let _ = self.geom.SetOffset(Vector2 {
            x: thick * 0.5,
            y: thick * 0.5,
        });
        let _ = self.geom.SetSize(Vector2 {
            x: (w - thick).max(1.0),
            y: (h - thick).max(1.0),
        });
        let _ = self.geom.SetCornerRadius(Vector2 { x: r, y: r });
        if let Ok(shapes) = self.visual.Shapes()
            && let Ok(first) = shapes.GetAt(0)
            && let Ok(ss) = first.cast::<windows::UI::Composition::CompositionSpriteShape>()
        {
            let _ = ss.SetStrokeThickness(thick);
        }
        let _ = self.visual.SetOpacity(1.0);
    }

    fn hide(&self) {
        let _ = self.visual.SetOpacity(0.0);
    }

    fn close(self, parent: &ContainerVisual) {
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.visual);
        }
        let _ = self.geom.Close();
        let _ = self.visual.Close();
    }
}

/// Dùng chung cho lớp chú giải thật và ảnh kiểm tra ngoại tuyến.
pub fn tip_layout(label: &str, anchor: RectF, bounds: RectF) -> (RectF, TextStyle) {
    tip_layout_at_edge(label, anchor, bounds, Edge::Top)
}

/// Keep tips inside the viewport in the same logical coordinates as the target.
/// Prefer opening toward the screen interior; flip if there is more space.
pub fn tip_layout_at_edge(label: &str, anchor: RectF, bounds: RectF, edge: Edge) -> (RectF, TextStyle) {
    let mx = 6_f32.min((bounds.w / 4.).max(0.));
    let my = 6_f32.min((bounds.h / 4.).max(0.));
    let left = bounds.x + mx;
    let top = bounds.y + my;
    let right = bounds.x + bounds.w - mx;
    let bottom = bounds.y + bounds.h - my;
    let available = (right - left).max(1.);
    let height = (bottom - top).max(1.);
    let mut style = TextStyle::new(13., 500);
    let natural = crate::text::measure(label, style, 4096.).unwrap_or((60., 16.)).0;
    let max = (available - 20.).clamp(1., 320.);
    if label.contains('\n') || natural > max {
        style.lines = 3;
    }
    let (tw, th) = crate::text::measure(label, style, max).unwrap_or((60., 16.));
    let w = (tw.ceil().min(max) + 20.).min(available);
    let h = (th.ceil() + 12.).min(height);
    let mut x = anchor.x + (anchor.w - w) * 0.5;
    let mut y = anchor.y + (anchor.h - h) * 0.5;
    let beside = |start: f32, span: f32, size: f32, lo: f32, hi: f32, forward: bool| {
        let after = start + span + 8.;
        let before = start - 8. - size;
        if (forward && after + size <= hi) || (before < lo && hi - after >= start - 8. - lo) {
            after
        } else {
            before
        }
    };
    if edge.vertical() {
        x = beside(anchor.x, anchor.w, w, left, right, edge == Edge::Left);
    } else {
        y = beside(anchor.y, anchor.h, h, top, bottom, edge == Edge::Top);
    }
    x = x.clamp(left, (right - w).max(left));
    y = y.clamp(top, (bottom - h).max(top));
    (RectF { x, y, w, h }, style)
}

struct TipOverlay {
    bounds: RectF,
    scale: f32,
    edge: Edge,
    anchor: RectF,
    label: String,
    root: ContainerVisual,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
    rect: RectF,
}

impl TipOverlay {
    fn padded_rect(&self) -> RectF {
        let r = self.rect;
        RectF { x: r.x - 24., y: r.y - 16., w: r.w + 48., h: r.h + 44. }
    }

    fn show(
        ui: &Ui,
        parent: &ContainerVisual,
        label: &str,
        anchor: RectF,
        scale: f32,
        bounds: RectF,
        edge: Edge,
    ) -> windows::core::Result<Self> {
        let (rect, style) = tip_layout_at_edge(label, anchor, bounds, edge);
        let RectF { x: tx, y: ty, w, h } = rect;
        let pad_x = 10.0;
        let pad_y = 6.0;
        let bg = Color::rgb(if ui.light() { 0xf9fafc } else { 0x2b2b2e });
        let (surface, pw, ph) = ui.painter().paint_surface(w, h, LAYER_PAD_PX, scale, &|rt| {
            // SAFETY: Vẽ hộp tooltip bo góc 10 px và chữ trắng 13 px.
            unsafe {
                if let Some(b) = solid_brush(rt, bg) {
                    rt.FillRoundedRectangle(
                        &windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: 0.0,
                                top: 0.0,
                                right: w,
                                bottom: h,
                            },
                            radiusX: 10.0,
                            radiusY: 10.0,
                        },
                        &b,
                    );
                }
            }
            draw_text_in(
                rt,
                label,
                style,
                RectF {
                    x: pad_x,
                    y: pad_y,
                    w: (w - pad_x * 2.0).max(1.0),
                    h: (h - pad_y * 2.0).max(1.0),
                },
                Align::Start,
                Align::Center,
                ui.ink_color(),
            );
        })?;

        let comp = ui.compositor();
        let root = comp.CreateContainerVisual()?;
        root.SetOffset(Vector3 {
            x: (tx * scale).round(),
            y: (ty * scale).round(),
            z: 0.0,
        })?;
        root.SetSize(Vector2 {
            x: (w * scale).round(),
            y: (h * scale).round(),
        })?;

        let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        let visual = comp.CreateSpriteVisual()?;
        visual.SetSize(Vector2 {
            x: pw as f32,
            y: ph as f32,
        })?;
        visual.SetOffset(Vector3 {
            x: -(LAYER_PAD_PX as f32),
            y: -(LAYER_PAD_PX as f32),
            z: 0.0,
        })?;
        visual.SetBrush(&brush)?;

        let shadow = comp.CreateDropShadow()?;
        shadow.SetColor(UiColor {
            A: 102,
            R: 0,
            G: 0,
            B: 0,
        })?;
        shadow.SetBlurRadius((20.0 * scale).min(100.0))?;
        shadow.SetOffset(Vector3 {
            x: 0.0,
            y: 6.0 * scale,
            z: 0.0,
        })?;
        visual.SetShadow(&shadow)?;

        root.Children()?.InsertAtTop(&visual)?;
        if !ui.is_reduced_motion() {
            root.SetOpacity(0.0)?;
            let v: Visual = root.cast()?;
            start_scalar_fade(comp, &v, h!("Opacity"), Some(0.0), 1.0, 140, 0);
        }
        parent.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            visual,
            surface,
            brush,
            rect,
            anchor,
            bounds,
            edge,
            scale,
            label: label.to_owned(),
        })
    }

    fn close(self, parent: &ContainerVisual) {
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.root);
        }
        let _ = self.visual.SetBrush(None::<&CompositionBrush>);
        let _ = self.brush.Close();
        let _ = self.surface.Close();
        let _ = self.visual.Close();
        let _ = self.root.Close();
    }
}

struct GhostOverlay {
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
    size: (f32, f32),
    grab_offset: (f32, f32),
}

impl GhostOverlay {
    #[allow(clippy::too_many_arguments)]
    fn show<A>(
        ui: &Ui,
        parent: &ContainerVisual,
        node: &Node<A>,
        laid: &Laid,
        color: Color,
        grab_offset: (f32, f32),
        cursor: (f32, f32),
        scale: f32,
    ) -> windows::core::Result<Self> {
        let ink = ui.ink();
        let (surface, pw, ph) =
            ui.painter()
                .paint_surface(laid.rect.w, laid.rect.h, LAYER_PAD_PX, scale, &|rt| {
                    draw_layer_to_target(ink, rt, node, laid, scale, color, false);
                })?;
        let comp = ui.compositor();
        let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        let visual = comp.CreateSpriteVisual()?;
        visual.SetSize(Vector2 {
            x: pw as f32,
            y: ph as f32,
        })?;
        visual.SetCenterPoint(Vector3 {
            x: pw as f32 * 0.5,
            y: ph as f32 * 0.5,
            z: 0.0,
        })?;
        visual.SetScale(Vector3 {
            x: 1.12,
            y: 1.12,
            z: 1.0,
        })?;
        visual.SetBrush(&brush)?;

        let shadow = comp.CreateDropShadow()?;
        shadow.SetColor(UiColor {
            A: 128,
            R: 0,
            G: 0,
            B: 0,
        })?;
        shadow.SetBlurRadius((10.0 * scale).min(100.0))?;
        shadow.SetOffset(Vector3 {
            x: 0.0,
            y: 6.0 * scale,
            z: 0.0,
        })?;
        visual.SetShadow(&shadow)?;

        let gx = ((cursor.0 - grab_offset.0) * scale).round() - LAYER_PAD_PX as f32;
        let gy = ((cursor.1 - grab_offset.1) * scale).round() - LAYER_PAD_PX as f32;
        visual.SetOffset(Vector3 { x: gx, y: gy, z: 0.0 })?;
        parent.Children()?.InsertAtTop(&visual)?;

        Ok(Self {
            visual,
            surface,
            brush,
            size: (laid.rect.w, laid.rect.h),
            grab_offset,
        })
    }

    fn move_to(&self, cursor: (f32, f32), scale: f32) {
        let gx = ((cursor.0 - self.grab_offset.0) * scale).round() - LAYER_PAD_PX as f32;
        let gy = ((cursor.1 - self.grab_offset.1) * scale).round() - LAYER_PAD_PX as f32;
        let _ = self.visual.SetOffset(Vector3 { x: gx, y: gy, z: 0.0 });
    }

    fn rect_at(&self, cursor: (f32, f32)) -> RectF {
        RectF {
            x: cursor.0 - self.grab_offset.0 - 16.0,
            y: cursor.1 - self.grab_offset.1 - 16.0,
            w: self.size.0 + 32.0,
            h: self.size.1 + 40.0,
        }
    }

    fn close(self, parent: &ContainerVisual) {
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.visual);
        }
        let _ = self.visual.SetBrush(None::<&CompositionBrush>);
        let _ = self.brush.Close();
        let _ = self.surface.Close();
        let _ = self.visual.Close();
    }
}

struct InputOverlay {
    /// Khung hoặc phần cuộn chứa ô gõ, nên chữ bị cắt, mờ và trượt cùng ô.
    parent: ContainerVisual,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
    phys_w: i32,
    phys_h: i32,
}

impl InputOverlay {
    fn raise(&self) {
        if let Ok(kids) = self.parent.Children() {
            let _ = kids.Remove(&self.visual);
            let _ = kids.InsertAtTop(&self.visual);
        }
    }

    fn close(self) {
        if let Ok(kids) = self.parent.Children() {
            let _ = kids.Remove(&self.visual);
        }
        let _ = self.visual.SetBrush(None::<&CompositionBrush>);
        let _ = self.brush.Close();
        let _ = self.surface.Close();
        let _ = self.visual.Close();
    }
}

const INPUT_CARET_WIDTH: f32 = 1.5;

#[derive(Clone, Debug)]
struct InputFieldState {
    frame_id: Key,
    target_id: usize,
    layer_key: Option<Key>,
    rect: RectF,
    pad: [f32; 4],
    hint: String,
    secret: bool,
    style: TextStyle,
    text: String,
    caret: usize,
    scroll_x: f32,
    /// Đầu kia của đoạn đang bôi đen.
    anchor: Option<usize>,
    comp: String,
    high_surrogate: Option<u16>,
    /// Chữ đã báo ra ngoài lần cuối, chỉ cho ô báo từng thay đổi.
    told: String,
    /// `Live::turn` đã làm theo.
    turn: u32,
    /// Bỏ `WM_CHAR` kế tiếp khi phím ký tự (như Dấu cách hoặc 1..9) đã được xử lý làm phím tắt ở `WM_KEYDOWN`.
    skip_char: Option<u16>,
}

impl InputFieldState {
    fn layout_width(&self, inner_w: f32) -> f32 {
        // Shape single-line input at full width so DirectWrite never measures an ellipsis.
        if self.style.lines == 1 { f32::INFINITY } else { inner_w }
    }

    /// Bên ngoài vừa tự đổi nội dung thì ô hiện theo.
    fn give(&mut self, value: &str, turn: u32) {
        if turn != self.turn {
            self.turn = turn;
            self.comp.clear();
            self.text = value.into();
            self.caret = value.chars().count();
            self.anchor = None;
            self.told = value.into();
        }
    }

    /// Đoạn đang bôi đen.
    fn selected(&self) -> Option<(usize, usize)> {
        let a = self.anchor.filter(|&a| a != self.caret)?;
        Some((a.min(self.caret), a.max(self.caret)))
    }

    fn selected_text(&self) -> Option<&str> {
        let (from, to) = self.selected()?;
        Some(&self.text[self.char_to_byte(from)..self.char_to_byte(to)])
    }

    /// Bỏ đoạn đang bôi đen. Nhiều bộ gõ sửa dấu bằng cách bôi đen chữ cũ rồi gõ đè.
    fn cut_selected(&mut self) -> bool {
        let range = self.selected();
        self.anchor = None;
        let Some((from, to)) = range else { return false };
        self.text.replace_range(self.char_to_byte(from)..self.char_to_byte(to), "");
        self.caret = from;
        true
    }

    /// Dời con trỏ, giữ Shift thì bôi đen theo.
    fn move_to(&mut self, caret: usize, shift: bool) {
        self.anchor = shift.then(|| self.anchor.unwrap_or(self.caret));
        self.caret = caret.min(self.text.chars().count());
    }

    /// Chữ để báo ra ngoài, gồm cả phần đang soạn, vì bộ gõ của Windows soạn nguyên một từ rồi mới chốt.
    /// Bộ gõ để ở "Unicode tổ hợp" gửi dấu rời, ghép lại để tìm và lưu cho đúng.
    fn value(&self) -> String {
        let at = self.char_to_byte(self.caret);
        let all = [&self.text[..at], &self.comp, &self.text[at..]].concat();
        if all.contains(|c| ('\u{300}'..='\u{36f}').contains(&c)) { crate::text::joined(&all) } else { all }
    }

    /// Xoá tới đầu từ, như Ctrl+Backspace ở mọi nơi khác.
    fn delete_word(&mut self) {
        if self.cut_selected() {
            return;
        }
        let before = |s: &Self| s.caret.checked_sub(1).and_then(|i| s.text.chars().nth(i));
        while before(self).is_some_and(char::is_whitespace) {
            self.backspace();
        }
        while before(self).is_some_and(|c| !c.is_whitespace()) {
            self.backspace();
        }
    }

    fn insert_str(&mut self, s: &str) {
        self.cut_selected();
        let byte_idx = self.char_to_byte(self.caret);
        self.text.insert_str(byte_idx, s);
        self.caret += s.chars().count();
    }

    fn backspace(&mut self) {
        if self.cut_selected() || self.caret == 0 {
            return;
        }
        let end = self.char_to_byte(self.caret);
        let start = self.char_to_byte(self.caret - 1);
        self.text.replace_range(start..end, "");
        self.caret -= 1;
    }

    fn delete(&mut self) {
        let len = self.text.chars().count();
        if self.cut_selected() || self.caret >= len {
            return;
        }
        let start = self.char_to_byte(self.caret);
        let end = self.char_to_byte(self.caret + 1);
        self.text.replace_range(start..end, "");
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map_or(self.text.len(), |(b, _)| b)
    }

    fn display_text(&self) -> (String, usize, usize) {
        if self.secret {
            return ("•".repeat(self.text.chars().count()), self.caret, self.caret);
        }
        if self.comp.is_empty() {
            return (self.text.clone(), self.caret, self.caret);
        }
        let b = self.char_to_byte(self.caret);
        let mut s = String::with_capacity(self.text.len() + self.comp.len());
        s.push_str(&self.text[..b]);
        s.push_str(&self.comp);
        s.push_str(&self.text[b..]);
        let comp_end = self.caret + self.comp.chars().count();
        (s, self.caret, comp_end)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CursorKind {
    Arrow,
    Hand,
    IBeam,
}

/// Corners of the hover light. A button that fills its frame takes the frame's corners, which the bar and the pill
/// move there from the button itself. Any other button without corners of its own gets small ones.
fn hover_radius<A>(st: &WinState<A>, frame: Key, t: &hit::Target<A>) -> f32 {
    if t.radius > 0.0 {
        return t.radius;
    }
    let Some(f) = st.frames.iter().find(|f| f.id == frame) else { return HOVER_RADIUS };
    let r = f.frame.rect;
    if t.rect.w >= r.w - 1.0 && t.rect.h >= r.h - 1.0 { f.frame.radius.into_iter().fold(0.0, f32::max) } else { HOVER_RADIUS }
}

const HOVER_RADIUS: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct TargetRef {
    frame_id: Key,
    target_id: usize,
}

struct ActivePress<A> {
    target: TargetRef,
    layer_key: Option<Key>,
    /// Vùng nút và hành động lúc bắt đầu nhấn: hàng đổi chỗ giữa lúc nhấn và lúc thả vẫn mở đúng nút đã nhấn.
    down_rect: RectF,
    click: Option<A>,
    drag_out: Option<A>,
    hold: Option<A>,
    hold_at: (f32, f32),
    hold_fired: bool,
    frame_press: bool,
    press_scale: f32,
    drag: Option<u64>,
    carry: Option<(u64, (f32, f32), RectF, bool)>,
    sort: Option<SortPress<A>>,
}

/// Một món [`crate::node::Sort`] đang bị nhấn hoặc đang được kéo.
struct SortPress<A> {
    id: u64,
    group: u64,
    make: fn(u64, Sorted) -> A,
    nest: bool,
    away: f32,
    down: (f32, f32),
    grab: (f32, f32),
    /// Các khung đi theo chuột và chỗ của chúng lúc bắt đầu kéo. Trống là dùng bóng.
    held: Vec<(Key, RectF)>,
    /// Bước báo gần nhất. `None` là chưa kéo đủ xa.
    last: Option<Sorted>,
}

// ---- Trạng thái bên trong cửa sổ `Win<A>` ----

/// Chỉ báo một lần, dù Composition và hẹn giờ cùng hoàn tất. Callback của Composition
/// giữ tham chiếu yếu để cửa sổ đóng hoặc bị huỷ không giữ lại hàng đợi.
struct FirstFrame {
    until: Instant,
    ready: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl FirstFrame {
    fn arm(wake: impl Fn() + Send + Sync + 'static) -> Option<Arc<Self>> {
        let until = Instant::now() + FIRST_FRAME_WAIT;
        let frame = Arc::new(Self {
            until,
            ready: AtomicBool::new(false),
            wake: Box::new(wake),
        });
        // SetTimer có mức tối thiểu 10 ms, đã hơn một khung ở 180 Hz. Chỉ hẹn một lần
        // lúc mở lớp phủ, không chặn luồng vẽ và không giữ luồng chờ lúc nghỉ.
        let pending = Arc::downgrade(&frame);
        std::thread::Builder::new().name("wait-frame".into()).spawn(move || {
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
            if let Some(frame) = pending.upgrade() { frame.signal(); }
        }).ok()?;
        Some(frame)
    }

    fn signal(&self) {
        if !self.ready.swap(true, Ordering::AcqRel) { (self.wake)(); }
    }
}

struct SortPeer<A> {
    window: std::rc::Weak<WinInner<A>>,
    group: u64,
    into_list: bool,
    dropped: fn(u64, u64, bool, bool, usize) -> A,
}

struct WinState<A> {
    sort_peer: Option<SortPeer<A>>,
    sort_sibling: std::rc::Weak<WinInner<A>>,
    pages: Option<paging::Pages<A>>,
    origin: (i32, i32),
    scale: f32,
    visible: bool,
    compact: bool,
    /// Chỗ trống giữ sẵn phía trên nội dung của lớp phủ thu gọn. 0 là ôm khít.
    bar_edge: Edge,
    drag_room: f32,
    first_commit: Option<Arc<FirstFrame>>,
    discarded_while_hidden: bool,
    saved_frames: Vec<Frame<A>>,
    #[cfg(test)]
    region_calls: usize,
    region: Option<Vec<region::Shape>>,
    desktop: Option<region::DesktopStrip>,
    tilt: Option<tilt::Tilt>,
    hwnd_rect: RECT,
    /// Phần cửa sổ được vẽ và nhận chuột, theo toạ độ màn hình. Ngoài phần này thì chuột rơi xuống app bên dưới.
    area: RECT,
    frames: Vec<FrameVisual<A>>,
    exiting_frames: Vec<FrameVisual<A>>,
    scrolls: HashMap<Key, f32>,
    tracking_mouse: bool,
    hovered_frame: Option<Key>,
    /// Khung đang được báo chỗ của chuột, xem [`Node::follow`].
    following: Option<(Key, Follow<A>)>,
    hovered_target: Option<TargetRef>,
    /// Chỗ con chuột ở lần rê gần nhất.
    pointer: (f32, f32),
    tip_pending: Option<TargetRef>,
    tip_overlay: Option<TipOverlay>,
    hover_overlay: Option<HoverOverlay>,
    focus_ring: Option<FocusRingOverlay>,
    kbd_focus: Option<TargetRef>,
    button_filter: Option<fn(&A) -> bool>,
    selected_button: Option<A>,
    lit_grip: Option<(Key, Key)>,
    grip_drag: Option<(Key, Key, f32)>,
    resize: Option<resize::Config<A>>,
    resizing: Option<resize::Drag>,
    active_press: Option<ActivePress<A>>,
    ghost: Option<GhostOverlay>,
    input_state: Option<InputFieldState>,
    input_overlay: Option<InputOverlay>,
    /// Số `turn` đã làm theo của từng nút cuộn.
    reveals: HashMap<Key, (u32, f32)>,
    thumbs: Thumbs,
    /// Có khung chứa ảnh cửa sổ còn đang trượt: đứng yên rồi mới đặt ảnh, vì ảnh không đi theo khung được.
    thumbs_wait: bool,
    cursor: CursorKind,
    wheel_accum: i32,
    pan: Option<paging::Pan<A>>,
    page_wheel: paging::WheelGesture,
    sort_scroll_timer: bool,
}

type AccessKey<A> = fn(u8) -> A;
type RawInput = Box<dyn Fn(u32, usize, isize) -> bool>;

struct PopupDrag {
    header: f32,
    moving: Cell<bool>,
    moved: Box<dyn Fn([i32; 2])>,
}

struct WinInner<A> {
    desktop: bool,
    widget_art: Option<HWND>,
    widget_timer: Cell<bool>,
    raw: std::cell::OnceCell<RawInput>,
    popup_drag: std::cell::OnceCell<PopupDrag>,
    ui: Rc<Ui>,
    hwnd: HWND,
    takes_keys: Cell<bool>,
    access_keys: Cell<Option<AccessKey<A>>>,
    /// Cửa sổ thường: có trong Alt+Tab, kéo đi được, không nằm đè lên app khác. Khung duy nhất của nó đặt ở (0, 0).
    framed: bool,
    /// The frame follows the window instead of the other way round, see [`Win::resizable`].
    resizable: bool,
    host_backdrop: Cell<bool>,
    hover: Cell<pilune_core::desktop::Hover>,
    file_drop_registered: Cell<bool>,
    dragging_out: Arc<AtomicBool>,
    host_root: ContainerVisual,
    on: Box<dyn Fn(Input<A>)>,
    state: RefCell<WinState<A>>,
}

/// Khối lưu trong `GWLP_USERDATA` để định tuyến WndProc về đúng `WinInner<A>` mà không dính kiểu tĩnh.
struct WndDispatch {
    target: Option<DesktopWindowTarget>,
    handle: Box<dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>,
}

pub struct Win<A: Clone + PartialEq + 'static> {
    inner: Rc<WinInner<A>>,
}

impl<A: Clone + PartialEq + 'static> Drop for Win<A> {
    fn drop(&mut self) {
        self.inner.ui.capture.remove(self.inner.hwnd, self.inner.widget_art);
        HOSTS.with_borrow_mut(|h| h.retain(|w| *w != self.inner.hwnd));
        APP_DRAGS.with_borrow_mut(|m| m.remove(&(self.inner.hwnd.0 as isize)));
        DRAG_HOOKS.with_borrow_mut(|m| m.remove(&(self.inner.hwnd.0 as isize)));
        DROP_HOOKS.with_borrow_mut(|m| m.remove(&(self.inner.hwnd.0 as isize)));
        // Giải phóng toàn bộ mặt vẽ Composition trước khi đóng HWND.
        {
            let mut st = self.inner.state.borrow_mut();
            let mut discarded = false;
            if let Some(tip) = st.tip_overlay.take() {
                tip.close(&self.inner.host_root);
                discarded = true;
            }
            if let Some(g) = st.ghost.take() {
                g.close(&self.inner.host_root);
                discarded = true;
            }
            if let Some(io) = st.input_overlay.take() {
                io.close();
                discarded = true;
            }
            self.inner.reset_pages(&mut st);
            st.thumbs.clear();
            if let Some(h) = st.hover_overlay.take() {
                h.close(&self.inner.host_root);
            }
            if let Some(fr) = st.focus_ring.take() {
                fr.close(&self.inner.host_root);
            }
            for f in st.frames.drain(..) {
                f.close(&self.inner.host_root);
                discarded = true;
            }
            for f in st.exiting_frames.drain(..) {
                f.close(&self.inner.host_root);
                discarded = true;
            }
            if discarded {
                self.inner.ui.schedule_trim();
            }
        }
        // SAFETY: Kiểm tra IsWindow trước khi DestroyWindow; WM_NCDESTROY sẽ giải phóng WndDispatch.
        unsafe {
            if self.inner.file_drop_registered.replace(false) && IsWindow(Some(self.inner.hwnd)).as_bool() {
                let _ = RevokeDragDrop(self.inner.hwnd);
            }
            if IsWindow(Some(self.inner.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.inner.hwnd), TIMER_SETTLE);
                let _ = KillTimer(Some(self.inner.hwnd), TIMER_TIP);
                let _ = KillTimer(Some(self.inner.hwnd), TIMER_HIDDEN_DISCARD);
                let _ = KillTimer(Some(self.inner.hwnd), TIMER_SORT_SCROLL);
                let _ = KillTimer(Some(self.inner.hwnd), TIMER_HOLD);
                let _ = DestroyWindow(self.inner.hwnd);
            }
        }
    }
}

impl<A: Clone + PartialEq + 'static> Win<A> {
    pub fn new(
        ui: &Rc<Ui>,
        takes_keys: bool,
        on: impl Fn(Input<A>) + 'static,
    ) -> windows::core::Result<Self> {
        Self::build(ui, takes_keys, None, false, false, on)
    }

    /// An unowned, non-activating tool window whose Z order is managed by the desktop host.
    pub fn desktop(ui: &Rc<Ui>, on: impl Fn(Input<A>) + 'static) -> windows::core::Result<Self> {
        Self::build(ui, false, None, false, true, on)
    }

    /// Cửa sổ thường của app, ví dụ Cài đặt. Bóng và góc bo do Windows vẽ, 52 px trên cùng dùng để kéo.
    pub fn window(ui: &Rc<Ui>, title: &str, on: impl Fn(Input<A>) + 'static) -> windows::core::Result<Self> {
        Self::build(ui, true, Some(title), false, false, on)
    }

    /// Like [`Self::window`], and the user or a tiling window manager decides its size once it is open.
    /// Lay the frame out for [`Self::client_size`] after every `WM_SIZE`.
    pub fn resizable(ui: &Rc<Ui>, title: &str, on: impl Fn(Input<A>) + 'static) -> windows::core::Result<Self> {
        Self::build(ui, true, Some(title), true, false, on)
    }

    fn build(
        ui: &Rc<Ui>,
        takes_keys: bool,
        title: Option<&str>,
        resizable: bool,
        desktop: bool,
        on: impl Fn(Input<A>) + 'static,
    ) -> windows::core::Result<Self> {
        let hinstance = ensure_window_classes()?;
        let framed = title.is_some();
        let sizes = if resizable { WS_THICKFRAME | WS_MAXIMIZEBOX } else { WINDOW_STYLE(0) };
        let (style, mut ex_style) = if framed {
            (WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | sizes, WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW)
        } else {
            (WS_POPUP, WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST)
        };
        if desktop { ex_style &= !WS_EX_TOPMOST; }
        if !takes_keys {
            ex_style |= WS_EX_NOACTIVATE;
        }
        let title = HSTRING::from(title.unwrap_or_default());

        // SAFETY: HOST_CLASS đã được đăng ký qua ensure_window_classes().
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                HOST_CLASS,
                &title,
                style,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinstance),
                None,
            )?
        };

        // An owned window follows the input window in Z order and is destroyed with it.
        let mut widget_art = None;
        let setup = (|| -> windows::core::Result<(
            DesktopWindowTarget,
            ContainerVisual,
            FocusRingOverlay,
        )> {
            let comp = ui.compositor();
            let interop: ICompositorDesktopInterop = comp.cast()?;
            let display = if desktop {
                use windows::Win32::UI::WindowsAndMessaging::{LWA_ALPHA, SetLayeredWindowAttributes, WS_EX_LAYERED, WS_EX_TRANSPARENT};
                // SAFETY: Both windows are ours. The full-opacity visual passes input even across threads.
                unsafe {
                    let art = CreateWindowExW(ex_style | WS_EX_LAYERED | WS_EX_TRANSPARENT, HOST_CLASS,
                        None, style, 0, 0, 1, 1, Some(hwnd), None, Some(hinstance), None)?;
                    SetLayeredWindowAttributes(art, Default::default(), 255, LWA_ALPHA)?;
                    widget_art = Some(art);
                    art
                }
            } else { hwnd };
            // SAFETY: Both targets belong to this thread with its dispatcher queue.
            let target = unsafe { interop.CreateDesktopWindowTarget(display, true)? };
            let root = comp.CreateContainerVisual()?;
            root.SetSize(Vector2 { x: 1.0, y: 1.0 })?;
            let host_root = comp.CreateContainerVisual()?;
            host_root.SetSize(Vector2 { x: 4096.0, y: 4096.0 })?;
            root.Children()?.InsertAtTop(&host_root)?;
            target.SetRoot(&root)?;
            let focus_ring = FocusRingOverlay::new(comp, &host_root)?;
            Ok((target, host_root, focus_ring))
        })();

        let (target, host_root, focus_ring) = match setup {
            Ok(v) => v,
            Err(e) => {
                // SAFETY: Dọn HWND vừa tạo nếu gắn Composition thất bại.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };

        let inner = Rc::new(WinInner {
            desktop,
            widget_art,
            widget_timer: Cell::new(false),
            ui: Rc::clone(ui),
            hwnd,
            takes_keys: Cell::new(takes_keys),
            access_keys: Cell::new(None),
            framed,
            resizable,
            host_backdrop: Cell::new(false),
            hover: Cell::new(pilune_core::desktop::Hover::Off),
            file_drop_registered: Cell::new(false),
            dragging_out: Arc::clone(&ui.dragging_out),
            host_root,
            on: Box::new(on),
            raw: Default::default(),
            popup_drag: Default::default(),
            state: RefCell::new(WinState {
                sort_peer: None,
                sort_sibling: std::rc::Weak::new(),
                pages: None,
                origin: (0, 0),
                scale: 1.0,
                visible: false,
                compact: false,
                bar_edge: Edge::Top,
                drag_room: 0.0,
                first_commit: None,
                discarded_while_hidden: false,
                saved_frames: Vec::new(),
                #[cfg(test)]
                region_calls: 0,
                region: None,
                desktop: None,
                tilt: None,
                hwnd_rect: RECT {
                    left: 0,
                    top: 0,
                    right: 1,
                    bottom: 1,
                },
                area: RECT { left: 0, top: 0, right: 1, bottom: 1 },
                frames: Vec::new(),
                exiting_frames: Vec::new(),
                scrolls: HashMap::new(),
                tracking_mouse: false,
                hovered_frame: None,
                following: None,
                hovered_target: None,
                pointer: (0.0, 0.0),
                tip_pending: None,
                tip_overlay: None,
                hover_overlay: None,
                focus_ring: Some(focus_ring),
                kbd_focus: None,
                button_filter: None,
                selected_button: None,
                lit_grip: None,
                grip_drag: None,
                resize: None,
                resizing: None,
                active_press: None,
                ghost: None,
                input_state: None,
                input_overlay: None,
                reveals: HashMap::new(),
                thumbs: Thumbs::default(),
                thumbs_wait: false,
                cursor: CursorKind::Arrow,
                wheel_accum: 0,
                pan: None,
                page_wheel: Default::default(),
                sort_scroll_timer: false,
            }),
        });

        let weak: Weak<WinInner<A>> = Rc::downgrade(&inner);
        let dispatch = Rc::new(WndDispatch {
            target: Some(target),
            handle: Box::new(move |hwnd, msg, wparam, lparam| {
                let inner = weak.upgrade()?;
                if msg == windows::Win32::UI::WindowsAndMessaging::WM_GETOBJECT
                    && lparam.0 as i32 == windows::Win32::UI::Accessibility::UiaRootObjectId
                {
                    return Some(access::connect(&inner, wparam, lparam));
                }
                let result = inner.on_msg(hwnd, msg, wparam, lparam);
                if matches!(msg, WM_KEYDOWN | WM_LBUTTONDOWN) {
                    access::focus_changed(hwnd);
                }
                result
            }),
        });
        let raw = Rc::into_raw(dispatch);
        // SAFETY: Lưu con trỏ `WndDispatch` vào `GWLP_USERDATA`; thu hồi đúng một lần trong `WM_NCDESTROY`.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        }
        inner.ui.capture.add(hwnd, inner.widget_art);
        HOSTS.with_borrow_mut(|h| h.push(hwnd));
        if framed {
            let (round, dark, frame) = (DWMWCP_ROUND, BOOL(1), MARGINS { cyTopHeight: 1, ..Default::default() });
            // SAFETY: Cửa sổ vừa tạo, các giá trị sống qua lời gọi. Không đặt được thì chỉ mất bóng hoặc góc bo.
            unsafe {
                if inner.ui.build >= 22_000 {
                    let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
                    let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
                }
                let _ = DwmExtendFrameIntoClientArea(hwnd, &frame);
                // Tính lại khung sau khi đã có chỗ xử lý WM_NCCALCSIZE, để thanh tiêu đề gốc biến mất.
                let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
            }
        }

        Ok(Self { inner })
    }

    pub fn raw_input(&self, handle: impl Fn(u32, usize, isize) -> bool + 'static) {
        let _ = self.inner.raw.set(Box::new(handle));
    }

    /// Số byte BGRA theo kích thước lớp nội dung, kể cả lớp đang mờ dần.
    pub fn layer_bytes(&self) -> usize {
        let st = self.inner.state.borrow();
        st.pages.as_ref().map_or(0, paging::Pages::bytes) + st.frames.iter().chain(&st.exiting_frames).map(|f| {
            f.view.pixel_bytes() + f.fading_views.iter().map(|v| v.set.pixel_bytes()).sum::<usize>()
        }).sum::<usize>()
    }

    /// Include the passive visual in desktop stacking and capture exclusions.
    pub fn widget_windows(&self) -> impl Iterator<Item = isize> {
        std::iter::once(self.hwnd().0 as isize).chain(self.inner.widget_art.map(|h| h.0 as isize))
    }

    pub fn hwnd(&self) -> HWND {
        self.inner.hwnd
    }

    /// Report hover changes and resolve the app from the same button’s menu action.
    pub fn drag_hover(&self, enabled: bool, map: fn(Option<&A>) -> A, app: fn(&A) -> Option<DropSite>) {
        let key = self.inner.hwnd.0 as isize;
        DRAG_HOOKS.with_borrow_mut(|hooks| {
            if !enabled {
                hooks.remove(&key);
                return;
            }
            hooks.entry(key).or_insert_with(|| {
                let weak = Rc::downgrade(&self.inner);
                let last = RefCell::new(None);
                Rc::new(move |pt| {
                    let inner = weak.upgrade()?;
                    let st = inner.state.try_borrow().ok()?;
                    let hit = pt.and_then(|(x, y)| {
                        let x = (x - st.origin.0) as f32 / st.scale;
                        let y = (y - st.origin.1) as f32 / st.scale;
                        Some(inner.find_target_at(&st, x, y)?.1)
                    });
                    let action = map(hit.and_then(|t| t.gesture(Gesture::Click)));
                    let id = hit.and_then(|t| t.gesture(Gesture::Right)).and_then(app);
                    drop(st);
                    if last.borrow().as_ref() != Some(&action) {
                        last.replace(Some(action.clone()));
                        inner.emit(vec![Input::Do(action)]);
                    }
                    if pt.is_none() {
                        last.replace(None);
                    }
                    id
                })
            });
        });
    }

    /// Đăng ký cửa sổ nhận kéo thả file (`CF_HDROP`) qua `RegisterDragDrop`.
    /// Trả về `IDropTarget` đã đăng ký để kiểm thử có thể gọi thẳng các hàm kéo thả.
    pub fn accept_files(&self) -> windows::core::Result<IDropTarget> {
        ensure_ole()?;
        if self.inner.file_drop_registered.replace(false) {
            // SAFETY: Huỷ bản đăng ký cũ trước khi đăng ký lại trên cùng cửa sổ.
            unsafe {
                let _ = RevokeDragDrop(self.inner.hwnd);
            }
        }
        let weak_emit = Rc::downgrade(&self.inner);
        let key = self.inner.hwnd.0 as isize;
        DROP_HOOKS.with_borrow_mut(|m| {
            m.insert(
                key,
                Rc::new(move |ev| {
                    if let Some(inner) = weak_emit.upgrade() {
                        inner.emit(vec![Input::FileDrop(ev)]);
                    }
                }),
            );
        });
        let target: IDropTarget = FileDropTarget {
            hwnd: key,
            dragging_out: Arc::clone(&self.inner.dragging_out),
            accepted: AtomicBool::new(false),
        }
        .into();
        // SAFETY: `self.inner.hwnd` thuộc luồng STA hiện tại đã `OleInitialize`; `Drop` của `Win` sẽ gọi `RevokeDragDrop`.
        if let Err(e) = unsafe { RegisterDragDrop(self.inner.hwnd, &target) } {
            DROP_HOOKS.with_borrow_mut(|m| m.remove(&key));
            return Err(e);
        }
        self.inner.file_drop_registered.set(true);
        Ok(target)
    }

    /// Let Windows drag an overlay by the top of its frame, leaving interactive controls clickable.
    pub fn drag_header(&self, height: f32, moved: impl Fn([i32; 2]) + 'static) {
        let _ = self.inner.popup_drag.set(PopupDrag {
            header: height,
            moving: Cell::new(false),
            moved: Box::new(moved),
        });
    }

    pub fn dragging_header(&self) -> bool {
        self.inner.popup_drag.get().is_some_and(|drag| drag.moving.get())
    }

    /// Góc trên trái màn hình (pixel thật) và tỉ lệ hiển thị (`1.0` = 100%).
    pub fn origin(&self, x: i32, y: i32, scale: f32) {
        let s = if scale > 0.0 && scale.is_finite() {
            scale
        } else {
            1.0
        };
        let mut st = self.inner.state.borrow_mut();
        let scale_changed = (st.scale - s).abs() > 1e-4;
        let origin_changed = st.origin != (x, y);
        if scale_changed || origin_changed {
            self.inner.reset_pages(&mut st);
        }
        st.origin = (x, y);
        st.scale = s;

        if scale_changed && !st.frames.is_empty() {
            let frames: Vec<Frame<A>> = st.frames.iter().map(|f| f.frame.clone()).collect();
            drop(st);
            self.inner.apply_frames(frames, true);
        } else if origin_changed {
            self.inner.sync_hwnd_bounds(&mut st, true);
        }
    }

    /// Cập nhật một cụm độc lập trên thanh, giữ nguyên khung và thứ tự lớp.
    /// Không dùng cho khung chứa ô nhập liệu, cửa sổ con hoặc vùng cuộn.
    pub fn replace_fixed(&self, mut next: Frame<A>) -> bool {
        let mut st = self.inner.state.borrow_mut();
        let WinState { frames, scale, scrolls, .. } = &mut *st;
        let Some(f) = frames.iter_mut().find(|f| f.id == next.id) else { return false };
        if f.frame.rect != next.rect || f.held.is_some() { return false; }
        layer::lift(&mut next.content, next.id);
        let Ok(discarded) = f.update(&self.inner.ui, next, *scale, false, false, scrolls) else { return false };
        self.inner.refresh_hover(&mut st);
        self.inner.arm_settle_timer(&st, Instant::now());
        if discarded { self.inner.ui.schedule_trim(); }
        true
    }

    /// Chỉ dùng với các cột trang trí trong hàng cao cố định. Nếu lớp vừa
    /// bị thu hồi hoặc đang lật trang thì bên gọi dựng lại theo đường thường.
    pub fn centered_heights(&self, frame: Key, heights: &[(Key, f32)]) -> bool {
        let ui = &self.inner.ui;
        let mut st = self.inner.state.borrow_mut();
        if ui.is_reduced_motion() || st.pages.as_ref().is_some_and(paging::Pages::busy) {
            return false;
        }
        st.frames.iter_mut().find(|f| f.id == frame)
            .is_some_and(|f| f.view.centered_heights(ui.compositor(), heights).unwrap_or(false))
    }

    /// So sánh với lần trước rồi chuyển động tới.
    pub fn set(&self, frames: Vec<Frame<A>>) {
        self.inner.apply_frames(frames, false);
    }

    /// Chỉ áp dụng nhịp trượt trong lượt dựng thanh này.
    pub fn set_slide(&self, frames: Vec<Frame<A>>, percent: u16) {
        let ui = &self.inner.ui;
        let reduced = ui.is_reduced_motion();
        let (smooth, scale) = crate::spring::tune();
        ui.reduced_motion(reduced || percent == 0);
        ui.set_motion(smooth, scale * f32::from(percent) / 100.);
        self.set(frames);
        ui.set_motion(smooth, scale);
        ui.reduced_motion(reduced);
    }

    /// Đổi tỉ lệ hiển thị và cập nhật khung trong một lượt, không nháy hay nhảy vị trí cửa sổ.
    pub fn rescale(&self, scale: f32, frames: Vec<Frame<A>>) {
        let s = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
        let scale_changed = {
            let mut st = self.inner.state.borrow_mut();
            let changed = (st.scale - s).abs() > 1e-4;
            st.scale = s;
            changed
        };
        self.inner.apply_frames(frames, scale_changed);
    }

    pub fn is_visible(&self) -> bool {
        self.inner.state.borrow().visible
    }

    /// Chốt lúc còn ẩn để lớp phủ game chỉ chiếm phần có nội dung và bóng. Bỏ thu gọn thì làm ngay cả khi đang hiện,
    /// không thì game đóng lúc Start còn mở là pill kẹt thu gọn, lần nở nào cũng phải dời góc cửa sổ.
    pub fn compact_overlay(&self, compact: bool) {
        let mut st = self.inner.state.borrow_mut();
        if (!st.visible || !compact) && !self.inner.framed && st.compact != compact {
            st.compact = compact;
            let area = st.area;
            self.inner.apply_area(&mut st, area);
            self.inner.sync_region(&mut st);
        }
    }

    pub fn link_sort(&self, list: &Self, group: u64, dropped: fn(u64, u64, bool, bool, usize) -> A) {
        for (source, target, into_list) in [(self, list, true), (list, self, false)] {
            source.inner.state.borrow_mut().sort_peer = Some(SortPeer {
                window: Rc::downgrade(&target.inner), group, into_list, dropped,
            });
        }
    }

    pub fn unlink_sort(&self) {
        if let Some(link) = self.inner.state.borrow_mut().sort_peer.take()
            && let Some(other) = link.window.upgrade()
        {
            other.state.borrow_mut().sort_peer = None;
        }
    }

    /// Two overlays sharing the same monitor coordinates form one sortable row.
    pub fn share_sort_row(&self, other: &Self, enabled: bool) {
        for (source, target) in [(self, other), (other, self)] {
            source.inner.state.borrow_mut().sort_sibling =
                if enabled { Rc::downgrade(&target.inner) } else { std::rc::Weak::new() };
        }
    }

    pub fn bar_edge(&self, edge: Edge) {
        self.inner.state.borrow_mut().bar_edge = edge;
    }

    /// Lớp phủ thu gọn chứa món kéo được: giữ sẵn `room` phía trên và ghim mép trái vào mép màn hình,
    /// để kéo một món không phải dời góc cửa sổ từng pixel. Phần trống nằm ngoài vùng cửa sổ nên không chặn chuột.
    pub fn drag_room(&self, room: f32) {
        self.inner.state.borrow_mut().drag_room = room;
    }

    /// Chờ Composition nhận lớp phủ đầu tiên nhưng vẫn cho luồng giao diện nhận phím thả Alt.
    /// Mỗi lần mở có cờ riêng, nên phản hồi muộn không thể mở lại bảng đã huỷ.
    pub fn first_frame_ready(&self, wake: impl Fn() + Send + Sync + 'static) -> bool {
        let mut st = self.inner.state.borrow_mut();
        if st.visible || !st.compact { return true; }
        if let Some(frame) = &st.first_commit {
            // Nếu đang có tin khác thì kiểm tra luôn trên lượt dựng này.
            return frame.ready.load(Ordering::Acquire) || Instant::now() >= frame.until;
        }
        self.inner.sync_hwnd_bounds(&mut st, true);
        let Some(ready) = FirstFrame::arm(wake) else { return true; };
        let pending = Arc::downgrade(&ready);
        let sent = self.inner.ui.compositor().RequestCommitAsync().and_then(|action| {
            action.when(move |_| {
                if let Some(frame) = pending.upgrade() { frame.signal(); }
            })
        });
        // Khi thiết bị vẽ vừa bị đặt lại, vẫn để người dùng mở bảng theo đường thông thường.
        if sent.is_err() { return true; }
        st.first_commit = Some(ready);
        false
    }

    pub fn visible(&self, on: bool) {
        let (show_cmd, need_rebuild) = {
            let mut st = self.inner.state.borrow_mut();
            st.first_commit = None;
            if st.visible == on {
                return;
            }
            for frame in &mut st.frames {
                frame.view.cover_visible(self.inner.ui.compositor(), on);
            }
            if on {
                // SAFETY: Huỷ bộ hẹn bỏ mặt vẽ khi mở lại trước 15 giây.
                unsafe {
                    let _ = KillTimer(Some(self.inner.hwnd), TIMER_HIDDEN_DISCARD);
                }
                let rebuild = st.discarded_while_hidden;
                st.discarded_while_hidden = false;
                let saved = if rebuild {
                    Some(std::mem::take(&mut st.saved_frames))
                } else {
                    None
                };
                (SW_SHOWNOACTIVATE, saved)
            } else {
                st.visible = false;
                if let Some(d) = &mut st.desktop { d.sync(None); }
                for f in st.exiting_frames.drain(..) { f.close(&self.inner.host_root); }
                // Dọn trạng thái tương tác tạm và hẹn bỏ mặt vẽ sau 15 giây nếu vẫn ẩn.
                self.inner.reset_pages(&mut st);
                st.thumbs.clear();
                st.hovered_frame = None;
                st.hovered_target = None;
                st.tip_pending = None;
                st.kbd_focus = None;
                if let Some(fr) = &st.focus_ring {
                    fr.hide();
                }
                if let Some(ho) = st.hover_overlay.take() {
                    ho.close(&self.inner.host_root);
                }
                if let Some(tip) = st.tip_overlay.take() {
                    tip.close(&self.inner.host_root);
                }
                if let Some(g) = st.ghost.take() {
                    g.close(&self.inner.host_root);
                }
                st.sort_scroll_timer = false;
                // SAFETY: Huỷ timer tooltip, tự cuộn và đặt timer bỏ mặt vẽ sau 15 giây.
                unsafe {
                    let _ = KillTimer(Some(self.inner.hwnd), TIMER_TIP);
                    let _ = KillTimer(Some(self.inner.hwnd), TIMER_SORT_SCROLL);
                    let _ = KillTimer(Some(self.inner.hwnd), TIMER_HOLD);
                    let _ = SetTimer(
                        Some(self.inner.hwnd),
                        TIMER_HIDDEN_DISCARD,
                        TRIM_DELAY_MS,
                        None,
                    );
                }
                (SW_HIDE, None)
            }
        };

        if let Some(frames) = need_rebuild {
            self.inner.apply_frames(frames, true);
        }
        if on {
            let mut st = self.inner.state.borrow_mut();
            self.inner.sync_hwnd_bounds(&mut st, true);
            st.visible = true;
            self.inner.sync_region(&mut st);
            self.inner.sync_thumbs(&mut st);
        }
        // Gọi ShowWindow ngoài `borrow_mut` để tránh tái nhập WndProc.
        // SAFETY: Hiện (không cướp tiêu điểm) hoặc ẩn cửa sổ thuộc tiến trình hiện tại.
        unsafe {
            let _ = ShowWindow(self.inner.hwnd, show_cmd);
            if let Some(art) = self.inner.widget_art { let _ = ShowWindow(art, show_cmd); }
        }
    }

    /// Install a virtual-key handler only on the popup that owns the keyboard.
    pub fn access_keys(&self, make: Option<fn(u8) -> A>) {
        self.inner.access_keys.set(make);
    }

    /// Cho phép hay thôi lấy quyền gõ khi được bấm. Bảng mở bằng rê chuột thì không, mở bằng cách bấm thì có.
    pub fn takes_keys(&self, on: bool) {
        self.inner.takes_keys.set(on);
    }

    /// Đưa cửa sổ thường lên trước, kể cả khi đang thu nhỏ.
    pub fn bring(&self) {
        // SAFETY: Cửa sổ thuộc tiến trình hiện tại.
        unsafe {
            let _ = ShowWindow(self.inner.hwnd, SW_SHOWNORMAL);
        }
        self.foreground();
    }

    fn foreground(&self) {
        // SAFETY: Tin chuột rỗng không di chuyển hay bấm chuột, cửa sổ thuộc luồng này.
        unsafe {
            #[cfg(not(test))]
            {
                use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
                let nudge = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
                SendInput(&[nudge], size_of::<INPUT>() as i32);
            }
            let _ = SetForegroundWindow(self.inner.hwnd);
            let _ = SetFocus(Some(self.inner.hwnd));
        }
    }

    /// Size of the window in pixels, for [`Self::resizable`].
    pub fn client_size(&self) -> (i32, i32) {
        let r = self.inner.state.borrow().hwnd_rect;
        (r.right - r.left, r.bottom - r.top)
    }

    pub fn is_minimized(&self) -> bool {
        // SAFETY: Only reads the state of this window.
        unsafe { IsIconic(self.inner.hwnd).as_bool() }
    }

    pub fn toggle_maximize(&self) {
        // SAFETY: The window belongs to this thread.
        unsafe {
            let show = if IsZoomed(self.inner.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
            let _ = ShowWindow(self.inner.hwnd, show);
        }
    }

    pub fn minimize(&self) {
        // SAFETY: Cửa sổ thuộc tiến trình hiện tại.
        unsafe {
            let _ = ShowWindow(self.inner.hwnd, SW_MINIMIZE);
        }
    }

    /// Restrict keyboard navigation to visible buttons matching the filter.
    pub fn focus_buttons(&self, filter: Option<fn(&A) -> bool>, advance: bool) -> bool {
        let mut st = self.inner.state.borrow_mut();
        st.button_filter = filter;
        let selected = self.inner.select_button(&mut st, i32::from(advance));
        drop(st);
        access::focus_changed(self.inner.hwnd);
        selected
    }

    pub fn focus(&self) {
        if !self.inner.takes_keys.get() {
            return;
        }
        self.foreground();
        let mut st = self.inner.state.borrow_mut();
        // Bảng nhiều trang nhận phím mũi tên cho tới khi người dùng bấm vào ô nhập.
        if st.pages.is_none() {
            self.inner.autofocus_input(&mut st);
        }
        drop(st);
        access::focus_changed(self.inner.hwnd);
    }

    /// Hích lớp của nút mang khoá này: nó nảy lên rồi tự về chỗ, không phải vẽ lại.
    pub fn kick(&self, key: Key, how: Kick) {
        if self.inner.ui.is_reduced_motion() {
            return;
        }
        let mut st = self.inner.state.borrow_mut();
        let now = Instant::now();
        let comp = self.inner.ui.compositor();
        if st.frames.iter_mut().any(|f| f.view.kick(comp, key, how, now)) {
            self.inner.arm_settle_timer(&st, now);
        }
    }

    /// Where the pointer is, if frame `id` is the topmost one under it.
    pub fn pointer_on(&self, id: Key) -> Option<RectF> {
        let st = self.inner.state.borrow();
        let (x, y) = st.pointer;
        let f = self.inner.find_frame_at(&st, x, y).filter(|f| st.hovered_frame == Some(id) && f.frame.id == id)?;
        Some(RectF { x, w: 0.0, ..f.frame.rect })
    }

    /// Chỗ đích của nút hoặc khung, tính từ `origin` (không phải vị trí đang trượt qua).
    pub fn rect_of(&self, id: Key) -> Option<RectF> {
        let st = self.inner.state.borrow();
        for f in &st.frames {
            if f.id == id {
                return Some(f.frame.rect);
            }
            if let Some(r) = find_key_rect(
                &f.frame.content,
                &f.laid,
                id,
                (f.frame.rect.x, f.frame.rect.y),
                &st.scrolls,
            ) {
                return Some(r);
            }
        }
        None
    }

    /// Same clipped rows and insertion rule as a local reorder, for a drag from another window.
    pub fn sort_gap(&self, group: u64, exclude: u64, x: f32, y: f32) -> Option<(u64, bool, RectF, bool)> {
        let st = self.inner.state.borrow();
        let marks: Vec<_> = st.frames.iter().flat_map(|f| &f.hit.targets).filter_map(|t| {
            let s = t.sort.as_ref().filter(|s| s.group == group && !s.source && s.id != exclude)?;
            let rect = match t.clip {
                Some(c) => hit::rect_intersect(t.rect, c)?,
                None => t.rect,
            };
            Some((s.id, rect))
        }).collect();
        let Sorted::Near(id, after) = nearest(&marks, x, y, false, f32::INFINITY, false)? else { return None };
        let r = marks.iter().find(|m| m.0 == id)?.1;
        let full = marks.len() > 1 && !marks.iter().any(|m| m.0 != id && m.1.y < r.y + r.h && r.y < m.1.y + m.1.h);
        Some((id, after, r, full))
    }

    pub fn settled(&self) -> bool {
        let mut st = self.inner.state.borrow_mut();
        self.inner.cleanup_expired(&mut st);
        if st.pages.as_ref().is_some_and(paging::Pages::busy) { return false; }
        let now = Instant::now();
        let all_done = st.exiting_frames.is_empty() && st.frames.iter().all(|f| f.is_settled(now));
        if all_done {
            self.inner.sync_hwnd_bounds(&mut st, true);
        }
        all_done
    }

    #[cfg(test)]
    pub(crate) fn debug_clip_size(&self, id: Key) -> Option<(f32, f32)> {
        let st = self.inner.state.borrow();
        let f = st.frames.iter().find(|f| f.id == id)?;
        let sz = f.size_track.target;
        Some((sz.x, sz.y))
    }
}

impl<A: Clone + PartialEq + 'static> WinInner<A> {
    fn emit(&self, inputs: Vec<Input<A>>) {
        for inp in inputs {
            (self.on)(inp);
        }
    }

    fn sync_host_backdrop(&self, on: bool) {
        let on = on && !self.ui.glass_failed();
        if self.host_backdrop.get() == on {
            return;
        }
        let val = BOOL(i32::from(on));
        // SAFETY: HWND còn sống, val và margins hợp lệ suốt lời gọi DWM.
        unsafe {
            let result = DwmSetWindowAttribute(
                self.hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const val).cast(), size_of::<BOOL>() as u32,
            );
            let enabled = on && result.is_ok();
            self.host_backdrop.set(enabled);
            if on && !enabled {
                self.ui.glass_failed.set(true);
            }
            if !self.framed {
                let margins = if enabled {
                    MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }
                } else {
                    MARGINS::default()
                };
                let _ = DwmExtendFrameIntoClientArea(self.hwnd, &margins);
            }
        }
    }

    fn apply_frames(&self, mut frames: Vec<Frame<A>>, force_scale_refresh: bool) {
        #[cfg(feature = "measure")]
        let _span = crate::measure::span("Win");
        if self.ui.build >= 22_000 {
            self.sync_host_backdrop(frames.iter().any(|f| matches!(f.fill, Fill::Glass(_))));
        }
        for f in &mut frames {
            layer::lift(&mut f.content, f.id);
        }
        let mut st = self.state.borrow_mut();
        if st.pages.as_ref().is_some_and(paging::Pages::busy) { self.reset_pages(&mut st); }
        st.discarded_while_hidden = false;
        st.saved_frames.clear();
        let focused = st.kbd_focus.and_then(|tr| self.get_target(&st, tr))
            .map(|t| (t.rect, t.gesture(Gesture::Click).cloned()));
        let now = Instant::now();
        let scale = st.scale;
        let reduced = self.ui.is_reduced_motion();
        let mut discarded = false;

        // Xoá ngay các khung đang rời đã hết hạn.
        let mut keep_exit = Vec::new();
        for ef in st.exiting_frames.drain(..) {
            if reduced || ef.exiting_until.is_none_or(|t| now >= t) {
                ef.close(&self.host_root);
                discarded = true;
            } else {
                keep_exit.push(ef);
            }
        }
        st.exiting_frames = keep_exit;

        let new_ids: HashSet<Key> = frames.iter().map(|f| f.id).collect();
        let mut existing: HashMap<Key, FrameVisual<A>> =
            st.frames.drain(..).map(|f| (f.id, f)).collect();

        // 1. Khung biến mất khỏi danh sách mới -> thu về `into` hoặc mờ đi.
        let mut removed = Vec::new();
        existing.retain(|k, _| {
            let keep = new_ids.contains(k);
            if !keep {
                removed.push(*k);
            }
            true
        });
        for key in removed {
            if let Some(mut old) = existing.remove(&key) {
                if reduced || !st.visible {
                    old.close(&self.host_root);
                    discarded = true;
                } else if old.begin_exit(&self.ui, scale).is_ok() {
                    st.exiting_frames.push(old);
                } else {
                    old.close(&self.host_root);
                    discarded = true;
                }
            }
        }

        // 2. Nới cửa sổ TRƯỚC khi mở khung mới / khung lớn hơn để không bị cắt hình lúc trượt.
        let mut pre_union: Option<RectF> = None;
        for f in &frames {
            let m = f.shadow.margin();
            let mut r = f.rect;
            if let Some(from) = f.from
                && !existing.contains_key(&f.id)
            {
                r = rect_union(r, from);
            }
            let padded = RectF {
                x: r.x - m[0],
                y: r.y - m[1],
                w: r.w + m[0] + m[2],
                h: r.h + m[1] + m[3],
            };
            pre_union = Some(pre_union.map_or(padded, |u| rect_union(u, padded)));
        }
        if let Some(u) = pre_union {
            self.expand_hwnd_to_include(&mut st, u);
        }

        // 3. Tạo mới, khôi phục khung cùng `id` đang đóng dở (giữ đà), hoặc cập nhật khung hiện có.
        let mut next_frames = Vec::with_capacity(frames.len());
        let mut added = Vec::new();
        for f in frames {
            let id = f.id;
            if let Some(mut fv) = existing.remove(&id) {
                discarded |= updated(fv.update(&self.ui, f, scale, force_scale_refresh, false, &mut st.scrolls));
                next_frames.push(fv);
            } else if let Some(pos) = st.exiting_frames.iter().position(|ef| ef.id == id) {
                let mut fv = st.exiting_frames.remove(pos);
                fv.exiting_until = None;
                discarded |= updated(fv.update(&self.ui, f, scale, force_scale_refresh, true, &mut st.scrolls));
                next_frames.push(fv);
            } else if let Ok(fv) =
                FrameVisual::new(&self.ui, &self.host_root, f, scale, &mut st.scrolls)
            {
                added.push(next_frames.len());
                next_frames.push(fv);
            }
        }
        st.frames = next_frames;
        self.sync_tilt(&mut st);

        // Khung mới được tạo ở trên cùng, đưa nó xuống dưới khung đứng ngay sau nó trong danh sách.
        if let Ok(kids) = self.host_root.Children() {
            for &i in added.iter().rev() {
                let Some(above) = st.frames.get(i + 1) else { continue };
                let _ = kids.Remove(&st.frames[i].root);
                let _ = kids.InsertBelow(&st.frames[i].root, &above.root);
            }
        }

        // Rồi đưa các lớp phủ lên trên cùng lại.
        let overlays: [Option<Visual>; 4] = [
            st.hover_overlay.as_ref().and_then(|o| o.root.cast().ok()),
            st.focus_ring.as_ref().and_then(|o| o.visual.cast().ok()),
            st.tip_overlay.as_ref().and_then(|o| o.root.cast().ok()),
            st.ghost.as_ref().and_then(|o| o.visual.cast().ok()),
        ];
        if let Ok(kids) = self.host_root.Children()
            && !added.is_empty()
        {
            for v in overlays.iter().flatten() {
                // Phải gỡ ra rồi chèn lại, Windows không cho chèn thứ đang có cha.
                let _ = kids.Remove(v);
                let _ = kids.InsertAtTop(v);
            }
        }

        // Đồng bộ lại trạng thái ô gõ nếu vẫn còn tồn tại.
        self.sync_input_after_frames(&mut st);
        self.refresh_focus(&mut st, focused);
        self.reveal_kids(&mut st);
        self.refresh_hover(&mut st);
        if st.active_press.as_ref().and_then(|p| p.sort.as_ref()).is_some_and(|s| s.last.is_some()) {
            self.sync_sort_scroll(&mut st);
        }

        // Nếu mọi lò xo đã đứng yên ngay (như reduced_motion hoặc không có animation) thì thu cửa sổ luôn.
        let all_done = st.exiting_frames.is_empty() && st.frames.iter().all(|f| f.is_settled(now));
        if all_done {
            self.sync_hwnd_bounds(&mut st, true);
            // SAFETY: Không còn chuyển động nào đang chạy -> hủy timer settle.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SETTLE);
            }
        } else {
            self.sync_region(&mut st);
            self.arm_settle_timer(&st, now);
        }

        self.sync_thumbs(&mut st);
        if discarded {
            self.ui.schedule_trim();
        }
    }

    /// New content keeps the keyboard focus on the button that had it, or on the one in its place.
    fn refresh_focus(&self, st: &mut WinState<A>, old: Option<(RectF, Option<A>)>) {
        let (Some(tr), Some((rect, action)), None) = (st.kbd_focus, old, &st.input_state) else { return };
        let center = |r: RectF| (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let (x, y) = center(rect);
        let far = |t: &&hit::Target<A>| { let (a, b) = center(t.rect); (a - x).abs() + (b - y).abs() };
        let found = st.frames.iter().find(|f| f.id == tr.frame_id).and_then(|f| {
            f.hit.targets.iter().filter(|t| action.is_some() && t.gesture(Gesture::Click) == action.as_ref())
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .or_else(|| f.hit.targets.get(tr.target_id).filter(|t| hit::rect_contains(t.rect, x, y)))
        });
        let at = found.map(|t| (t.id, t.rect, t.radius));
        st.kbd_focus = at.map(|(target_id, ..)| TargetRef { target_id, ..tr });
        let Some(ring) = st.focus_ring.as_ref().filter(|r| r.visual.Opacity().is_ok_and(|o| o > 0.)) else { return };
        match at {
            Some((_, rect, radius)) => ring.show(rect, radius, st.scale),
            None => ring.hide(),
        }
    }

    /// Nội dung vừa đổi dưới con chuột đứng yên: vệt sáng phải theo nút đang nằm ở đó, không giữ cỡ của nút cũ.
    fn refresh_hover(&self, st: &mut WinState<A>) {
        let (x, y) = st.pointer;
        let current = st.hovered_target.and_then(|_| self.find_target_at(st, x, y));
        let lit = current.and_then(|(id, t)| Some((id, t.hover_rect(), t.clip, hover_radius(st, id, t), t.hover?, t.instant_tip)));
        if let Some(tip) = &st.tip_overlay {
            let current_tip = current.and_then(|(id, t)| {
                let tr = TargetRef { frame_id: id, target_id: t.id };
                (st.hovered_target == Some(tr) && t.tip).then_some((t.feedback_rect(), t.label.as_ref()?))
            });
            if let Some((anchor, label)) = current_tip {
                let (w, h) = self.room(st);
                let bounds = RectF { x: 0., y: 0., w, h };
                if tip.label != *label || tip.scale != st.scale || tip.bounds != bounds || tip.edge != st.bar_edge {
                    // A change in scale, available room or text can change wrapping.
                    let label = label.clone();
                    self.show_tip(st, &label, anchor);
                } else if tip.anchor != anchor {
                    // The same slot can move under the pointer. Reuse its surface.
                    let (at, _) = tip_layout_at_edge(label, anchor, bounds, st.bar_edge);
                    let offset = Vector3 {
                        x: (at.x * st.scale).round(),
                        y: (at.y * st.scale).round(),
                        z: 0.,
                    };
                    if let Some(tip) = &mut st.tip_overlay {
                        let _ = tip.root.SetOffset(offset);
                        tip.rect = at;
                        tip.anchor = anchor;
                        let padded = tip.padded_rect();
                        self.expand_hwnd_to_include(st, padded);
                    }
                }
            } else {
                self.cancel_tip(st);
            }
        }
        let comp = self.ui.compositor();
        if let Some((id, rect, clip, radius, color, instant)) = lit {
            let scale = st.scale;
            if let Some(ho) = self.hover_overlay(st, id) {
                ho.show(comp, rect, clip, radius, color, scale, self.ui.is_reduced_motion() || instant, false);
            }
        } else if let Some(ho) = &mut st.hover_overlay {
            ho.hide(comp, true);
        }
    }

    fn hover_overlay<'a>(&self, st: &'a mut WinState<A>, id: Key) -> Option<&'a mut HoverOverlay> {
        if st.hover_overlay.is_none() {
            st.hover_overlay = HoverOverlay::new(self.ui.compositor(), &self.host_root, st.focus_ring.as_ref()?).ok();
        }
        let hover = st.hover_overlay.as_mut()?;
        let frame = st.frames.iter().find(|f| f.id == id)?;
        if hover.follow_frame(self.ui.compositor(), frame).is_err() {
            hover.hide(self.ui.compositor(), true);
        }
        Some(hover)
    }

    /// Cuộn tới con mà nút cuộn muốn cho thấy, và quên vị trí cuộn của những nút không còn nữa.
    fn reveal_kids(&self, st: &mut WinState<A>) {
        let mut seen = HashSet::new();
        for i in 0..st.frames.len() {
            let mut wants = Vec::new();
            let f = &st.frames[i];
            find_scrolls(&f.frame.content, &f.laid, &mut wants);
            for (key, want) in wants {
                seen.insert(key);
                let Some(w) = want else { continue };
                let prev = st.reveals.insert(key, (w.turn, w.max));
                let cur = st.scrolls.get(&key).copied().unwrap_or(0.0);
                let next = if w.follow_end {
                    if prev.is_some_and(|(_, max)| cur + 1.0 < max) {
                        cur.min(w.max)
                    } else {
                        w.max
                    }
                } else {
                    if prev.is_some_and(|(turn, _)| turn == w.turn) {
                        continue;
                    }
                    w.scroll_from(cur)
                };
                if (next - cur).abs() > 0.1 {
                    self.scroll(st, i, key, next, !w.instant && !w.follow_end);
                }
            }
        }
        st.scrolls.retain(|k, _| seen.contains(k));
        st.reveals.retain(|k, _| seen.contains(k));
    }

    fn scroll(&self, st: &mut WinState<A>, frame: usize, key: Key, to: f32, glide: bool) {
        if st.hovered_target.is_some_and(|tr| tr.frame_id == st.frames[frame].id) {
            self.cancel_tip(st);
            st.hovered_target = None;
        }
        if st.hovered_target.is_none() && let Some(ho) = &mut st.hover_overlay {
            ho.hide(self.ui.compositor(), true);
        }
        let from = st.scrolls.insert(key, to).unwrap_or(0.0);
        let f = &mut st.frames[frame];
        if glide && st.visible && !self.ui.is_reduced_motion() {
            // Chỗ cách đích quá một khung nhìn không được vẽ, nên nhảy tới gần rồi mới trượt đoạn cuối.
            if let Some(h) = f.view.view_height(key) {
                f.view.set_scroll(key, from.clamp(to - h, to + h));
            }
            f.view.glide_scroll(self.ui.compositor(), key, to);
        } else {
            f.view.set_scroll(key, to);
        }
        f.hit = hit::build_with_root(f.id, &f.frame.content, &f.laid, (f.frame.rect.x, f.frame.rect.y), &st.scrolls);
        let ui = &self.ui;
        if f.view.scrolled(ui.compositor(), ui.painter(), ui.ink(), &f.frame.content, &f.laid, &st.scrolls) == Ok(true) {
            ui.schedule_trim();
        }
        // Bảng chọn chữ của bộ gõ và chỗ bấm chuột đi theo ô.
        if let Some(inp) = st.input_state.as_mut().filter(|i| i.frame_id == f.id)
            && let Some(t) = f.hit.targets.iter().find(|t| t.is_input && t.input_layer_key == inp.layer_key)
        {
            inp.rect = t.rect;
            self.update_ime_position(st);
        }
    }

    /// Đặt ảnh cửa sổ vào đúng chỗ theo khung hiện tại.
    fn sync_thumbs(&self, st: &mut WinState<A>) {
        let now = Instant::now();
        st.thumbs.soft = std::mem::take(&mut st.thumbs_wait);
        let mut slots = vec![];
        // Windows draws them over everything, so they cannot slide along with a page.
        let shown = st.visible && !st.pages.as_ref().is_some_and(paging::Pages::busy);
        for f in st.frames.iter().filter(|_| shown) {
            let at = (f.frame.rect.x, f.frame.rect.y);
            let found = thumbs::slots(&f.frame.content, &f.laid, at, &st.scrolls, &f.frame.fill);
            if !found.is_empty() && f.is_travelling(now) {
                st.thumbs_wait = true;
            } else {
                slots.extend(found);
            }
        }
        if slots.is_empty() && st.thumbs.is_empty() && !st.thumbs_wait {
            return;
        }
        let client = (st.hwnd_rect.left, st.hwnd_rect.top);
        let still = self.ui.is_reduced_motion();
        if st.thumbs.sync(self.hwnd, &slots, st.origin, client, st.scale, still) || st.thumbs_wait {
            // SAFETY: Hẹn giờ trên cửa sổ của mình, tắt khi độ mờ đã tới nơi.
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_THUMBS, thumbs::FADE_STEP_MS, None);
            }
        }
        for s in &slots {
            for f in &st.frames {
                f.view.set_layer_hidden(Key::no_shot(s.window), st.thumbs.shows(s.window));
            }
        }
    }

    fn expand_hwnd_to_include(&self, st: &mut WinState<A>, logical: RectF) {
        if self.framed {
            return;
        }
        let req = self.logical_to_screen_rect(st.origin, st.scale, logical);
        let cur = st.area;
        let need_expand = req.left < cur.left
            || req.top < cur.top
            || req.right > cur.right
            || req.bottom > cur.bottom;
        if !need_expand {
            return;
        }
        let expanded = if cur.right - cur.left <= 1 && cur.bottom - cur.top <= 1 {
            req
        } else {
            RECT {
                left: cur.left.min(req.left),
                top: cur.top.min(req.top),
                right: cur.right.max(req.right),
                bottom: cur.bottom.max(req.bottom),
            }
        };
        self.apply_area(st, expanded);
    }

    fn sync_hwnd_bounds(&self, st: &mut WinState<A>, allow_shrink: bool) {
        if st.pages.as_ref().is_some_and(paging::Pages::busy) { return; }
        // Keep the room taken when the drag began: moving the window on every step would flicker.
        let allow_shrink = allow_shrink && st.resizing.is_none();
        if self.resizable && st.visible {
            // Its size is the user's or the window manager's. Putting it back would fight them on every redraw.
            return self.sync_region(st);
        }
        let mut union: Option<RectF> = None;
        for f in &st.frames {
            let r = if let Some(h) = f.held {
                lifted_rect(h)
            } else if allow_shrink {
                f.settled_padded_rect()
            } else {
                f.padded_rect()
            };
            union = Some(union.map_or(r, |u| rect_union(u, r)));
        }
        for ef in &st.exiting_frames {
            let r = ef.padded_rect();
            union = Some(union.map_or(r, |u| rect_union(u, r)));
        }
        if let Some(tip) = st.tip_overlay.as_ref().filter(|_| !self.framed) {
            let tr = tip.padded_rect();
            union = Some(union.map_or(tr, |u| rect_union(u, tr)));
        }

        let target = match union {
            Some(u) => self.logical_to_screen_rect(st.origin, st.scale, u),
            None => RECT {
                left: st.origin.0,
                top: st.origin.1,
                right: st.origin.0 + 1,
                bottom: st.origin.1 + 1,
            },
        };

        let next = if allow_shrink && st.ghost.is_none() {
            target
        } else {
            RECT {
                left: st.area.left.min(target.left),
                top: st.area.top.min(target.top),
                right: st.area.right.max(target.right),
                bottom: st.area.bottom.max(target.bottom),
            }
        };

        if next != st.area {
            self.apply_area(st, next);
        }
        self.sync_region(st);
    }

    fn logical_to_screen_rect(&self, origin: (i32, i32), scale: f32, r: RectF) -> RECT {
        let x0 = origin.0 + (r.x * scale).floor() as i32;
        let y0 = origin.1 + (r.y * scale).floor() as i32;
        let x1 = origin.0 + ((r.x + r.w) * scale).ceil() as i32;
        let y1 = origin.1 + ((r.y + r.h) * scale).ceil() as i32;
        RECT {
            left: x0,
            top: y0,
            right: x1.max(x0 + 1),
            bottom: y1.max(y0 + 1),
        }
    }

    /// Ghim góc khi đang hiện, vì Windows dời cửa sổ và hình bên trong ở hai lúc khác nhau.
    /// Lớp phủ thu gọn chỉ phải dời góc nếu nội dung nở ra ngoài mép trái hoặc trên.
    fn apply_area(&self, st: &mut WinState<A>, area: RECT) {
        #[cfg(feature = "measure")]
        let _span = crate::measure::span("region");
        st.area = area;
        let (left, top) = if self.desktop {
            // A widget rises and leans past its corner, over its own shadow.
            (area.left, area.top)
        } else if !st.compact {
            st.origin
        } else if st.drag_room > 0.0 {
            let room = (st.drag_room * st.scale).round() as i32;
            let top = if st.visible { area.top.min(st.hwnd_rect.top) } else { area.top - room };
            (st.origin.0, top.max(st.origin.1))
        } else if st.visible {
            (area.left.min(st.hwnd_rect.left), area.top.min(st.hwnd_rect.top))
        } else {
            (area.left, area.top)
        };
        let rect = RECT { left, top, right: area.right.max(left + 1), bottom: area.bottom.max(top + 1) };
        if rect != st.hwnd_rect {
            st.hwnd_rect = rect;
            let (w, h) = (rect.right - left, rect.bottom - top);
            let _ = self.host_root.SetSize(Vector2 { x: w as f32, y: h as f32 });
            let _ = self.host_root.SetOffset(Vector3 {
                x: (st.origin.0 - left) as f32,
                y: (st.origin.1 - top) as f32,
                z: 0.0,
            });
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            // SAFETY: Đổi vị trí/cỡ cửa sổ thuộc tiến trình hiện tại mà không cướp tiêu điểm.
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, left, top, w, h, flags);
                if let Some(art) = self.widget_art { let _ = SetWindowPos(art, None, left, top, w, h, flags); }
            }
        }
        if !st.thumbs.is_empty() {
            self.sync_thumbs(st);
        }
    }

    fn cleanup_expired(&self, st: &mut WinState<A>) -> bool {
        let now = Instant::now();
        let mut discarded = false;

        for f in &mut st.frames {
            discarded |= f.cleanup(self.ui.painter(), now);
        }

        let mut keep = Vec::new();
        for ef in st.exiting_frames.drain(..) {
            if ef.exiting_until.is_none_or(|t| now >= t) {
                ef.close(&self.host_root);
                discarded = true;
            } else {
                keep.push(ef);
            }
        }
        st.exiting_frames = keep;

        if discarded {
            self.ui.schedule_trim();
        }
        discarded
    }

    fn arm_settle_timer(&self, st: &WinState<A>, now: Instant) {
        let mut earliest: Option<Instant> = None;
        for f in &st.frames {
            if let Some(d) = f.next_deadline(now) {
                earliest = Some(earliest.map_or(d, |b| b.min(d)));
            }
        }
        for ef in &st.exiting_frames {
            if let Some(d) = ef.exiting_until
                && d > now
            {
                earliest = Some(earliest.map_or(d, |b| b.min(d)));
            }
        }
        // A long travel outlasts the settle time of its spring. Look again soon, or the window keeps the old size
        // and swallows the mouse there.
        if earliest.is_none() && !st.frames.iter().all(|f| f.is_settled(now)) {
            earliest = Some(now + Duration::from_millis(50));
        }
        if let Some(due) = earliest {
            let ms = due
                .saturating_duration_since(now)
                .as_millis()
                .clamp(20, 2000) as u32;
            // SAFETY: Hẹn một lần để dọn mặt vẽ mờ và thu cửa sổ ngay khi lò xo đứng yên.
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_SETTLE, ms, None);
            }
        } else {
            // SAFETY: Không còn deadline -> tắt timer settle để CPU rảnh bằng 0.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SETTLE);
            }
        }
    }

    /// Mép phải và mép dưới của chỗ vẽ được, tính từ gốc toạ độ.
    fn room(&self, st: &WinState<A>) -> (f32, f32) {
        // Cửa sổ thường cắt mọi thứ ở mép của nó.
        if let (true, Some(f)) = (self.framed, st.frames.first()) {
            return (f.frame.rect.w, f.frame.rect.h);
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` có kích thước đúng và là vùng ghi hợp lệ.
        let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool();
        if !ok {
            return (f32::INFINITY, f32::INFINITY);
        }
        let logical = |px: i32| px as f32 / st.scale;
        (logical(info.rcMonitor.right - st.origin.0), logical(info.rcMonitor.bottom - st.origin.1))
    }

    fn client_to_logical(&self, st: &WinState<A>, cx: i32, cy: i32) -> (f32, f32) {
        let px = cx + (st.hwnd_rect.left - st.origin.0);
        let py = cy + (st.hwnd_rect.top - st.origin.1);
        let (x, y) = (px as f32 / st.scale, py as f32 / st.scale);
        if self.desktop && let Some(card) = tilt::Card::current(st, Instant::now()) {
            return card.local(px as f32, py as f32, st.scale);
        }
        (x, st.desktop.as_ref().map_or(y, |d| d.edge_y(st, x, y)))
    }

    /// Có khung nào ở toạ độ màn hình này không, không kể bóng đổ.
    fn covers(&self, at: LPARAM) -> bool {
        let (x, y) = ((at.0 & 0xffff) as i16 as i32, ((at.0 >> 16) & 0xffff) as i16 as i32);
        self.state.try_borrow().is_ok_and(|st| {
            let logical = |v: i32, o: i32| (v - o) as f32 / st.scale;
            st.visible && self.find_frame_at(&st, logical(x, st.origin.0), logical(y, st.origin.1)).is_some()
        })
    }

    fn find_frame_at<'a>(&self, st: &'a WinState<A>, lx: f32, ly: f32) -> Option<&'a FrameVisual<A>> {
        // Vùng bóng đổ nằm ngoài `frame.rect`, nên chỉ tính điểm bên trong `frame.rect`.
        st.frames
            .iter()
            .rev()
            .find(|f| hit::rect_contains(f.frame.rect, lx, ly))
    }

    fn find_target_at<'a>(
        &self,
        st: &'a WinState<A>,
        lx: f32,
        ly: f32,
    ) -> Option<(Key, &'a hit::Target<A>)> {
        // Trong lúc mờ chéo, `fading_views` không nằm trong `hit`, nên bấm chỉ tính cho nội dung mới.
        for f in st.frames.iter().rev() {
            if !hit::rect_contains(f.frame.rect, lx, ly) {
                continue;
            }
            if let Some(t) = hit::at(&f.hit, lx, ly) {
                return Some((f.id, t));
            }
            return None;
        }
        None
    }

    fn hover_lyric(&self, st: &WinState<A>, target: Option<TargetRef>, on: bool) {
        if let Some(tr) = target
            && let Some(key) = self.get_target(st, tr).and_then(|t| t.key)
            && let Some(f) = st.frames.iter().find(|f| f.id == tr.frame_id)
        {
            f.view.hover_lyric(self.ui.compositor(), key, on);
        }
    }

    fn get_target<'a>(&self, st: &'a WinState<A>, tr: TargetRef) -> Option<&'a hit::Target<A>> {
        st.frames
            .iter()
            .find(|f| f.id == tr.frame_id)
            .and_then(|f| f.hit.targets.get(tr.target_id))
    }

    fn select_button(&self, st: &mut WinState<A>, step: i32) -> bool {
        let buttons: Vec<_> = st.frames.iter().flat_map(|f| {
            f.hit.targets.iter().map(move |t| (f.id, t))
        }).filter_map(|(frame_id, t)| {
            let action = t.gesture(Gesture::Click)?;
            st.button_filter?(action).then_some((frame_id, t, action))
        }).collect();
        if buttons.is_empty() {
            st.kbd_focus = None;
            st.selected_button = None;
            if let Some(ring) = &st.focus_ring { ring.hide(); }
            return false;
        }
        let index = buttons.iter().position(|(_, _, a)| Some(*a) == st.selected_button.as_ref())
            .map_or(0, |i| (i as i32 + step).rem_euclid(buttons.len() as i32) as usize);
        let (frame_id, t, action) = buttons[index];
        st.selected_button = Some(action.clone());
        st.kbd_focus = Some(TargetRef { frame_id, target_id: t.id });
        if let Some(ring) = &st.focus_ring {
            let _ = ring.brush.SetColor(to_ui_color(self.ui.ink_color().alpha(210. / 255.)));
            ring.show(t.rect, t.radius, st.scale);
        }
        true
    }

    fn autofocus_input(&self, st: &mut WinState<A>) {
        if st.input_state.is_some() {
            return;
        }
        for f in &st.frames {
            for t in &f.hit.targets {
                if t.is_input {
                    let tr = TargetRef {
                        frame_id: f.id,
                        target_id: t.id,
                    };
                    self.activate_input_target(st, tr, None);
                    return;
                }
            }
        }
    }

    fn sync_input_after_frames(&self, st: &mut WinState<A>) {
        let Some(cur) = st.input_state.clone() else {
            return;
        };
        // Tìm lại ô gõ tương ứng (theo key hoặc cùng frame) để giữ nguyên chữ đang gõ.
        let found = st
            .frames
            .iter()
            .find(|f| f.id == cur.frame_id)
            .and_then(|f| {
                f.hit
                    .targets
                    .iter()
                    .find(|t| t.is_input && t.input_layer_key == cur.layer_key)
                    .map(|t| (f.id, t.clone()))
            });
        if let Some((fid, t)) = found {
            if let Some(inp) = st.input_state.as_mut() {
                inp.frame_id = fid;
                inp.target_id = t.id;
                inp.rect = t.rect;
                inp.pad = t.input_pad;
                if let Some(h) = t.input_hint {
                    inp.hint = h;
                }
                if let Some(style) = t.input_style {
                    inp.style = style;
                }
                inp.secret = t.input_secret;
                if let Some(live) = &t.input_live {
                    inp.give(&live.value, live.turn);
                }
            }
            // Nội dung khung có thể vừa được dựng lại, khi đó lớp gốc của ô gõ lại hiện ra.
            if let Some(lk) = t.input_layer_key
                && let Some(f) = st.frames.iter().find(|f| f.id == fid)
            {
                f.view.set_layer_hidden(lk, true);
            }
            self.redraw_input_overlay(st);
            if let Some(io) = &st.input_overlay {
                io.raise();
            }
        } else {
            // Khung đang đóng hoặc đang mờ đi thì hiện lại lớp gốc, để chữ mờ theo chứ không biến mất trước.
            if let Some(lk) = cur.layer_key {
                for f in st.frames.iter().chain(&st.exiting_frames).filter(|f| f.id == cur.frame_id) {
                    f.view.set_layer_hidden(lk, false);
                    f.fading_views.iter().for_each(|v| v.set.set_layer_hidden(lk, false));
                }
            }
            st.input_state = None;
            if let Some(io) = st.input_overlay.take() {
                io.close();
                self.ui.schedule_trim();
            }
        }
    }

    fn activate_input_target(&self, st: &mut WinState<A>, tr: TargetRef, click_x: Option<f32>) {
        let Some(t) = self.get_target(st, tr).cloned() else {
            return;
        };
        if !t.is_input {
            return;
        }
        let style = t.input_style.unwrap_or_else(|| TextStyle::new(14.0, 500));
        let hint = t.input_hint.unwrap_or_default();
        let inner_w = (t.rect.w - t.input_pad[0] - t.input_pad[2]).max(1.0);

        let same = st
            .input_state
            .as_ref()
            .is_some_and(|s| s.frame_id == tr.frame_id && s.target_id == tr.target_id);
        if !same {
            let text = t.input_live.as_ref().map(|l| l.value.clone()).unwrap_or_default();
            // Hiện lại lớp gốc của ô gõ cũ (nếu có).
            if let Some(old) = st.input_state.take()
                && let Some(lk) = old.layer_key
                && let Some(f) = st.frames.iter().find(|f| f.id == old.frame_id)
            {
                f.view.set_layer_hidden(lk, false);
            }
            st.input_state = Some(InputFieldState {
                frame_id: tr.frame_id,
                target_id: tr.target_id,
                layer_key: t.input_layer_key,
                rect: t.rect,
                pad: t.input_pad,
                hint,
                secret: t.input_secret,
                style,
                caret: text.chars().count(),
                scroll_x: 0.0,
                told: text.clone(),
                turn: t.input_live.as_ref().map_or(0, |l| l.turn),
                text,
                anchor: None,
                comp: String::new(),
                high_surrogate: None,
                skip_char: None,
            });
        }
        if let Some(inp) = st.input_state.as_mut() {
            if let Some(cx) = click_x {
                let rel_x = (cx - inp.rect.x - inp.pad[0]).max(0.0) + inp.scroll_x;
                let masked;
                let text = if inp.secret {
                    masked = "•".repeat(inp.text.chars().count());
                    &masked
                } else {
                    &inp.text
                };
                inp.caret = crate::text::char_index_at_x(text, inp.style, inp.layout_width(inner_w), rel_x);
                inp.anchor = None;
            }
            // Ô mật khẩu thì tắt bộ gõ của Windows, để mật khẩu không tự thành chữ có dấu.
            // SAFETY: Gỡ hoặc trả lại ngữ cảnh bộ gõ mặc định cho cửa sổ của chính luồng này.
            unsafe {
                let flags = if inp.secret { 0 } else { IACE_DEFAULT };
                let _ = ImmAssociateContextEx(self.hwnd, HIMC::default(), flags);
            }
            if let Some(lk) = inp.layer_key
                && let Some(f) = st.frames.iter().find(|f| f.id == inp.frame_id)
            {
                f.view.set_layer_hidden(lk, true);
            }
        }
        st.kbd_focus = Some(tr);
        self.redraw_input_overlay(st);
        self.update_ime_position(st);
    }

    fn redraw_input_overlay(&self, st: &mut WinState<A>) {
        let found = st.input_state.clone().and_then(|inp| {
            let f = st.frames.iter().find(|f| f.id == inp.frame_id)?;
            let (parent, r) = inp.layer_key.and_then(|k| f.view.place_of(k)).unwrap_or_else(|| {
                let at = f.frame.rect;
                (f.view.root.clone(), RectF { x: inp.rect.x - at.x, y: inp.rect.y - at.y, ..inp.rect })
            });
            let color = f.hit.targets.get(inp.target_id).filter(|t| t.is_input)
                .and_then(|t| t.input_color);
            Some((inp, parent, r, color))
        });
        let Some((inp, parent, r, color)) = found else {
            if let Some(io) = st.input_overlay.take() {
                io.close();
                self.ui.schedule_trim();
            }
            return;
        };
        let scale = st.scale;
        let ir = RectF {
            x: inp.pad[0],
            y: inp.pad[1],
            w: (r.w - inp.pad[0] - inp.pad[2]).max(1.0),
            h: (r.h - inp.pad[1] - inp.pad[3]).max(1.0),
        };
        let ink = color.unwrap_or_else(|| self.ui.ink_color());
        let hint_ink = ink.alpha(if color == Some(WHITE) { 0.88 } else { 0.55 });
        let (disp, comp_start, comp_end) = inp.display_text();
        let single_line = inp.style.lines == 1;
        let layout_w = inp.layout_width(ir.w);
        let (caret_px, caret_y) = crate::text::caret_xy(&disp, inp.style, layout_w, comp_end);
        let scroll_x = if single_line {
            let width = crate::text::measure(&disp, inp.style, layout_w).map_or(0.0, |v| v.0);
            let visible = (ir.w - INPUT_CARET_WIDTH).max(0.0);
            let max_scroll = (width.max(caret_px) - visible).max(0.0);
            inp.scroll_x.max(caret_px - visible).min(caret_px).clamp(0.0, max_scroll)
        } else {
            0.0
        };
        if let Some(state) = st.input_state.as_mut() {
            state.scroll_x = scroll_x;
        }
        let text_rect = RectF { x: ir.x - scroll_x, w: layout_w, ..ir };
        let offset = if single_line {
            0.0
        } else {
            let height = crate::text::measure(&disp, inp.style, ir.w).map_or(0.0, |v| v.1);
            caret_y - (height - inp.style.size * inp.style.line).max(0.0) * 0.5
        };
        let comp_x0 = crate::text::caret_x(&disp, inp.style, layout_w, comp_start);
        // Đoạn bôi đen, mỗi dòng một dải `(trái, phải, y)`.
        let marked: Vec<(f32, f32, f32)> = inp.selected().filter(|_| inp.comp.is_empty()).map_or(vec![], |(from, to)| {
            let at = |i| crate::text::caret_xy(&disp, inp.style, layout_w, i);
            let ((x0, y0), (x1, y1)) = (at(from), at(to));
            let step = inp.style.size * inp.style.line;
            let rows = ((y1 - y0) / step).round().max(0.0) as usize;
            let left = |i| if i == 0 { x0 } else { 0.0 };
            (0..=rows).map(|i| (left(i), if i == rows { x1 } else { ir.w }, y0 + i as f32 * step)).collect()
        });

        let draw = |rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget| {
            if single_line {
                let clip = D2D_RECT_F { left: ir.x, top: ir.y, right: ir.x + ir.w, bottom: ir.y + ir.h };
                // SAFETY: Clip all input drawing to the field and pop before ending the draw.
                unsafe { rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
            }
            if disp.is_empty() {
                draw_text_in(
                    rt,
                    &inp.hint,
                    inp.style,
                    ir,
                    Align::Start,
                    Align::Center,
                    hint_ink,
                );
            } else {
                if let Some(b) = solid_brush(rt, ink.alpha(0.26)) {
                    let line_h = inp.style.size * inp.style.line;
                    let top = |y: f32| ir.y + (ir.h - line_h) * 0.5 + if single_line { 0.0 } else { offset - caret_y + y };
                    for (x0, x1, y) in &marked {
                        let (left, right) = (text_rect.x + x0, (text_rect.x + x1).min(ir.x + ir.w));
                        // SAFETY: Tô nền đoạn bôi đen trong phiên vẽ Direct2D hợp lệ.
                        unsafe { rt.FillRectangle(&D2D_RECT_F { left, top: top(*y), right, bottom: top(*y) + line_h }, &b) };
                    }
                }
                draw_text_in(rt, &disp, inp.style, text_rect, Align::Start, Align::Center, ink);
                if comp_end > comp_start
                    && let Some(b) = solid_brush(rt, ink.alpha(0.75))
                {
                    let line_h = inp.style.size * inp.style.line;
                    let uy = ir.y + (ir.h + line_h) * 0.5 - 1.0;
                    // SAFETY: Gạch chân chuỗi đang tổ hợp IME tiếng Việt.
                    unsafe {
                        rt.FillRectangle(
                            &D2D_RECT_F {
                                left: text_rect.x + comp_x0,
                                top: uy,
                                right: text_rect.x + caret_px.max(comp_x0 + 2.0),
                                bottom: uy + 1.0,
                            },
                            &b,
                        );
                    }
                }
            }
            // Con trỏ tĩnh sắc nét (không dùng timer nhấp nháy để CPU lúc rảnh bằng 0).
            if let Some(cb) = solid_brush(rt, ink) {
                let line_h = (inp.style.size * inp.style.line).min(ir.h);
                let cy = ir.y + (ir.h - line_h) * 0.5 + offset;
                let cx = (text_rect.x + caret_px).min(ir.x + (ir.w - INPUT_CARET_WIDTH).max(0.0));
                // SAFETY: Vẽ vạch con trỏ trong phiên vẽ Direct2D hợp lệ.
                unsafe {
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: cx,
                            top: cy,
                            right: cx + INPUT_CARET_WIDTH,
                            bottom: cy + line_h,
                        },
                        &cb,
                    );
                }
            }
            if single_line {
                // SAFETY: This draw pushed one clip above.
                unsafe { rt.PopAxisAlignedClip() };
            }
        };

        let want_w = (r.w * scale).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
        let want_h = (r.h * scale).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
        let ox = (r.x * scale).round() - LAYER_PAD_PX as f32;
        let oy = (r.y * scale).round() - LAYER_PAD_PX as f32;

        if let Some(io) = st.input_overlay.as_mut()
            && io.phys_w == want_w
            && io.phys_h == want_h
            && io.parent == parent
        {
            let _ = self
                .ui
                .painter()
                .repaint_surface(&io.surface, LAYER_PAD_PX, scale, &draw);
            let _ = io.visual.SetOffset(Vector3 { x: ox, y: oy, z: 0.0 });
            return;
        }

        if let Ok((surface, pw, ph)) =
            self.ui
                .painter()
                .paint_surface(r.w, r.h, LAYER_PAD_PX, scale, &draw)
        {
            let comp = self.ui.compositor();
            if let (Ok(brush), Ok(visual)) = (
                comp.CreateSurfaceBrushWithSurface(&surface),
                comp.CreateSpriteVisual(),
            ) {
                let _ = brush.SetStretch(CompositionStretch::None);
                let _ = visual.SetSize(Vector2 {
                    x: pw as f32,
                    y: ph as f32,
                });
                let _ = visual.SetOffset(Vector3 { x: ox, y: oy, z: 0.0 });
                let _ = visual.SetBrush(&brush);
                if let Ok(kids) = parent.Children() {
                    let _ = kids.InsertAtTop(&visual);
                }
                if let Some(old) = st.input_overlay.replace(InputOverlay {
                    parent,
                    visual,
                    surface,
                    brush,
                    phys_w: pw,
                    phys_h: ph,
                }) {
                    old.close();
                    self.ui.schedule_trim();
                }
            }
        }
    }

    /// Chữ trong ô vừa đổi: vẽ lại, và báo ra ngoài nếu ô muốn biết từng thay đổi.
    fn edited(&self, st: &mut WinState<A>) -> Option<Input<A>> {
        // Bộ gõ sửa một chữ bằng cả tràng phím: xoá mấy lần rồi gõ lại. Vẽ và tìm theo từng phím thì kết quả nháy
        // liên tục, nên còn phím đang chờ thì để hẹn giờ làm một lần khi hết tràng.
        // SAFETY: Chỉ đọc hàng đợi và đặt hẹn giờ cho cửa sổ của luồng này.
        unsafe {
            if (GetQueueStatus(QS_KEY) >> 16) & QS_KEY.0 != 0 {
                SetTimer(Some(self.hwnd), TIMER_TYPED, 10, None);
                return None;
            }
        }
        self.tell(st)
    }

    /// Vẽ lại ô gõ và báo chữ mới, nếu có.
    fn tell(&self, st: &mut WinState<A>) -> Option<Input<A>> {
        self.redraw_input_overlay(st);
        self.update_ime_position(st);
        let live = self.live(st)?;
        let inp = st.input_state.as_mut()?;
        let value = inp.value();
        if inp.told == value {
            return None;
        }
        inp.told.clone_from(&value);
        Some(Input::Do((live.typed)(value)))
    }

    /// Cách báo của ô đang gõ, nếu ô đó báo từng thay đổi.
    fn live(&self, st: &WinState<A>) -> Option<Live<A>> {
        let inp = st.input_state.as_ref()?;
        self.get_target(st, TargetRef { frame_id: inp.frame_id, target_id: inp.target_id })?.input_live.clone()
    }

    fn update_ime_position(&self, st: &WinState<A>) {
        let Some(inp) = &st.input_state else {
            return;
        };
        let (disp, _, comp_end) = inp.display_text();
        let inner_w = (inp.rect.w - inp.pad[0] - inp.pad[2]).max(1.0);
        let caret_x = crate::text::caret_x(&disp, inp.style, inp.layout_width(inner_w), comp_end);
        let cx_dip = inp.rect.x + inp.pad[0] + caret_x - inp.scroll_x;
        let cy_dip = inp.rect.y + inp.rect.h;
        let client_x = (cx_dip * st.scale).round() as i32 + (st.origin.0 - st.hwnd_rect.left);
        let client_y = (cy_dip * st.scale).round() as i32 + (st.origin.1 - st.hwnd_rect.top);

        // SAFETY: Đặt vị trí cửa sổ ứng viên IME theo con trỏ ô gõ; luôn giải phóng HIMC ngay sau đó.
        unsafe {
            let himc = ImmGetContext(self.hwnd);
            if !himc.is_invalid() {
                let cf = COMPOSITIONFORM {
                    dwStyle: CFS_POINT,
                    ptCurrentPos: POINT {
                        x: client_x,
                        y: client_y,
                    },
                    rcArea: RECT::default(),
                };
                let _ = ImmSetCompositionWindow(himc, &cf);
                let _ = ImmReleaseContext(self.hwnd, himc);
            }
        }
    }

    fn read_ime_string(himc: windows::Win32::UI::Input::Ime::HIMC, kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING) -> Option<String> {
        // SAFETY: Hỏi độ dài byte rồi đọc đúng số byte đó từ IME context đang mở.
        unsafe {
            let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
            if bytes <= 0 {
                return None;
            }
            let len = (bytes as usize) / 2;
            let mut buf = vec![0u16; len];
            let got = ImmGetCompositionStringW(
                himc,
                kind,
                Some(buf.as_mut_ptr() as *mut c_void),
                bytes as u32,
            );
            if got <= 0 {
                return None;
            }
            buf.truncate((got as usize) / 2);
            Some(String::from_utf16_lossy(&buf))
        }
    }

    fn show_tip(&self, st: &mut WinState<A>, label: &str, anchor: RectF) {
        if let Some(old) = st.tip_overlay.take() {
            old.close(&self.host_root);
        }
        let (w, h) = self.room(st);
        let bounds = RectF { x: 0., y: 0., w, h };
        if let Ok(tip) = TipOverlay::show(&self.ui, &self.host_root, label, anchor, st.scale, bounds, st.bar_edge) {
            let padded = tip.padded_rect();
            st.tip_overlay = Some(tip);
            self.expand_hwnd_to_include(st, padded);
            self.sync_region(st);
        }
    }

    fn cancel_tip(&self, st: &mut WinState<A>) {
        st.tip_pending = None;
        // SAFETY: Hủy hẹn tooltip của cửa sổ hiện tại.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_TIP);
        }
        if let Some(tip) = st.tip_overlay.take() {
            tip.close(&self.host_root);
            self.sync_region(st);
            self.ui.schedule_trim();
        }
    }

    fn cancel_hold_timer(&self) {
        // SAFETY: Huỷ hẹn giữ — nhả sớm, rê quá ngưỡng, mất bắt chuột hoặc lăn chuột.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HOLD);
        }
    }

    fn release_active_press(&self, st: &mut WinState<A>) {
        self.cancel_hold_timer();
        self.stop_sort_scroll(st);
        if let Some(p) = st.active_press.take() {
            if let Some(ho) = &mut st.hover_overlay { ho.press(1.0); }
            let reduced = self.ui.is_reduced_motion();
            if p.press_scale < 0.999
                && let Some(f) = st.frames.iter_mut().find(|f| f.id == p.target.frame_id)
            {
                if let Some(lk) = p.layer_key
                    && f.view.has_layer(lk)
                {
                    f.view.set_press(self.ui.compositor(), lk, 1.0, reduced);
                } else if p.frame_press {
                    f.set_frame_press(self.ui.compositor(), 1.0, reduced);
                }
            }
        }
        if let Some(g) = st.ghost.take() {
            g.close(&self.host_root);
            self.sync_region(st);
            self.ui.schedule_trim();
        }
    }

    fn handle_mouse_move(&self, cx: i32, cy: i32) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut st = self.state.borrow_mut();

        if !st.tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: Đăng ký nhận `WM_MOUSELEAVE` cho `self.hwnd`.
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            st.tracking_mouse = true;
        }

        let (lx, ly) = self.client_to_logical(&st, cx, cy);
        st.pointer = (lx, ly);
        self.tilt_to(&mut st, Some((lx, ly)));
        if let Some(drag) = st.resizing {
            let (w, h) = drag.size(st.pointer);
            out.extend(st.resize.as_ref().map(|c| Input::Do((c.sized)(w.round() as u16, h.round() as u16, false))));
            return out;
        }
        let scale = st.scale;
        let reduced = self.ui.is_reduced_motion();

        if let Some(ap) = st.active_press.as_mut()
            && ap.hold.is_some()
            && !ap.hold_fired
            && (lx - ap.hold_at.0).hypot(ly - ap.hold_at.1) >= CARRY_THRESHOLD_PX
        {
            ap.hold = None;
            self.cancel_hold_timer();
        }

        if st.grip_drag.is_some() {
            self.drag_scroll(&mut st, ly);
            return out;
        }

        let lit = self.find_frame_at(&st, lx, ly).and_then(|f| {
            hit::grip_at(&f.hit, &st.scrolls, lx, ly).map(|(key, _)| (f.id, key))
        });
        Self::light_grip(&mut st, lit);

        // 1. Đang kéo thanh trượt (`drag`).
        if let Some(ap) = st.active_press.as_ref()
            && let Some(slot) = ap.drag
        {
            if let Some(t) = self.get_target(&st, ap.target)
                && let Some(drag) = &t.drag
                && drag.slot == slot
            {
                out.push(Input::Do(drag.value(lx - t.rect.x, ly - t.rect.y, t.rect.w, t.rect.h)));
            }
            return out;
        }

        if let Some(events) = self.page_move(&mut st, lx, ly) {
            return events;
        }

        // Đang kéo một món để đổi chỗ trong hàng (`sort`).
        if let Some(out) = self.sort_moved(&mut st, lx, ly) {
            return out;
        }

        // 2. Đang kéo thả (`carry`, ngưỡng 6 px, bóng đi theo chuột hoặc `DoDragDrop` cho file).
        let carry_info = st
            .active_press
            .as_ref()
            .and_then(|ap| ap.carry.map(|c| (ap.target, c)));
        if let Some((tr, (_carry_id, down_pt, target_rect, started))) = carry_info {
            let dist = (lx - down_pt.0).hypot(ly - down_pt.1);
            if !started && dist >= CARRY_THRESHOLD_PX {
                let drag_file = st.frames.iter().find(|f| f.id == tr.frame_id).and_then(|f| {
                    let (node, _, _) = find_node_by_rect(
                        &f.frame.content,
                        &f.laid,
                        target_rect,
                        (f.frame.rect.x, f.frame.rect.y),
                        &st.scrolls,
                    )?;
                    node.drag_file.clone()
                });
                let drag_out = st.active_press.as_mut().and_then(|p| p.drag_out.take());
                if drag_file.is_some() || drag_out.is_some() {
                    self.cancel_tip(&mut st);
                    self.release_active_press(&mut st);
                    drop(st);
                    // SAFETY: Thả bắt chuột trước khi giao vòng lặp kéo cho OLE `DoDragDrop`.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if let Some(action) = drag_out {
                        out.push(Input::Do(action));
                    } else if let Some(paths) = drag_file {
                        self.ui.drag_file_out(&paths.paths(), paths.paths_only, DRAG_OUT_EFFECTS);
                    }
                    return out;
                }
                // Bắt đầu kéo thả thật sự: tạo bóng đi theo chuột.
                if let Some(ap) = st.active_press.as_mut()
                    && let Some(c) = ap.carry.as_mut()
                {
                    c.3 = true;
                }
                self.cancel_tip(&mut st);
                let ghost = st.frames.iter().find(|f| f.id == tr.frame_id).and_then(|f| {
                    let (node, laid, color) = find_node_by_rect(
                        &f.frame.content,
                        &f.laid,
                        target_rect,
                        (f.frame.rect.x, f.frame.rect.y),
                        &st.scrolls,
                    )?;
                    let grab = (down_pt.0 - target_rect.x, down_pt.1 - target_rect.y);
                    GhostOverlay::show(&self.ui, &self.host_root, node, laid, color, grab, (lx, ly), scale)
                        .ok()
                });
                if let Some(g) = ghost {
                    let grect = g.rect_at((lx, ly));
                    st.ghost = Some(g);
                    self.expand_hwnd_to_include(&mut st, grect);
                    self.sync_region(&mut st);
                }
                return out;
            }
            if started {
                if let Some(g) = &st.ghost {
                    g.move_to((lx, ly), scale);
                    let grect = g.rect_at((lx, ly));
                    self.expand_hwnd_to_include(&mut st, grect);
                    self.sync_region(&mut st);
                }
                return out;
            }
        }

        // 3. Rê vào / rời khung (vùng bóng đổ tính là bên ngoài).
        let new_frame = self.find_frame_at(&st, lx, ly).map(|f| f.id);
        if new_frame != st.hovered_frame {
            if let Some(old_fid) = st.hovered_frame
                && let Some(old_f) = st.frames.iter().find(|f| f.id == old_fid)
                && let Some(a) = &old_f.frame.leave
            {
                out.push(Input::Do(a.clone()));
            }
            if let Some(new_fid) = new_frame
                && let Some(new_f) = st.frames.iter().find(|f| f.id == new_fid)
                && let Some(a) = &new_f.frame.enter
            {
                out.push(Input::Do(a.clone()));
            }
            st.hovered_frame = new_frame;
        }

        // 4. Rê nút bên trong khung.
        let hit = self.find_target_at(&st, lx, ly);
        let new_tr = hit.map(|(frame_id, t)| TargetRef { frame_id, target_id: t.id });
        // Only a transition needs owned actions and tooltip text across state updates.
        let entered = hit.filter(|_| new_tr != st.hovered_target).map(|(_, t)| t.clone());

        let following = new_tr.and_then(|tr| {
            let f = st.frames.iter().find(|f| f.id == tr.frame_id)?;
            Some((f.id, f.frame.content.follow?))
        });
        if let Some((old, make)) = st.following
            && following.is_none_or(|(new, _)| new != old)
        {
            out.push(Input::Do(make(None)));
        }
        if let Some((_, make)) = following {
            out.push(Input::Do(make(Some(if st.bar_edge.vertical() { ly } else { lx }))));
        }
        st.following = following;

        if new_tr != st.hovered_target {
            self.hover_lyric(&st, st.hovered_target, false);
            self.hover_lyric(&st, new_tr, true);
            if let Some(old_tr) = st.hovered_target
                && let Some(old_t) = self.get_target(&st, old_tr)
                && let Some(a) = old_t.gesture(Gesture::Leave)
            {
                out.push(Input::Do(a.clone()));
            }
            self.cancel_tip(&mut st);

            if let (Some(tr), Some(t)) = (new_tr, entered) {
                if let Some(a) = t.gesture(Gesture::Enter) {
                    out.push(Input::Do(a.clone()));
                }
                if let Some(hc) = t.hover {
                    let radius = hover_radius(&st, tr.frame_id, &t);
                    if let Some(ho) = self.hover_overlay(&mut st, tr.frame_id) {
                        ho.show(
                            self.ui.compositor(),
                            t.hover_rect(),
                            t.clip,
                            radius,
                            hc,
                            scale,
                            reduced || t.instant_tip,
                            true,
                        );
                    }
                } else if let Some(ho) = &mut st.hover_overlay {
                    ho.hide(self.ui.compositor(), reduced);
                }
                st.cursor = if t.is_input {
                    CursorKind::IBeam
                } else if t.is_clickable() {
                    CursorKind::Hand
                } else {
                    CursorKind::Arrow
                };
                let anchor = t.feedback_rect();
                if t.tip && let Some(label) = t.label {
                    if t.instant_tip {
                        self.show_tip(&mut st, &label, anchor);
                    } else {
                        st.tip_pending = Some(tr);
                        // SAFETY: Hẹn hiện tên nút sau 0,4 giây rê chuột.
                        unsafe {
                            let _ = SetTimer(Some(self.hwnd), TIMER_TIP, TIP_DELAY_MS, None);
                        }
                    }
                }
            } else {
                if let Some(ho) = &mut st.hover_overlay {
                    ho.hide(self.ui.compositor(), reduced);
                }
                st.cursor = CursorKind::Arrow;
            }
            st.hovered_target = new_tr;
        }

        out
    }

    fn handle_mouse_leave(&self) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut st = self.state.borrow_mut();
        st.tracking_mouse = false;
        self.tilt_to(&mut st, None);
        if st.pages.as_ref().is_some_and(paging::Pages::busy) { return out; }
        if st.grip_drag.is_none() { Self::light_grip(&mut st, None); }
        let reduced = self.ui.is_reduced_motion();
        self.cancel_tip(&mut st);
        if let Some(ho) = &mut st.hover_overlay {
            ho.hide(self.ui.compositor(), reduced);
        }
        st.cursor = CursorKind::Arrow;
        if let Some((_, make)) = st.following.take() {
            out.push(Input::Do(make(None)));
        }

        self.hover_lyric(&st, st.hovered_target, false);
        if let Some(old_tr) = st.hovered_target.take()
            && let Some(old_t) = self.get_target(&st, old_tr)
            && let Some(a) = old_t.gesture(Gesture::Leave)
        {
            out.push(Input::Do(a.clone()));
        }
        if let Some(old_fid) = st.hovered_frame.take()
            && let Some(old_f) = st.frames.iter().find(|f| f.id == old_fid)
            && let Some(a) = &old_f.frame.leave
        {
            out.push(Input::Do(a.clone()));
        }
        out
    }

    fn light_grip(st: &mut WinState<A>, next: Option<(Key, Key)>) {
        if st.lit_grip == next { return; }
        for (target, on) in [(st.lit_grip, false), (next, true)] {
            if let Some((fid, key)) = target && let Some(f) = st.frames.iter().find(|f| f.id == fid) {
                f.view.light_grip(key, on);
            }
        }
        st.lit_grip = next;
    }

    fn drag_scroll(&self, st: &mut WinState<A>, y: f32) {
        let Some((frame, key, grab)) = st.grip_drag else { return };
        let Some(i) = st.frames.iter().position(|f| f.id == frame) else { return };
        let Some(t) = st.frames[i].hit.targets.iter().find(|t| t.scroll_key == Some(key)) else { return };
        let travel = t.rect.h - hit::grip_height(t.rect.h, t.scroll_max);
        let to = ((y - t.rect.y - grab) / travel.max(1.)).clamp(0., 1.) * t.scroll_max;
        self.scroll(st, i, key, to, false);
        self.sync_thumbs(st);
    }

    fn handle_lbutton_down(&self, cx: i32, cy: i32) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut need_capture = false;
        let mut need_focus = false;
        {
            let mut st = self.state.borrow_mut();
            self.cancel_tip(&mut st);
            if let Some(fr) = &st.focus_ring {
                fr.hide();
            }

            let (lx, ly) = self.client_to_logical(&st, cx, cy);
            st.pointer = (lx, ly);
            if let Some(drag) = st.resize_at(st.pointer) {
                st.resizing = Some(drag);
                self.expand_hwnd_to_include(&mut st, drag.reach());
                self.sync_region(&mut st);
                drop(st);
                // SAFETY: Capture only the edge drag initiated on this window.
                unsafe { let _ = SetCapture(self.hwnd); }
                return out;
            }
            if let Some(f) = self.find_frame_at(&st, lx, ly)
                && let Some((key, grab)) = hit::grip_at(&f.hit, &st.scrolls, lx, ly)
            {
                let fid = f.id;
                Self::light_grip(&mut st, Some((fid, key)));
                st.grip_drag = Some((fid, key, grab));
                self.drag_scroll(&mut st, ly);
                drop(st);
                // SAFETY: Cửa sổ của luồng giao diện, đã nhả mượn trước khi Windows báo đổi bắt chuột.
                unsafe { let _ = SetCapture(self.hwnd); }
                return out;
            }
            // Vùng bóng đổ quanh thẻ tính là bên ngoài -> mất tiêu điểm / đóng thẻ.
            if self.find_frame_at(&st, lx, ly).is_none() {
                if self.takes_keys.get() {
                    out.push(Input::FocusLost);
                }
                return out;
            }

            let found = self.find_frame_at(&st, lx, ly)
                .and_then(|f| f.press_target(lx, ly, Instant::now()).map(|t| (f.id, t)));
            st.pan = self.find_frame_at(&st, lx, ly)
                .and_then(|f| hit::at_wheel(&f.hit, lx, ly))
                .and_then(|t| paging::Pan::new(t.wheel.as_ref()?, lx, ly));
            if let Some(pages) = &mut st.pages {
                if pages.busy() { return out; }
                if found.as_ref().is_none_or(|(_, t)| !t.is_input && t.drag.is_none() && t.carry.is_none()) {
                    pages.press(lx, ly);
                    if found.is_none() {
                        drop(st);
                        // SAFETY: Bắt chuột cả trên khoảng trống, sau khi nhả mượn trạng thái.
                        unsafe { let _ = SetCapture(self.hwnd); }
                        return out;
                    }
                }
            }
            if let Some(filter) = st.button_filter
                && !found.as_ref().is_some_and(|(_, t)| t.gesture(Gesture::Click).is_some_and(filter))
            {
                out.push(Input::FocusLost);
            }
            let Some((fid, target)) = found else {
                return out;
            };
            let tr = TargetRef {
                frame_id: fid,
                target_id: target.id,
            };

            if target.is_input {
                if st.input_state.is_some() { out.extend(self.tell(&mut st)); }
                self.activate_input_target(&mut st, tr, Some(lx));
                need_focus = self.takes_keys.get();
                if !need_focus {
                    out.push(Input::WantKeys);
                }
            } else {
                // Bấm ra ngoài ô gõ -> rời trạng thái gõ nếu chuỗi rỗng. Ô tìm thì bấm đâu cũng gõ tiếp được.
                if self.live(&st).is_none()
                    && let Some(inp) = st.input_state.as_ref()
                    && inp.text.is_empty()
                    && inp.comp.is_empty()
                    && let Some(old) = st.input_state.take()
                {
                    if let Some(lk) = old.layer_key
                        && let Some(f) = st.frames.iter().find(|f| f.id == old.frame_id)
                    {
                        f.view.set_layer_hidden(lk, false);
                    }
                    if let Some(io) = st.input_overlay.take() {
                        io.close();
                        self.ui.schedule_trim();
                    }
                }

                need_capture = true;

                if st.hovered_target == Some(tr) && let Some(ho) = &mut st.hover_overlay {
                    ho.press(target.press);
                }
                let mut frame_press = false;
                let reduced = self.ui.is_reduced_motion();
                if target.press < 0.999
                    && let Some(f) = st.frames.iter_mut().find(|f| f.id == fid)
                {
                    if let Some(lk) = target.key
                        && f.view.has_layer(lk)
                    {
                        f.view
                            .set_press(self.ui.compositor(), lk, target.press, reduced);
                    } else if target.rect.w >= f.frame.rect.w * 0.8
                        && target.rect.h >= f.frame.rect.h * 0.8
                    {
                        frame_press = true;
                        f.set_frame_press(self.ui.compositor(), target.press, reduced);
                    }
                }

                // Cầm vào nút nào trong món cũng kéo được cả món, trừ nút tự có kiểu kéo riêng.
                let own = target.drag.is_some() || target.carry.is_some();
                let sort = st.frames.iter().find(|f| f.id == fid).filter(|_| !own).and_then(|f| {
                    let movable = |t: &hit::Target<A>| t.sort.as_ref().is_some_and(|s| s.make.is_some());
                    let item = if movable(&target) { &target } else { hit::holding(&f.hit, lx, ly, movable)? };
                    let s = item.sort.as_ref()?;
                    Some(SortPress {
                        id: s.id,
                        group: s.group,
                        make: s.make?,
                        nest: s.nest,
                        away: if s.away > 0.0 { s.away } else { SORT_AWAY },
                        down: (lx, ly),
                        grab: (lx - item.rect.x, ly - item.rect.y),
                        held: vec![],
                        last: None,
                    })
                });

                let drag = target.drag.as_ref().map(|d| d.slot);
                if let Some(drag) = &target.drag {
                    out.push(Input::Do(drag.value(lx - target.rect.x, ly - target.rect.y, target.rect.w, target.rect.h)));
                }

                let hold = target.hold.clone();
                st.active_press = Some(ActivePress {
                    target: tr,
                    layer_key: target.key,
                    down_rect: target.rect,
                    click: target.gesture(Gesture::Click).cloned(),
                    drag_out: target.gesture(Gesture::DragOut).cloned(),
                    hold,
                    hold_at: (lx, ly),
                    hold_fired: false,
                    frame_press,
                    press_scale: target.press,
                    drag,
                    carry: target.carry.map(|cid| (cid, (lx, ly), target.rect, false)),
                    sort,
                });
                if st.active_press.as_ref().is_some_and(|p| p.hold.is_some()) {
                    // SAFETY: Hẹn một lần cho lần nhấn này; huỷ khi nhả sớm hoặc hủy giữ.
                    unsafe {
                        let _ = SetTimer(Some(self.hwnd), TIMER_HOLD, HOLD_DELAY_MS, None);
                    }
                }
            }
        }

        // Gọi SetFocus / SetCapture ngoài `borrow_mut` vì Windows gửi WM_ACTIVATE / WM_CAPTURECHANGED đồng bộ.
        if need_focus {
            // SAFETY: Đặt tiêu điểm bàn phím vào cửa sổ để nhận gõ và IME.
            unsafe {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        if need_capture {
            // SAFETY: Giữ bắt chuột để kéo hoặc thả tay ngoài cửa sổ vẫn nhận đủ sự kiện.
            unsafe {
                let _ = SetCapture(self.hwnd);
            }
        }

        out
    }

    /// Chuột đi trong lúc nhấn một món của hàng. `None` là chưa kéo gì, chuột được xử lý như thường.
    fn sort_moved(&self, st: &mut WinState<A>, lx: f32, ly: f32) -> Option<Vec<Input<A>>> {
        let (scale, reduced) = (st.scale, self.ui.is_reduced_motion());
        let comp = self.ui.compositor();
        let press = st.active_press.as_mut()?;
        let sort = press.sort.as_mut()?;
        let (id, group, make, down, grab) = (sort.id, sort.group, sort.make, sort.down, sort.grab);
        let mut out = vec![];
        if sort.last.is_none() {
            if (lx - down.0).hypot(ly - down.1) < CARRY_THRESHOLD_PX {
                return None;
            }
            if !self.desktop && st.sort_peer.as_ref().is_some_and(|p| p.group == group && p.into_list) {
                // SAFETY: Raise only this overlay during capture, without taking focus from the card.
                unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); }
            }
            sort.last = Some(Sorted::Start);
            out.push(Input::Do(make(id, Sorted::Start)));
            let pressed_rect = press.down_rect;
            let (pressed, layer) = (press.target.frame_id, press.layer_key.filter(|_| press.press_scale < 0.999));
            self.cancel_tip(st);
            if let Some(ho) = &mut st.hover_overlay {
                ho.hide(comp, true);
            }
            st.hovered_target = None;
            st.following = None;
            let mut held = vec![];
            for f in &mut st.frames {
                if let Some(lk) = layer.filter(|lk| f.id == pressed && f.view.has_layer(*lk)) {
                    f.view.set_press(comp, lk, 1.0, reduced);
                }
                if f.frame.content.sort.as_ref().is_some_and(|s| s.id == id && s.group == group) {
                    held.push((f.id, f.frame.rect));
                    f.set_frame_press(comp, LIFT, reduced);
                    if let Ok(kids) = self.host_root.Children() {
                        let _ = kids.Remove(&f.root);
                        let _ = kids.InsertAtTop(&f.root);
                    }
                }
            }
            if held.is_empty() {
                let f = st.frames.iter().find(|f| f.id == pressed)?;
                let (node, laid, color) = find_node_by_rect(
                    &f.frame.content, &f.laid, pressed_rect, (f.frame.rect.x, f.frame.rect.y), &st.scrolls,
                ).filter(|(n, _, _)| n.sort.as_ref().is_some_and(|s| s.id == id && s.group == group))
                    .or_else(|| find_sort(&f.frame.content, &f.laid, id, group, INK))?;
                st.ghost = GhostOverlay::show(&self.ui, &self.host_root, node, laid, color, grab, (lx, ly), scale).ok();
            }
            st.active_press.as_mut()?.sort.as_mut()?.held = held;
        }
        if escape_down() {
            out.extend(self.sort_end(st, Sorted::Cancel));
            return Some(out);
        }

        // Kéo quá chỗ giữ sẵn thì món dừng ở đó, cửa sổ không dời theo. Nới vùng hết chỗ đó ngay lần đầu,
        // vì đổi vùng từng pixel cũng làm khựng.
        let room_top = (st.drag_room > 0.0 && st.compact && st.sort_peer.is_none()).then(|| (st.hwnd_rect.top - st.origin.1) as f32 / scale);
        let keep = |y: f32| room_top.map_or(y, |top| y.max(top - lifted_rect(RectF::default()).y));
        let full = |r: RectF| room_top.map_or(r, |top| RectF { y: top, h: r.y + r.h - top, ..r });
        if let Some(g) = &st.ghost {
            let at = (lx, keep(ly - g.grab_offset.1) + g.grab_offset.1);
            g.move_to(at, scale);
            let r = full(g.rect_at(at));
            self.expand_hwnd_to_include(st, r);
        }
        let held = std::mem::take(&mut st.active_press.as_mut()?.sort.as_mut()?.held);
        for (key, from) in &held {
            let at = RectF { x: from.x + lx - down.0, y: keep(from.y + ly - down.1), ..*from };
            self.expand_hwnd_to_include(st, full(lifted_rect(at)));
            if let Some(f) = st.frames.iter_mut().find(|f| f.id == *key) {
                f.hold_at(at.x, at.y, scale);
            }
        }
        self.sync_region(st);
        let bounded_x = held.is_empty() && group != 0;
        let near = if st.sort_peer.as_ref().is_some_and(|p| p.group == group && !p.into_list) {
            None
        } else { sort_near(st, id, group, lx, ly, bounded_x) };
        let sort = st.active_press.as_mut()?.sort.as_mut()?;
        sort.held = held;
        if let Some(step) = near.filter(|n| sort.last != Some(*n)) {
            sort.last = Some(step);
            out.push(Input::Do(make(id, step)));
        }
        self.sync_sort_scroll(st);
        Some(out)
    }

    fn sort_scroll_step(&self, st: &WinState<A>) -> Option<(usize, Key, f32)> {
        let sp = st.active_press.as_ref()?.sort.as_ref().filter(|s| s.last.is_some())?;
        let (lx, ly) = st.pointer;
        for (fi, f) in st.frames.iter().enumerate() {
            for (ti, t) in f.hit.targets.iter().enumerate() {
                let Some(sk) = t.scroll_key.filter(|_| t.scroll_max > 0.0) else { continue };
                let has_marks = f.hit.targets[ti + 1..]
                    .iter()
                    .take_while(|c| c.depth > t.depth)
                    .any(|c| c.sort.as_ref().is_some_and(|s| s.group == sp.group && !s.source));
                if !has_marks {
                    continue;
                }
                let cur = st.scrolls.get(&sk).copied().unwrap_or(0.0);
                let delta = edge_scroll_delta(t.rect, lx, ly, cur, t.scroll_max);
                if delta != 0.0 {
                    let next = (cur + delta).clamp(0.0, t.scroll_max);
                    if (next - cur).abs() > 0.01 {
                        return Some((fi, sk, next));
                    }
                }
            }
        }
        None
    }

    fn stop_sort_scroll(&self, st: &mut WinState<A>) {
        if st.sort_scroll_timer {
            st.sort_scroll_timer = false;
            // SAFETY: Huỷ đồng hồ tự cuộn khi thôi kéo hoặc rời mép vùng cuộn.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SORT_SCROLL);
            }
        }
    }

    fn sync_sort_scroll(&self, st: &mut WinState<A>) {
        if self.sort_scroll_step(st).is_some() {
            if !st.sort_scroll_timer {
                st.sort_scroll_timer = true;
                // SAFETY: Chỉ bật đồng hồ tự cuộn trong lúc đang kéo sát mép vùng cuộn.
                unsafe {
                    let _ = SetTimer(Some(self.hwnd), TIMER_SORT_SCROLL, SORT_SCROLL_MS, None);
                }
            }
        } else {
            self.stop_sort_scroll(st);
        }
    }

    fn tick_sort_scroll(&self) -> Vec<Input<A>> {
        let mut st = self.state.borrow_mut();
        if st.active_press.as_ref().and_then(|p| p.sort.as_ref()).is_none_or(|s| s.last.is_none()) {
            self.stop_sort_scroll(&mut st);
            return vec![];
        }
        if escape_down() {
            return self.sort_end(&mut st, Sorted::Cancel).into_iter().collect();
        }
        let Some((fi, sk, next)) = self.sort_scroll_step(&st) else {
            self.stop_sort_scroll(&mut st);
            return vec![];
        };
        self.scroll(&mut st, fi, sk, next, false);
        self.sync_thumbs(&mut st);
        let (lx, ly) = st.pointer;
        let (id, group, make, bounded_x) = {
            let sp = st.active_press.as_ref().unwrap().sort.as_ref().unwrap();
            (sp.id, sp.group, sp.make, sp.held.is_empty() && sp.group != 0)
        };
        let near = sort_near(&st, id, group, lx, ly, bounded_x);
        let mut out = vec![];
        if let Some(sp) = st.active_press.as_mut().and_then(|p| p.sort.as_mut())
            && let Some(step) = near.filter(|n| sp.last != Some(*n))
        {
            sp.last = Some(step);
            out.push(Input::Do(make(id, step)));
        }
        self.sync_sort_scroll(&mut st);
        out
    }

    /// Thôi kéo món của hàng, nếu đang kéo: nó trượt về chỗ đang trống chờ nó.
    fn sort_end(&self, st: &mut WinState<A>, how: Sorted) -> Option<Input<A>> {
        self.stop_sort_scroll(st);
        let press = st.active_press.take_if(|p| p.sort.as_ref().is_some_and(|s| s.last.is_some()))?;
        let sort = press.sort?;
        let (comp, reduced, scale) = (self.ui.compositor(), self.ui.is_reduced_motion(), st.scale);
        for (key, _) in &sort.held {
            if let Some(f) = st.frames.iter_mut().find(|f| f.id == *key) {
                f.let_go(comp, scale, reduced);
                f.set_frame_press(comp, 1.0, reduced);
            }
        }
        if let Some(g) = st.ghost.take() {
            g.close(&self.host_root);
            self.sync_region(st);
            self.ui.schedule_trim();
        }
        if reduced {
            self.sync_hwnd_bounds(st, true);
        } else {
            self.arm_settle_timer(st, Instant::now());
        }
        Some(Input::Do((sort.make)(sort.id, how)))
    }

    /// Nút nhận thả ở toạ độ này, nếu có.
    fn drop_at(&self, st: &WinState<A>, carry_id: u64, lx: f32, ly: f32) -> Option<Input<A>> {
        let frame = st.frames.iter().rev().find(|f| hit::rect_contains(f.frame.rect, lx, ly))?;
        let spec = hit::at_accept(&frame.hit, lx, ly)?.accept.as_ref()?;
        Some(Input::Do((spec.make)(carry_id, spec.slot)))
    }

    fn peer_drop(st: &WinState<A>, x: i32, y: i32) -> Option<Input<A>> {
        let sort = st.active_press.as_ref()?.sort.as_ref().filter(|s| s.last.is_some())?;
        let link = st.sort_peer.as_ref().filter(|p| p.group == sort.group)?;
        let other = link.window.upgrade()?;
        let peer = other.state.try_borrow().ok()?;
        if !peer.visible { return None; }
        let x = (x - peer.origin.0) as f32 / peer.scale;
        let y = (y - peer.origin.1) as f32 / peer.scale;
        let bar = if link.into_list { st } else { &*peer };
        let capacity = bar.frames.iter().flat_map(|f| &f.hit.targets)
            .filter(|t| t.sort.as_ref().is_some_and(|s| s.group == link.group)).count();
        for t in peer.frames.iter().flat_map(|f| &f.hit.targets) {
            let Some(s) = t.sort.as_ref().filter(|s| s.group == link.group) else { continue };
            if hit::rect_contains(t.rect, x, y) && t.clip.is_none_or(|r| hit::rect_contains(r, x, y)) {
                let after = if link.into_list { y > t.rect.y + t.rect.h * 0.5 } else { x > t.rect.x + t.rect.w * 0.5 };
                return Some(Input::Do((link.dropped)(sort.id, s.id, after, link.into_list, capacity)));
            }
        }
        None
    }

    fn handle_lbutton_up(&self, cx: i32, cy: i32) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut elsewhere = None;
        {
            let mut st = self.state.borrow_mut();
            let (lx, ly) = self.client_to_logical(&st, cx, cy);

            if let Some(drag) = st.end_resize() {
                let (w, h) = drag.size((lx, ly));
                if let Some(cfg) = &st.resize {
                    let keep = !escape_down() && drag.moved((lx, ly));
                    out.push(Input::Do(if keep { (cfg.sized)(w.round() as u16, h.round() as u16, true) } else { (cfg.sized)(0, 0, false) }));
                }
                self.sync_hwnd_bounds(&mut st, true);
                self.sync_region(&mut st);
            }
            // Windows có thể gộp các tin rê chuột ngay trước khi nhả nút.
            if let Some(events) = self.page_move(&mut st, lx, ly) {
                out.extend(events);
            }
            st.pan = None;
            self.page_release(&mut st, false);
            st.grip_drag = None;
            let cancel = escape_down();
            if !cancel && let Some(drop) = Self::peer_drop(&st, cx + st.hwnd_rect.left, cy + st.hwnd_rect.top) {
                self.sort_end(&mut st, Sorted::Drop);
                out.push(drop);
            } else {
                // The last WM_MOUSEMOVE may have been coalesced. Resolve the release
                // against the current layout without restarting a pending group hold.
                if !cancel && let Some(s) = st.active_press.as_ref().and_then(|p| p.sort.as_ref())
                    && s.last.is_some() && s.group == pilune_core::msg::APP_SORT_GROUP
                    && let Some(step) = sort_near(&st, s.id, s.group, lx, ly, true)
                    && Some(step) != s.last
                {
                    out.push(Input::Do((s.make)(s.id, step)));
                }
                out.extend(self.sort_end(&mut st, if cancel { Sorted::Cancel } else { Sorted::Drop }));
            }
            let pressed = st.active_press.take();
            if let Some(ho) = &mut st.hover_overlay { ho.press(1.0); }
            let reduced = self.ui.is_reduced_motion();
            if let Some(p) = pressed {
                if p.press_scale < 0.999
                    && let Some(f) = st.frames.iter_mut().find(|f| f.id == p.target.frame_id)
                {
                    if let Some(lk) = p.layer_key
                        && f.view.has_layer(lk)
                    {
                        f.view.set_press(self.ui.compositor(), lk, 1.0, reduced);
                    } else if p.frame_press {
                        f.set_frame_press(self.ui.compositor(), 1.0, reduced);
                    }
                }

                if let Some(g) = st.ghost.take() {
                    g.close(&self.host_root);
                    self.sync_region(&mut st);
                    self.ui.schedule_trim();
                }

                if let Some(slot) = p.drag && let Some(t) = self.get_target(&st, p.target)
                    && t.drag.as_ref().is_some_and(|d| d.slot == slot)
                    && let Some(end) = t.gesture(Gesture::DragEnd)
                {
                    out.push(Input::Do(end.clone()));
                }
                if let Some((carry_id, _, _, true)) = p.carry {
                    // Thả kéo-thả: nút `accept` sâu nhất trong cửa sổ này, không có thì hỏi các cửa sổ khác.
                    match self.drop_at(&st, carry_id, lx, ly) {
                        Some(input) => out.push(input),
                        None => elsewhere = Some((carry_id, cx + st.hwnd_rect.left, cy + st.hwnd_rect.top)),
                    }
                } else if p.drag.is_none()
                    && !p.hold_fired
                    && let Some(click) = p.click
                    && let Some(frame) = st.frames.iter().find(|f| f.id == p.target.frame_id)
                {
                    let on_down = hit::rect_contains(hit::expanded_rect(p.down_rect), lx, ly);
                    let on_now = p
                        .layer_key
                        .and_then(|k| frame.hit.targets.iter().find(|t| t.key == Some(k)))
                        .is_some_and(|t| hit::rect_contains(hit::expanded_rect(t.rect), lx, ly));
                    if on_down || on_now {
                        if let Some(i) = st.pages.as_mut().and_then(|p| p.button(&click)) {
                            out.push(Input::PreparePage(i));
                        } else {
                            out.push(Input::Do(click));
                        }
                    }
                }
            }
        }
        if let Some((carry_id, x, y)) = elsewhere {
            let at = LPARAM((y as i16 as u16 as isize) << 16 | (x as i16 as u16 as isize));
            for hwnd in HOSTS.with_borrow(|h| h.clone()) {
                // SAFETY: Các cửa sổ cùng luồng, cùng lớp; chỉ truyền số, không truyền con trỏ.
                let taken = hwnd != self.hwnd
                    && unsafe { SendMessageW(hwnd, WM_APP_DROP, Some(WPARAM(carry_id as usize)), Some(at)) }.0 == 1;
                if taken {
                    break;
                }
            }
        }
        // Thả bắt chuột sau khi đã trả `borrow_mut`, vì ReleaseCapture gửi WM_CAPTURECHANGED đồng bộ.
        // SAFETY: Thả bắt chuột sau khi nhả phím trái.
        unsafe {
            let _ = ReleaseCapture();
        }
        out
    }

    fn handle_button_action(&self, cx: i32, cy: i32, g: Gesture) -> Vec<Input<A>> {
        let mut out = Vec::new();
        // Bấm phải trong lúc đang kéo là thôi kéo, như mọi nơi khác trong Windows.
        let cancelled = self.sort_end(&mut self.state.borrow_mut(), Sorted::Cancel);
        if cancelled.is_some() {
            out.extend(cancelled);
            return out;
        }
        let st = self.state.borrow();
        let (lx, ly) = self.client_to_logical(&st, cx, cy);
        if self.find_frame_at(&st, lx, ly).is_none() {
            if self.takes_keys.get() && g == Gesture::Right {
                out.push(Input::FocusLost);
            }
            return out;
        }
        if let Some((id, t)) = self.find_target_at(&st, lx, ly) {
            // Nút không nhận cử chỉ này thì hỏi nút bao ngoài: bấm phải ở đâu trong cụm cũng mở menu của cụm.
            let around = || {
                let f = st.frames.iter().find(|f| f.id == id)?;
                hit::holding(&f.hit, lx, ly, |t| t.gesture(g).is_some())?.gesture(g)
            };
            out.extend(t.gesture(g).or_else(around).map(|a| Input::Do(a.clone())));
        }
        out
    }

    fn handle_wheel(&self, cx: i32, cy: i32, delta: i32) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut st = self.state.borrow_mut();
        // WM_MOUSEWHEEL truyền toạ độ màn hình; quy đổi về `origin`.
        let lx = (cx - st.origin.0) as f32 / st.scale;
        let ly = (cy - st.origin.1) as f32 / st.scale;

        if st.active_press.as_mut().is_some_and(|p| p.hold.take().is_some()) {
            self.cancel_hold_timer();
        }

        let wheel_hit = st.frames.iter().rev().find_map(|f| {
            if !hit::rect_contains(f.frame.rect, lx, ly) {
                return None;
            }
            hit::at_wheel(&f.hit, lx, ly).map(|t| (f.id, t.wheel.clone(), t.scroll_key, t.scroll_max, t.spring_wheel))
        });

        if st.pages.is_some() {
            let owns = wheel_hit.as_ref().is_some_and(|(_, wheel, _, max, _)| {
                *max > 0. || matches!(wheel, Some(crate::node::Wheel::Plain(_) | crate::node::Wheel::Named(..)))
            });
            if st.pages.as_ref().is_some_and(paging::Pages::busy) || !owns {
                drop(st);
                return self.page_wheel(-delta, true);
            }
            st.page_wheel.reserve();
        }
        let Some((fid, wheel_fn, scroll_key, scroll_max, spring_wheel)) = wheel_hit else {
            return out;
        };

        if let Some(wf) = wheel_fn {
            st.wheel_accum += delta;
            let steps = st.wheel_accum / 120;
            if steps != 0 {
                st.wheel_accum -= steps * 120;
                out.push(Input::Do(match wf {
                    crate::node::Wheel::Plain(make) | crate::node::Wheel::Pan(make) => make(steps),
                    crate::node::Wheel::Named(id, make) => make(id, steps),
                    crate::node::Wheel::Scroll(_) => return out, // Resolved by at_wheel.
                }));
            }
        } else if let Some(sk) = scroll_key
            && scroll_max > 0.0
        {
            let cur = st.scrolls.get(&sk).copied().unwrap_or(0.0);
            let next = (cur - (delta as f32) * 40.0 / 120.0).clamp(0.0, scroll_max);
            if (next - cur).abs() > 0.1
                && let Some(i) = st.frames.iter().position(|f| f.id == fid)
            {
                self.scroll(&mut st, i, sk, next, spring_wheel);
                self.sync_thumbs(&mut st);
            }
        }

        out
    }

    fn handle_key_down(&self, vk: u16) -> Vec<Input<A>> {
        // SAFETY: Chỉ đọc trạng thái phím của luồng này.
        let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        // SAFETY: Chỉ đọc trạng thái phím của luồng này.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        self.handle_key_down_inner(vk, ctrl, shift)
    }

    fn handle_key_down_inner(&self, vk: u16, ctrl: bool, shift: bool) -> Vec<Input<A>> {
        let mut out = Vec::new();
        let mut st = self.state.borrow_mut();

        if st.button_filter.is_some() && vk != VK_ESCAPE.0 {
            let (prev, next) = if st.bar_edge.vertical() { (VK_UP, VK_DOWN) } else { (VK_LEFT, VK_RIGHT) };
            if vk == prev.0 || vk == next.0 || vk == VK_TAB.0 {
                let back = vk == prev.0 || (vk == VK_TAB.0 && shift);
                self.select_button(&mut st, if back { -1 } else { 1 });
            } else if let Some(t) = st.kbd_focus.and_then(|tr| self.get_target(&st, tr)) {
                let gesture = if vk == VK_RETURN.0 {
                    Gesture::Click
                } else if vk == VK_APPS.0 || (vk == VK_F10.0 && shift) {
                    Gesture::Right
                } else {
                    return out;
                };
                out.extend(t.gesture(gesture).cloned().map(Input::Do));
            }
            return out;
        }
        let typing = st.input_state.is_some();
        if let Some(pages) = &mut st.pages {
            if vk == VK_ESCAPE.0 && pages.busy() {
                self.cancel_page(&mut st);
                return out;
            }
            if (ctrl && vk == VK_TAB.0)
                || (!typing && (vk == VK_LEFT.0 || vk == VK_RIGHT.0))
            {
                return pages.key(vk, shift);
            }
        }
        if vk == VK_ESCAPE.0 {
            let peer = st.sort_peer.as_ref().and_then(|p| p.window.upgrade());
            let cancelled = self.sort_end(&mut st, Sorted::Cancel).map(|event| (self.hwnd, event))
                .or_else(|| {
                    let other = peer.as_ref()?;
                    let mut state = other.state.try_borrow_mut().ok()?;
                    let event = other.sort_end(&mut state, Sorted::Cancel)?;
                    Some((other.hwnd, event))
                });
            if let Some((hwnd, cancel)) = cancelled {
                drop(st);
                // SAFETY: Release only our own capture after dropping both borrows.
                // WM_CAPTURECHANGED is synchronous and must not cancel the next press.
                unsafe {
                    if windows::Win32::UI::Input::KeyboardAndMouse::GetCapture() == hwnd {
                        let _ = ReleaseCapture();
                    }
                }
                out.push(cancel);
                return out;
            }
            if let Some(inp) = st.input_state.as_mut()
                && !inp.comp.is_empty()
            {
                inp.comp.clear();
                self.redraw_input_overlay(&mut st);
                return out;
            }
            out.push(Input::Escape);
            return out;
        }

        // Ctrl+F đưa con trỏ vào ô "Tìm cài đặt" (hoặc ô gõ đầu tiên trong khung đang mở).
        if ctrl && vk == VK_F.0 {
            let find_key = Key::of("settings-find");
            let chosen = st.frames.last().and_then(|f| {
                f.hit
                    .targets
                    .iter()
                    .find(|t| t.is_input && t.input_layer_key == Some(find_key))
                    .or_else(|| f.hit.targets.iter().find(|t| t.is_input))
                    .map(|t| TargetRef { frame_id: f.id, target_id: t.id })
            });
            if let Some(tr) = chosen {
                if let Some(fr) = &st.focus_ring {
                    fr.hide();
                }
                self.activate_input_target(&mut st, tr, None);
                return out;
            }
        }

        // SAFETY: Chỉ đọc trạng thái phím của luồng này.
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(k.0)) } < 0;
        let alt = held(VK_MENU);
        if vk == VK_A.0 && ctrl && !shift && !alt && st.input_state.is_none()
            && let Some(action) = st.frames.last().and_then(|frame| frame.hit.targets.iter()
                .find_map(|t| t.gesture(Gesture::SelectAll)))
        {
            return vec![Input::Do(action.clone())];
        }
        if vk == VK_SPACE.0 && (ctrl || alt || held(VK_LWIN) || held(VK_RWIN)) {
            return out;
        }
        if (vk == VK_SPACE.0 || vk == VK_F3.0) && !ctrl && !shift && !alt
            && st.input_state.as_ref().is_none_or(|i| i.comp.is_empty() && (vk == VK_F3.0 || i.text.is_empty()))
            && let Some(frame) = st.frames.last()
            && let Some(action) = st.kbd_focus.or(st.hovered_target)
                .filter(|tr| tr.frame_id == frame.id)
                .and_then(|tr| self.get_target(&st, tr))
                .and_then(|t| t.gesture(Gesture::Preview))
                .or_else(|| frame.hit.targets.iter().find_map(|t| t.gesture(Gesture::DefaultPreview)))
                .cloned()
        {
            if vk == VK_SPACE.0 && let Some(inp) = st.input_state.as_mut() { inp.skip_char = Some(u16::from(b' ')); }
            return vec![Input::Do(action)];
        }

        if let Some(inp) = st.input_state.as_mut() {
            inp.skip_char = None;
        }

        // Ô tìm dùng mũi tên và Enter để chọn kết quả; phím tắt (1..9, Dấu cách, Ctrl+P, Del) chỉ chiếm khi `live.nav` nhận.
        if let Some(live) = self.live(&st) {
            if vk == VK_RETURN.0
                && shift
                && let Some(inp) = st.input_state.as_mut()
                && inp.style.lines != 1
            {
                inp.insert_str("\n");
                out.extend(self.edited(&mut st));
                return out;
            }
            let empty = st.input_state.as_ref().is_some_and(|i| i.text.is_empty() && i.comp.is_empty());
            let at_end = st
                .input_state
                .as_ref()
                .is_some_and(|i| i.comp.is_empty() && i.selected_text().is_none() && i.caret == i.text.chars().count());
            let mapped = match vk {
                v if v == VK_UP.0 => Some((Nav::Up, None)),
                v if v == VK_DOWN.0 => Some((Nav::Down, None)),
                v if v == VK_LEFT.0 && empty => Some((Nav::Left, None)),
                v if v == VK_RIGHT.0 && empty => Some((Nav::Right, None)),
                v if v == VK_RETURN.0 => Some((Nav::Enter { ctrl, shift }, None)),
                v if v == VK_P.0 && ctrl && !shift && !alt => Some((Nav::Pin, None)),
                v if v == VK_DELETE.0 && !ctrl && !shift && !alt && at_end => Some((Nav::Delete, None)),
                v if v == VK_SPACE.0 && empty && !ctrl && !shift && !alt => Some((Nav::Space, Some(u16::from(b' ')))),
                v if empty && !ctrl && !shift && !alt && (u16::from(b'1')..=u16::from(b'9')).contains(&v) => {
                    Some((Nav::Digit((v - u16::from(b'0')) as u8), Some(v)))
                }
                v if empty && !ctrl && !shift && !alt && (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&v) => {
                    let d = (v - VK_NUMPAD1.0 + 1) as u8;
                    Some((Nav::Digit(d), Some(u16::from(b'0' + d))))
                }
                _ => None,
            };
            if let Some((nav, skip)) = mapped
                && let Some(a) = (live.nav)(nav)
            {
                if let Some(inp) = st.input_state.as_mut() {
                    inp.skip_char = skip;
                }
                // Chữ của tràng phím vừa rồi phải tới trước, để Enter mở đúng thứ vừa gõ.
                out.extend(self.tell(&mut st));
                out.push(Input::Do(a));
                return out;
            }
        }

        // Khung không có ô gõ tự nhận phím mở rộng (như màn xem trước của Kho tạm).
        if st.input_state.is_none()
            && let Some(on_keys) = st.frames.last().and_then(|f| f.frame.content.on_keys)
        {
            let nav = match vk {
                v if v == VK_UP.0 => Some(Nav::Up),
                v if v == VK_DOWN.0 => Some(Nav::Down),
                v if v == VK_LEFT.0 => Some(Nav::Left),
                v if v == VK_RIGHT.0 => Some(Nav::Right),
                v if v == VK_RETURN.0 => Some(Nav::Enter { ctrl, shift }),
                v if v == VK_P.0 && ctrl && !shift && !alt => Some(Nav::Pin),
                v if v == VK_DELETE.0 && !ctrl && !shift && !alt => Some(Nav::Delete),
                v if v == VK_SPACE.0 && !ctrl && !shift && !alt => Some(Nav::Space),
                v if !ctrl && !shift && !alt && (u16::from(b'1')..=u16::from(b'9')).contains(&v) => {
                    Some(Nav::Digit((v - u16::from(b'0')) as u8))
                }
                v if !ctrl && !shift && !alt && (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&v) => {
                    Some(Nav::Digit((v - VK_NUMPAD1.0 + 1) as u8))
                }
                _ => None,
            };
            if let Some(a) = nav.and_then(on_keys) {
                out.push(Input::Do(a));
                return out;
            }
        }

        // Khung không có ô gõ tự nhận điều hướng (như bảng khay mở bằng Win+B).
        if st.input_state.is_none()
            && let Some(on_nav) = st.frames.last().and_then(|f| f.frame.content.on_nav)
        {
            let nav = match vk {
                v if v == VK_UP.0 => Some(TrayNav::Up),
                v if v == VK_DOWN.0 => Some(TrayNav::Down),
                v if v == VK_LEFT.0 => Some(TrayNav::Left),
                v if v == VK_RIGHT.0 => Some(TrayNav::Right),
                v if v == VK_RETURN.0 => Some(TrayNav::Enter),
                v if v == VK_APPS.0 || (v == VK_F10.0 && shift) => Some(TrayNav::Menu),
                _ => None,
            };
            if let Some(a) = nav.and_then(on_nav) {
                out.push(Input::Do(a));
                return out;
            }
        }

        // Phím chỉnh sửa khi đang đứng trong ô gõ một dòng.
        if st.input_state.is_some() {
            match vk {
                v if v == VK_BACK.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        if ctrl { inp.delete_word() } else { inp.backspace() }
                    }
                    out.extend(self.edited(&mut st));
                    return out;
                }
                v if v == VK_DELETE.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        inp.delete();
                    }
                    out.extend(self.edited(&mut st));
                    return out;
                }
                v if v == VK_A.0 && ctrl => {
                    if let Some(inp) = st.input_state.as_mut() {
                        (inp.anchor, inp.caret) = (Some(0), inp.text.chars().count());
                    }
                    self.redraw_input_overlay(&mut st);
                    return out;
                }
                v if ctrl && (v == VK_C.0 || v == VK_X.0 || v == VK_INSERT.0) => {
                    let copied = st.input_state.as_ref().filter(|i| !i.secret).and_then(|i| i.selected_text().map(String::from));
                    if copied.is_some() && v == VK_X.0 {
                        if let Some(inp) = st.input_state.as_mut() {
                            inp.cut_selected();
                        }
                        out.extend(self.edited(&mut st));
                    }
                    // Ghi clipboard ngoài `borrow_mut`: app theo dõi clipboard có thể bắt Windows gửi tin tới đây.
                    drop(st);
                    if let Some(text) = copied {
                        set_clipboard_text(self.hwnd, &text);
                    }
                    return out;
                }
                // Bộ gõ để ở chế độ "dùng clipboard" chép chữ có dấu rồi gửi Shift+Insert, nên phải giữ nguyên từng dấu cách.
                v if v == VK_INSERT.0 && shift => {
                    drop(st);
                    if let Some(text) = clipboard_text(self.hwnd) {
                        out.extend(self.insert_pasted(&text));
                    }
                    return out;
                }
                v if v == VK_V.0 && ctrl => {
                    // Đọc clipboard ngoài `borrow_mut`: app giữ clipboard có thể bắt Windows gửi tin tới đây.
                    drop(st);
                    if let Some(text) = clipboard_text(self.hwnd) {
                        out.extend(self.paste(&text));
                    }
                    return out;
                }
                v if v == VK_LEFT.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        let to = inp.selected().filter(|_| !shift).map_or(inp.caret.saturating_sub(1), |s| s.0);
                        inp.move_to(to, shift);
                    }
                    self.redraw_input_overlay(&mut st);
                    self.update_ime_position(&st);
                    return out;
                }
                v if v == VK_RIGHT.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        let to = inp.selected().filter(|_| !shift).map_or(inp.caret + 1, |s| s.1);
                        inp.move_to(to, shift);
                    }
                    self.redraw_input_overlay(&mut st);
                    self.update_ime_position(&st);
                    return out;
                }
                v if v == VK_HOME.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        inp.move_to(0, shift);
                    }
                    self.redraw_input_overlay(&mut st);
                    self.update_ime_position(&st);
                    return out;
                }
                v if v == VK_END.0 => {
                    if let Some(inp) = st.input_state.as_mut() {
                        inp.move_to(usize::MAX, shift);
                    }
                    self.redraw_input_overlay(&mut st);
                    self.update_ime_position(&st);
                    return out;
                }
                v if v == VK_RETURN.0 => {
                    let submit = st.input_state.as_ref().and_then(|inp| {
                        let tr = TargetRef {
                            frame_id: inp.frame_id,
                            target_id: inp.target_id,
                        };
                        let make = self.get_target(&st, tr)?.input_make?;
                        Some((make, inp.value()))
                    });
                    if let Some((make, text)) = submit {
                        if let Some(inp) = st.input_state.as_mut() {
                            inp.text.clear();
                            inp.comp.clear();
                            (inp.caret, inp.anchor) = (0, None);
                        }
                        self.redraw_input_overlay(&mut st);
                        self.update_ime_position(&st);
                        out.push(Input::Do(make(text)));
                    }
                    return out;
                }
                _ => {}
            }
        }

        // Có thể còn chữ chưa báo do bộ gõ gửi cả tràng phím ngay trước Tab.
        if vk == VK_TAB.0 && st.input_state.is_some() {
            out.extend(self.tell(&mut st));
        }
        // Điều hướng bàn phím: Tab, phím mũi tên, Enter / Space.
        let Some(active_frame) = st.frames.last() else {
            return out;
        };
        let fid = active_frame.id;
        let cur_idx = st.kbd_focus.and_then(|k| (k.frame_id == fid).then_some(k.target_id));

        let next_idx = match vk {
            v if v == VK_TAB.0 => {
                // Shift+Tab thì đi ngược.
                hit::next_tab(&active_frame.hit, cur_idx, shift)
            }
            v if v == VK_UP.0 => hit::next_arrow(&active_frame.hit, cur_idx, Dir::Up),
            v if v == VK_DOWN.0 => hit::next_arrow(&active_frame.hit, cur_idx, Dir::Down),
            v if v == VK_LEFT.0 => hit::next_arrow(&active_frame.hit, cur_idx, Dir::Left),
            v if v == VK_RIGHT.0 => hit::next_arrow(&active_frame.hit, cur_idx, Dir::Right),
            v if v == VK_RETURN.0 || v == VK_SPACE.0 => {
                if let Some(idx) = cur_idx
                    && let Some(action) = hit::activate(&active_frame.hit, idx)
                {
                    out.push(Input::Do(action));
                }
                return out;
            }
            _ => return out,
        };

        if let Some(idx) = next_idx {
            let tr = TargetRef {
                frame_id: fid,
                target_id: idx,
            };
            st.kbd_focus = Some(tr);
            if let Some(t) = self.get_target(&st, tr).cloned() {
                if t.is_input {
                    if let Some(fr) = &st.focus_ring {
                        fr.hide();
                    }
                    self.activate_input_target(&mut st, tr, None);
                } else if let Some(fr) = &st.focus_ring {
                    let _ = fr.brush.SetColor(to_ui_color(self.ui.ink_color().alpha(210. / 255.)));
                    fr.show(t.rect, t.radius, st.scale);
                }
            }
        }

        out
    }

    /// Chèn chữ dán vào ô đang gõ. Ô chỉ có một dòng nên xuống dòng thành dấu cách.
    fn paste(&self, text: &str) -> Option<Input<A>> {
        self.insert_pasted(text.trim())
    }

    fn insert_pasted(&self, text: &str) -> Option<Input<A>> {
        let mut st = self.state.borrow_mut();
        let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(PASTE_MAX).collect();
        st.input_state.as_mut()?.insert_str(&text);
        self.edited(&mut st)
    }

    fn handle_char(&self, unit: u16) -> Option<Input<A>> {
        let mut st = self.state.borrow_mut();
        let inp = st.input_state.as_mut()?;
        if inp.skip_char.take() == Some(unit) {
            return None;
        }
        // Bỏ qua ký tự điều khiển (Enter/Backspace/Esc đã xử lý trong WM_KEYDOWN).
        if unit < 0x20 || unit == 0x7f {
            return None;
        }
        // Ghép cặp surrogate UTF-16 để gõ được emoji và chữ ngoài BMP.
        if (0xD800..=0xDBFF).contains(&unit) {
            inp.high_surrogate = Some(unit);
            return None;
        }
        let ch = if (0xDC00..=0xDFFF).contains(&unit) {
            let hi = inp.high_surrogate.take()?;
            let code = 0x10000 + (((u32::from(hi) - 0xD800) << 10) | (u32::from(unit) - 0xDC00));
            char::from_u32(code)
        } else {
            inp.high_surrogate = None;
            char::from_u32(u32::from(unit))
        };
        let mut buf = [0u8; 4];
        inp.insert_str(ch?.encode_utf8(&mut buf));
        self.edited(&mut st)
    }

    /// `None` khi không phải việc của ô gõ. Chữ đang soạn dở cũng được báo ra ngoài, xem [`InputFieldState::value`].
    fn handle_ime_composition(&self, lparam: isize) -> Option<Vec<Input<A>>> {
        let mut st = self.state.borrow_mut();
        st.input_state.as_ref()?;
        let flags = lparam as u32;
        let has_result = (flags & GCS_RESULTSTR.0) != 0;
        let has_comp = (flags & GCS_COMPSTR.0) != 0;
        if !has_result && !has_comp {
            return None;
        }

        // SAFETY: Lấy HIMC của `self.hwnd` để đọc chuỗi IME rồi luôn giải phóng.
        let (result_str, comp_str) = unsafe {
            let himc = ImmGetContext(self.hwnd);
            if himc.is_invalid() {
                return None;
            }
            let res = if has_result {
                Self::read_ime_string(himc, GCS_RESULTSTR)
            } else {
                None
            };
            let cmp = if has_comp {
                Self::read_ime_string(himc, GCS_COMPSTR).or_else(|| Some(String::new()))
            } else {
                None
            };
            let _ = ImmReleaseContext(self.hwnd, himc);
            (res, cmp)
        };

        if let Some(inp) = st.input_state.as_mut() {
            if let Some(r) = result_str {
                inp.comp.clear();
                inp.insert_str(&r);
            }
            if let Some(c) = comp_str {
                if !c.is_empty() {
                    inp.cut_selected();
                }
                inp.comp = c;
            }
        }
        Some(self.edited(&mut st).into_iter().collect())
    }

    /// Phần chỉ có ở cửa sổ thường: bỏ khung gốc, kéo bằng dải trên cùng, theo dõi chỗ đứng và tỉ lệ hiển thị.
    fn framed_msg(&self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_NCCALCSIZE if wparam.0 != 0 => {
                // SAFETY: The window belongs to this thread. With a nonzero wparam Windows passes NCCALCSIZE_PARAMS,
                // whose first rectangle is the new window. Maximized, it hangs over the screen by the hidden border.
                unsafe {
                    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    if self.resizable && IsZoomed(hwnd).as_bool()
                        && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
                    {
                        (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] = info.rcWork;
                    }
                }
                Some(LRESULT(0))
            }
            WM_GETMINMAXINFO if self.resizable => {
                // SAFETY: Windows passes a MINMAXINFO to fill in.
                unsafe { (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: MIN_SIZE.0, y: MIN_SIZE.1 } };
                Some(LRESULT(0))
            }
            // Mặc định Windows vẽ lại khung gốc khi đổi cửa sổ đang dùng. Tham số −1 là đừng vẽ.
            // SAFETY: Chuyển tiếp đúng thông điệp của chính cửa sổ này.
            WM_NCACTIVATE => Some(unsafe { DefWindowProcW(hwnd, msg, wparam, LPARAM(-1)) }),
            WM_NCHITTEST => {
                let mut rect = RECT::default();
                // SAFETY: Query this live window even during a layout update.
                if self.resizable && unsafe { !IsZoomed(hwnd).as_bool() && GetWindowRect(hwnd, &mut rect).is_ok() }
                    // SAFETY: The window belongs to this thread.
                    && let Some(edge) = resize_edge(rect, lparam, unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) })
                {
                    return Some(LRESULT(edge as isize));
                }
                let grip = self.state.try_borrow().is_ok_and(|st| {
                    let (x, y) = ((lparam.0 & 0xffff) as i16 as i32, ((lparam.0 >> 16) & 0xffff) as i16 as i32);
                    let (x, y) = ((x - st.origin.0) as f32 / st.scale, (y - st.origin.1) as f32 / st.scale);
                    y < GRIP_H && self.find_target_at(&st, x, y).is_none_or(|(_, t)| !t.has_pointer_action())
                });
                Some(LRESULT(if grip { HTCAPTION } else { HTCLIENT } as isize))
            }
            WM_WINDOWPOSCHANGED => {
                // Đang tự đặt chỗ thì trạng thái đã đúng rồi, và đang bị mượn nên bỏ qua.
                let mut r = RECT::default();
                if let Ok(mut st) = self.state.try_borrow_mut()
                    // SAFETY: Cửa sổ thuộc luồng này, `r` là vùng ghi hợp lệ.
                    && unsafe { !IsIconic(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok() }
                {
                    if self.resizable {
                        r = client_on_screen(hwnd).unwrap_or(r);
                        let size = Vector2 { x: (r.right - r.left) as f32, y: (r.bottom - r.top) as f32 };
                        let _ = self.host_root.SetSize(size);
                    }
                    st.origin = (r.left, r.top);
                    (st.hwnd_rect, st.area) = (r, r);
                }
                None
            }
            WM_DPICHANGED => {
                // SAFETY: Với tin này Windows gửi con trỏ tới khung nên dùng ở tỉ lệ mới.
                let r = unsafe { *(lparam.0 as *const RECT) };
                let scale = ((wparam.0 >> 16) as f32 / 96.0) * self.ui.ui_scale();
                let frames: Vec<Frame<A>> = {
                    // Đang tự dời cửa sổ sang màn hình khác tỉ lệ thì nơi gọi đã biết tỉ lệ mới rồi.
                    let Ok(mut st) = self.state.try_borrow_mut() else { return Some(LRESULT(0)) };
                    (st.origin, st.scale) = ((r.left, r.top), scale);
                    st.frames.iter().map(|f| f.frame.clone()).collect()
                };
                self.apply_frames(frames, true);
                if self.resizable {
                    // SAFETY: Takes the size Windows suggests for the new scale.
                    let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER) };
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn popup_drag_message(&self, drag: &PopupDrag, msg: u32, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_NCHITTEST => {
                let st = self.state.try_borrow().ok()?;
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let (x, y) = ((x - st.origin.0) as f32 / st.scale, (y - st.origin.1) as f32 / st.scale);
                let on_header = st.frames.iter().any(|f| {
                    let r = f.frame.rect;
                    hit::rect_contains(RectF { h: r.h.min(drag.header), ..r }, x, y)
                });
                (on_header && self.find_target_at(&st, x, y).is_none_or(|(_, t)| !t.has_pointer_action()))
                    .then_some(LRESULT(HTCAPTION as isize))
            }
            WM_ENTERSIZEMOVE => {
                drag.moving.set(true);
                None
            }
            WM_WINDOWPOSCHANGED | WM_EXITSIZEMOVE if drag.moving.get() => {
                let finished = msg == WM_EXITSIZEMOVE;
                if finished {
                    drag.moving.set(false);
                }
                let mut rect = RECT::default();
                let mut st = self.state.try_borrow_mut().ok()?;
                // SAFETY: Reads the bounds of this window into a local RECT.
                if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_ok() {
                    let (dx, dy) = (rect.left - st.hwnd_rect.left, rect.top - st.hwnd_rect.top);
                    st.origin.0 += dx;
                    st.origin.1 += dy;
                    st.area.left += dx;
                    st.area.right += dx;
                    st.area.top += dy;
                    st.area.bottom += dy;
                    st.hwnd_rect = rect;
                }
                let at = [st.origin.0, st.origin.1];
                drop(st);
                if finished {
                    (drag.moved)(at);
                }
                None
            }
            _ => None,
        }
    }

    fn on_msg(&self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if let Some(raw) = self.raw.get() {
            if matches!(msg, WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION) {
                return None;
            }
            // A desktop slider owns the drag until release. Let the raw window mover
            // see the release to clear its pending press, but never start a move.
            let sliding = self.desktop && msg == WM_MOUSEMOVE && self.state.try_borrow()
                .is_ok_and(|st| st.active_press.as_ref().is_some_and(|p| p.drag.is_some()));
            if !sliding && raw(msg, wparam.0, lparam.0) {
                return Some(LRESULT(0));
            }
        }
        if self.framed
            && let Some(done) = self.framed_msg(hwnd, msg, wparam, lparam)
        {
            return Some(done);
        }
        if let Some(drag) = self.popup_drag.get()
            && let Some(done) = self.popup_drag_message(drag, msg, lparam)
        {
            return Some(done);
        }
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_TIMER if self.desktop && wparam.0 == tilt::TIMER_WIDGET => {
                if let Ok(st) = self.state.try_borrow() { self.widget_region(&st); }
                Some(LRESULT(0))
            }
            WM_NCHITTEST if self.desktop => {
                let st = self.state.try_borrow().ok()?;
                let x = (lparam.0 as i16 as i32 - st.origin.0) as f32;
                let y = ((lparam.0 >> 16) as i16 as i32 - st.origin.1) as f32;
                let hit = tilt::Card::current(&st, Instant::now()).is_some_and(|card| card.contains(x, y));
                Some(LRESULT(if hit { HTCLIENT as isize } else { HTTRANSPARENT as isize }))
            }
            // Bóng đổ của thẻ phủ lên một phần thanh. Chuột ở đó là của thanh, không phải của thẻ.
            WM_NCHITTEST if !self.covers(lparam) => {
                let others = HOSTS.with_borrow(|h| h.clone());
                // SAFETY: Các cửa sổ `Win` cùng luồng, tin trả lời ngay.
                let ask = |h: HWND| unsafe { SendMessageW(h, WM_APP_COVERS, None, Some(lparam)) }.0 == 1;
                others.into_iter().any(|h| h != hwnd && ask(h)).then_some(LRESULT(HTTRANSPARENT as isize))
            }
            WM_APP_COVERS => Some(LRESULT(isize::from(self.covers(lparam)))),
            WM_MOUSEACTIVATE => {
                if !self.takes_keys.get() {
                    Some(LRESULT(MA_NOACTIVATE as isize))
                } else {
                    None
                }
            }
            // Windows supplies the directional resize cursor for non-client edges.
            WM_SETCURSOR if self.resizable && (lparam.0 & 0xffff) as u32 != HTCLIENT => None,
            WM_SETCURSOR => {
                let kind = self
                    .state
                    .try_borrow()
                    .map(|s| s.cursor)
                    .unwrap_or(CursorKind::Arrow);
                let edge = self.state.try_borrow().ok().and_then(|s| s.resize_at(s.pointer));
                let id = if self.popup_drag.get().is_some() && (lparam.0 & 0xffff) as u32 == HTCAPTION {
                    IDC_SIZEALL
                } else {
                    edge.map_or(match kind {
                        CursorKind::Arrow => IDC_ARROW,
                        CursorKind::Hand => IDC_HAND,
                        CursorKind::IBeam => IDC_IBEAM,
                    }, resize::Drag::cursor)
                };
                // SAFETY: Đặt con trỏ chuột hệ thống chuẩn tương ứng với vùng đang rê.
                unsafe {
                    if let Ok(c) = LoadCursorW(None, id) {
                        SetCursor(Some(c));
                    }
                }
                Some(LRESULT(1))
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let inputs = self.handle_mouse_move(x, y);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                let inputs = self.handle_mouse_leave();
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let inputs = self.handle_lbutton_down(x, y);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let inputs = self.handle_lbutton_up(x, y);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_LBUTTONDBLCLK => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let reset = {
                    let st = self.state.borrow();
                    st.resize_at(self.client_to_logical(&st, x, y)).and_then(|_| st.resize.as_ref()).map(|c| (c.sized)(0, 0, true))
                };
                let inputs = reset.map_or_else(|| self.handle_button_action(x, y, Gesture::Double), |a| vec![Input::Do(a)]);
                if inputs.is_empty() {
                    let down = self.handle_lbutton_down(x, y);
                    self.emit(down);
                } else {
                    self.emit(inputs);
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONDOWN => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let st = self.state.borrow();
                let (lx, ly) = self.client_to_logical(&st, x, y);
                let outside = self.find_frame_at(&st, lx, ly).is_none();
                drop(st);
                if outside && self.takes_keys.get() {
                    self.emit(vec![Input::FocusLost]);
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let inputs = self.handle_button_action(x, y, Gesture::Right);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_MBUTTONUP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let inputs = self.handle_button_action(x, y, Gesture::Middle);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let delta = ((wparam.0 >> 16) as i16) as i32;
                let horizontal = msg == WM_MOUSEHWHEEL;
                let inputs = if horizontal { self.page_wheel(delta, false) } else { self.handle_wheel(x, y, delta) };
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_APP_DROP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let dropped = {
                    let st = self.state.borrow();
                    let lx = (x - st.origin.0) as f32 / st.scale;
                    let ly = (y - st.origin.1) as f32 / st.scale;
                    if st.visible { self.drop_at(&st, wparam.0 as u64, lx, ly) } else { None }
                };
                let taken = dropped.is_some();
                self.emit(dropped.into_iter().collect());
                Some(LRESULT(isize::from(taken)))
            }
            // Windows also reports a repeated `SetCapture` by the window that already holds the capture.
            WM_CAPTURECHANGED if lparam.0 == self.hwnd.0 as isize => Some(LRESULT(0)),
            WM_CAPTURECHANGED => {
                let cancelled = self.state.try_borrow_mut().ok().and_then(|mut st| {
                    st.pan = None;
                    self.page_release(&mut st, true);
                    st.grip_drag = None;
                    let resized = st.end_resize().is_some();
                    if resized {
                        self.sync_hwnd_bounds(&mut st, true);
                        self.sync_region(&mut st);
                    }
                    Self::light_grip(&mut st, None);
                    let cancelled = self.sort_end(&mut st, Sorted::Cancel);
                    self.release_active_press(&mut st);
                    let back = st.resize.as_ref().filter(|_| resized).map(|c| Input::Do((c.sized)(0, 0, false)));
                    cancelled.or(back)
                });
                self.emit(cancelled.into_iter().collect());
                Some(LRESULT(0))
            }
            // Alt+F4 trên thẻ chỉ đóng thẻ. Cửa sổ còn dùng lại, chỉ `Drop` mới được huỷ.
            WM_CLOSE => {
                self.emit(vec![if self.framed || self.popup_drag.get().is_some() { Input::Close } else { Input::FocusLost }]);
                Some(LRESULT(0))
            }
            WM_ACTIVATE => {
                let active = (wparam.0 & 0xffff) as u32;
                if active == WA_INACTIVE
                    && let Ok(st) = self.state.try_borrow()
                    && let Some(ring) = &st.focus_ring
                {
                    ring.hide();
                }
                if self.framed && active != WA_INACTIVE {
                    self.emit(vec![Input::Activated]);
                }
                if self.takes_keys.get() && active == WA_INACTIVE {
                    let visible = self.state.try_borrow().is_ok_and(|s| s.visible);
                    if visible {
                        self.emit(vec![Input::FocusLost]);
                    }
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                let vk = (wparam.0 & 0xffff) as u16;
                // Let DefWindowProc and the active input method handle language shortcuts.
                if vk == VK_SPACE.0 && [VK_LWIN, VK_RWIN, VK_CONTROL, VK_MENU].iter().any(|key| {
                    // SAFETY: only read the current thread's modifier state.
                    unsafe { GetKeyState(i32::from(key.0)) < 0 }
                }) { return None; }
                if let Some(make) = self.access_keys.get()
                    && self.takes_keys.get()
                    && let Some(key) = menu_key(vk, lparam.0, || {
                        // SAFETY: Read modifiers only for this thread's keyboard message.
                        [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetKeyState(i32::from(k.0)) < 0 })
                    })
                {
                    self.emit(vec![Input::Do(make(key))]);
                    return Some(LRESULT(0));
                }
                let inputs = self.handle_key_down(vk);
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_SYSKEYDOWN => {
                let vk = (wparam.0 & 0xffff) as u16;
                // SAFETY: Chỉ đọc trạng thái phím của luồng hiện tại; chỉ chặn Shift+F10, còn Alt+F4 giữ nguyên.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                if vk == VK_F10.0 && shift {
                    let inputs = self.handle_key_down_inner(vk, false, true);
                    if !inputs.is_empty() {
                        self.emit(inputs);
                        return Some(LRESULT(0));
                    }
                }
                None
            }
            WM_CHAR => {
                let unit = (wparam.0 & 0xffff) as u16;
                let input = self.handle_char(unit);
                self.emit(input.into_iter().collect());
                Some(LRESULT(0))
            }
            // Bộ gõ hỏi có nhận thẳng ký tự Unicode không, rồi gửi từng mã.
            WM_UNICHAR => {
                if wparam.0 as u32 == UNICODE_NOCHAR {
                    return Some(LRESULT(1));
                }
                let mut units = [0; 2];
                if let Some(c) = char::from_u32(wparam.0 as u32) {
                    let told = c.encode_utf16(&mut units).iter().filter_map(|u| self.handle_char(*u)).collect();
                    self.emit(told);
                }
                Some(LRESULT(0))
            }
            // Chữ đang soạn đã vẽ ngay trong ô, nên không để Windows mở thêm cửa sổ soạn riêng của nó.
            WM_IME_SETCONTEXT => {
                let shown = LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
                // SAFETY: Chuyển tiếp đúng thông điệp của chính cửa sổ này.
                Some(unsafe { DefWindowProcW(hwnd, msg, wparam, shown) })
            }
            WM_IME_STARTCOMPOSITION => {
                let st = self.state.borrow();
                self.update_ime_position(&st);
                st.input_state.is_some().then_some(LRESULT(0))
            }
            WM_IME_COMPOSITION => {
                let inputs = self.handle_ime_composition(lparam.0)?;
                self.emit(inputs);
                Some(LRESULT(0))
            }
            WM_IME_ENDCOMPOSITION => {
                let mut st = self.state.borrow_mut();
                let mut told = None;
                if let Some(inp) = st.input_state.as_mut()
                    && !inp.comp.is_empty()
                {
                    inp.comp.clear();
                    told = self.tell(&mut st);
                }
                drop(st);
                self.emit(told.into_iter().collect());
                Some(LRESULT(0))
            }
            WM_TIMER => {
                match wparam.0 {
                    TIMER_TYPED => {
                        // SAFETY: Hẹn giờ này chỉ chạy một lần cho mỗi tràng phím.
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_TYPED);
                        }
                        let told = self.tell(&mut self.state.borrow_mut());
                        self.emit(told.into_iter().collect());
                    }
                    TIMER_PAGE => self.emit(self.tick_page(Instant::now())),
                    TIMER_SORT_SCROLL => {
                        let out = self.tick_sort_scroll();
                        self.emit(out);
                    }
                    TIMER_HOLD => {
                        // SAFETY: Mỗi lần nhấn chỉ hẹn một lần.
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_HOLD);
                        }
                        let mut out = Vec::new();
                        let mut st = self.state.borrow_mut();
                        let fire = st.active_press.as_ref().and_then(|ap| {
                            if ap.hold_fired {
                                return None;
                            }
                            let hold = ap.hold.clone()?;
                            self.get_target(&st, ap.target)?;
                            if (st.pointer.0 - ap.hold_at.0).hypot(st.pointer.1 - ap.hold_at.1) >= CARRY_THRESHOLD_PX {
                                return None;
                            }
                            Some(hold)
                        });
                        if let (Some(ap), Some(hold)) = (st.active_press.as_mut(), fire) {
                            ap.hold_fired = true;
                            out.push(Input::Do(hold));
                        }
                        drop(st);
                        self.emit(out);
                    }
                    TIMER_SETTLE => {
                        let mut st = self.state.borrow_mut();
                        self.cleanup_expired(&mut st);
                        let now = Instant::now();
                        let all_done = st.exiting_frames.is_empty()
                            && st.frames.iter().all(|f| f.is_settled(now));
                        if all_done {
                            // SAFETY: Mọi lò xo đã đứng yên -> tắt timer settle và thu cửa sổ.
                            unsafe {
                                let _ = KillTimer(Some(hwnd), TIMER_SETTLE);
                            }
                            self.sync_hwnd_bounds(&mut st, true);
                        } else {
                            self.sync_region(&mut st);
                            self.arm_settle_timer(&st, now);
                        }
                    }
                    TIMER_THUMBS => {
                        let mut st = self.state.borrow_mut();
                        if st.thumbs_wait {
                            self.sync_thumbs(&mut st);
                        }
                        if !st.thumbs.step() && !st.thumbs_wait {
                            // SAFETY: Mọi ảnh đã tới độ mờ của nó -> tắt hẹn giờ.
                            unsafe {
                                let _ = KillTimer(Some(hwnd), TIMER_THUMBS);
                            }
                        }
                    }
                    TIMER_TIP => {
                        // SAFETY: Tắt timer tooltip ngay để chỉ bắn một lần.
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_TIP);
                        }
                        let mut st = self.state.borrow_mut();
                        if let Some(tr) = st.tip_pending.take()
                            && st.hovered_target == Some(tr)
                            && st.active_press.is_none()
                            && let Some((fid, target)) = self.find_target_at(&st, st.pointer.0, st.pointer.1)
                            && fid == tr.frame_id && target.id == tr.target_id
                            && target.tip && let Some(label) = target.label.clone()
                        {
                            // The dock can magnify between pointer entry and the timer.
                            let anchor = target.feedback_rect();
                            self.show_tip(&mut st, &label, anchor);
                        }
                    }
                    TIMER_HIDDEN_DISCARD => {
                        // SAFETY: Tắt timer sau khi kích hoạt một lần.
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_HIDDEN_DISCARD);
                        }
                        let mut st = self.state.borrow_mut();
                        if !st.visible && !st.frames.is_empty() {
                            st.saved_frames = st.frames.iter().map(|f| f.frame.clone()).collect();
                            for f in st.frames.drain(..) {
                                f.close(&self.host_root);
                            }
                            for ef in st.exiting_frames.drain(..) {
                                ef.close(&self.host_root);
                            }
                            st.discarded_while_hidden = true;
                            self.ui.schedule_trim();
                        }
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

unsafe extern "system" fn win_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        access::disconnect(hwnd);
        // SAFETY: Thu hồi `Rc<WndDispatch>` và đóng `DesktopWindowTarget` đúng một lần khi cửa sổ bị hủy.
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WndDispatch;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let disp = Rc::from_raw(ptr);
                if let Some(target) = &disp.target { let _ = target.Close(); }
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }
    // SAFETY: Đọc con trỏ `WndDispatch` còn sống cho đến `WM_NCDESTROY` trên cùng luồng STA.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WndDispatch;
    if !ptr.is_null() {
        // SAFETY: `ptr` lấy từ `Rc::into_raw`. Giữ riêng một bản, vì cửa sổ có thể bị huỷ ngay trong lời gọi này
        // (kéo file ra ngoài chạy một vòng tin lồng bên trong).
        let disp = unsafe {
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        if let Some(res) = (disp.handle)(hwnd, msg, wparam, lparam) {
            return res;
        }
    }
    // SAFETY: Thông điệp chưa xử lý giao cho Windows.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ---- Vòng lặp tin nhắn chung và lắng nghe đổi màn hình / DPI ----

struct ListenerGuard(HWND);

impl Drop for ListenerGuard {
    fn drop(&mut self) {
        // SAFETY: Hủy cửa sổ lắng nghe khi `run()` thoát.
        unsafe {
            if IsWindow(Some(self.0)).as_bool() {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

// Mỗi mốc kết thúc đúng một khoảng trên luồng UI. GetMessageW cũng chạy
// callback WinEvent và tin gửi đồng bộ trong khi chờ tin tiếp theo.
const PHASES: [&str; 8] = ["open", "take", "render", "key-press", "timer", "draw", "internal", "win"];
type LoopTotals = [(u64, u64); PHASES.len()];
thread_local! {
    static LOOP_CPU: std::cell::RefCell<(u64, LoopTotals)> =
        const { std::cell::RefCell::new((0, [(0, 0); PHASES.len()])) };
}

fn mark_cpu(phase: usize) {
    use windows::Win32::System::{Threading::GetCurrentThread, WindowsProgramming::QueryThreadCycleTime};
    let mut now = 0;
    // SAFETY: Chỉ đọc chu kỳ của chính luồng này.
    if unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut now) }.is_err() { return; }
    LOOP_CPU.with_borrow_mut(|(last, totals)| {
        let (n, used) = &mut totals[phase];
        *n += 1;
        *used += now.saturating_sub(*last);
        *last = now;
    });
}

pub fn take_loop_cpu() -> impl Iterator<Item = (&'static str, (u64, u64))> {
    PHASES.into_iter().zip(LOOP_CPU.with_borrow_mut(|(_, totals)| std::mem::take(totals)))
}

#[test]
fn loop_cpu_counts_each_interval_once() {
    take_loop_cpu().for_each(drop);
    for phase in [0, 1, 2, 1, 5] { mark_cpu(phase); }
    let counts: Vec<_> = take_loop_cpu().map(|(_, (n, _))| n).collect();
    assert_eq!(counts, [1, 2, 1, 0, 0, 1, 0, 0]);
    assert!(take_loop_cpu().all(|(_, pair)| pair == (0, 0)));
}

/// The message being handled came from a touchpad. Windows never says so for some older drivers.
pub fn from_touchpad() -> bool {
    use windows::Win32::UI::Input::{GetCurrentInputMessageSource, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE};
    let mut source = INPUT_MESSAGE_SOURCE::default();
    // SAFETY: `source` is a local value that Windows only fills in.
    unsafe { GetCurrentInputMessageSource(&mut source) }.is_ok() && source.deviceType == IMDT_TOUCHPAD
}

pub fn run(mut on_display_change: impl FnMut()) -> windows::core::Result<()> {
    ensure_dpi_aware();
    let hinstance = ensure_window_classes()?;
    // SAFETY: Tạo cửa sổ top-level ẩn (không phải HWND_MESSAGE) để nhận broadcast WM_DISPLAYCHANGE / WM_DPICHANGED.
    let listener = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            LISTENER_CLASS,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )?
    };
    let _guard = ListenerGuard(listener);

    let pending = Arc::new(AtomicBool::new(false));
    let raw_pending = Arc::into_raw(Arc::clone(&pending));
    // SAFETY: Lưu bản sao Arc<AtomicBool> vào GWLP_USERDATA; WM_NCDESTROY sẽ thu hồi bằng Arc::from_raw.
    unsafe {
        SetWindowLongPtrW(listener, GWLP_USERDATA, raw_pending as isize);
    }

    let mut msg = MSG::default();
    mark_cpu(0);
    loop {
        // SAFETY: Ngủ hoàn toàn trong `GetMessageW` khi rảnh (0% CPU).
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        mark_cpu(1);
        if ret.0 == -1 {
            return Err(windows::core::Error::from_thread());
        }
        if ret.0 == 0 {
            break;
        }
        // SAFETY: `msg` lấy trực tiếp từ `GetMessageW`.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Xét cờ chứ không xét tin: lúc đang kéo file hay kéo cửa sổ, vòng tin của Windows lấy mất tin đánh thức.
        if pending.swap(false, Ordering::AcqRel) {
            on_display_change();
        }
        use windows::Win32::UI::WindowsAndMessaging as wm;
        mark_cpu(match msg.message {
            WM_MOUSEMOVE | WM_NCHITTEST | WM_SETCURSOR => 2,
            wm::WM_KEYFIRST..=wm::WM_KEYLAST | wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST => 3,
            wm::WM_TIMER => 4,
            wm::WM_PAINT => 5,
            wm::WM_APP.. => 6,
            _ => 7,
        });
    }

    Ok(())
}

unsafe extern "system" fn listener_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            // SAFETY: Đọc `Arc<AtomicBool>` sống cho tới `WM_NCDESTROY`.
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const AtomicBool;
            if !ptr.is_null() {
                // SAFETY: `ptr` hợp lệ vì `WM_NCDESTROY` luôn chạy cuối cùng trên cùng luồng.
                let pending = unsafe { &*ptr };
                if !pending.swap(true, Ordering::AcqRel) {
                    // SAFETY: Tin này chỉ để đánh thức `run()`, nơi gọi `on_display_change` ngoài WndProc.
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_APP_DISPLAY_CHANGE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // SAFETY: Thu hồi bản sao `Arc<AtomicBool>` đúng một lần.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AtomicBool;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Arc::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: Chuyển tiếp thông điệp khác cho Windows.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---- Kéo thả file OLE (IDropTarget nhận CF_HDROP, DoDragDrop kéo file ra ngoài) ----

/// Chỉ cho chép và tạo liên kết khi kéo file ra khỏi Kệ file, không cho chuyển đi.
const DRAG_OUT_EFFECTS: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0);

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn choose_drop_effect(pdweffect: *mut DROPEFFECT) -> DROPEFFECT {
    if pdweffect.is_null() {
        return DROPEFFECT_NONE;
    }
    // SAFETY: `pdweffect` là con trỏ đầu ra hợp lệ do OLE truyền vào `IDropTarget`.
    let allowed = unsafe { *pdweffect };
    if (allowed.0 & DROPEFFECT_COPY.0) != 0 {
        DROPEFFECT_COPY
    } else if (allowed.0 & DROPEFFECT_LINK.0) != 0 {
        DROPEFFECT_LINK
    } else {
        DROPEFFECT_NONE
    }
}

fn set_drop_effect(pdweffect: *mut DROPEFFECT, effect: DROPEFFECT) {
    if !pdweffect.is_null() {
        // SAFETY: `pdweffect` là con trỏ ghi hợp lệ do OLE truyền vào `IDropTarget`.
        unsafe {
            *pdweffect = effect;
        }
    }
}

fn has_hdrop(obj: &IDataObject) -> bool {
    let fmt = hdrop_format();
    // SAFETY: `obj` là đối tượng COM hợp lệ trên luồng STA; chỉ hỏi khả năng cung cấp `CF_HDROP`.
    unsafe { obj.QueryGetData(&fmt) }.is_ok()
}

fn read_hdrop(obj: &IDataObject) -> Option<Vec<String>> {
    let fmt = hdrop_format();
    // SAFETY: `obj` hợp lệ; `ReleaseStgMedium` luôn được gọi trước khi trả về.
    let mut medium = unsafe { obj.GetData(&fmt) }.ok()?;
    let paths = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        // SAFETY: `medium.tymed == TYMED_HGLOBAL` nên nhánh `hGlobal` đang hoạt động và trỏ tới `DROPFILES`.
        unsafe {
            let hdrop = HDROP(medium.u.hGlobal.0);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; len + 1];
                let got = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
                if got > 0 {
                    out.push(String::from_utf16_lossy(&buf[..got]));
                }
            }
            (!out.is_empty()).then_some(out)
        }
    } else {
        None
    };
    // SAFETY: Giải phóng `STGMEDIUM` nhận từ `GetData`.
    unsafe {
        ReleaseStgMedium(&mut medium);
    }
    paths
}

fn open_effect(effect: DROPEFFECT) -> DROPEFFECT {
    effect & (DROPEFFECT_COPY | DROPEFFECT_LINK)
}

fn app_parsing_name(id: &str) -> Option<String> {
    if id.is_empty() || id.contains('\0') { return None; }
    let path = std::path::Path::new(id);
    if path.is_absolute() && path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("lnk")
    }) {
        Some(id.to_owned())
    } else if !id.contains(['/', '\\', ':']) && !matches!(id, "." | "..") {
        Some(format!(r"shell:AppsFolder\{id}"))
    } else {
        None
    }
}

fn app_drop_target(id: &str) -> Option<IDropTarget> {
    let wide: Vec<_> = app_parsing_name(id)?.encode_utf16().chain([0]).collect();
    // SAFETY: OLE is initialized on this thread and the parsing name is NUL terminated.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        use windows::Win32::System::SystemServices::SFGAO_FOLDER;
        if item.GetAttributes(SFGAO_FOLDER).ok()?.contains(SFGAO_FOLDER) { return None; }
        if id.to_ascii_lowercase().ends_with(".lnk") {
            use windows::Win32::{
                Storage::EnhancedStorage::PKEY_Link_TargetParsingPath,
                System::Com::CoTaskMemFree,
                UI::Shell::IShellItem2,
            };
            let link: IShellItem2 = item.cast().ok()?;
            let raw = link.GetString(&PKEY_Link_TargetParsingPath).ok()?;
            if raw.is_null() { return None; }
            let target = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            if !target.ok()?.to_ascii_lowercase().ends_with(".exe") { return None; }
        }
        item.BindToHandler(None, &BHID_SFUIObject).ok()
    }
}

// Keep the original data object and a single Shell target for this hover.
// Take the session out of the RefCell before calling COM, which can reenter us.
struct AppDrag {
    data: Option<IDataObject>,
    hook: DragHook,
    id: Option<DropSite>,
    target: Option<IDropTarget>,
}

impl AppDrag {
    fn leave(&mut self) {
        if let Some(target) = self.target.take() {
            // SAFETY: Balance DragEnter on the same STA when no Drop was sent.
            unsafe { let _ = target.DragLeave(); }
        }
    }

    fn update(&mut self, keys: MODIFIERKEYS_FLAGS, pt: POINTL, effect: *mut DROPEFFECT, dropping: bool) {
        let id = (self.hook)(Some((pt.x, pt.y)));
        if effect.is_null() { return; }
        // SAFETY: OLE supplies an in/out effect for the duration of this callback.
        let allowed = open_effect(unsafe { *effect });
        set_drop_effect(effect, DROPEFFECT_NONE);
        let entering = self.id != id;
        if entering {
            self.leave();
            self.id = id;
            if let Some(DropSite::App(id)) = &self.id {
                if dropping || self.data.is_none() { return; }
                self.target = app_drop_target(id);
            }
        }
        if self.id == Some(DropSite::PinFolder) && self.data.is_some() {
            let mut allowed = allowed;
            set_drop_effect(effect, choose_drop_effect(&mut allowed));
            return;
        }
        let (Some(target), Some(data)) = (&self.target, &self.data) else { return };
        let mut chosen = allowed;
        // SAFETY: Both interfaces belong to this STA. Never offer MOVE, even with Shift.
        let result = unsafe {
            if entering {
                target.DragEnter(data, keys, pt, &mut chosen)
            } else {
                target.DragOver(keys, pt, &mut chosen)
            }
        };
        if result.is_err() {
            if entering { self.target = None; }
            return;
        }
        chosen &= allowed;
        if dropping && chosen != DROPEFFECT_NONE {
            let target = self.target.take().unwrap();
            // SAFETY: Only the target that accepted the current point receives the original object.
            if unsafe { target.Drop(data, keys, pt, &mut chosen) }.is_err() { return; }
        }
        set_drop_effect(effect, chosen & allowed);
    }
}

impl Drop for AppDrag {
    fn drop(&mut self) {
        self.leave();
        (self.hook)(None);
    }
}

#[implement(IDropTarget)]
struct FileDropTarget {
    hwnd: isize,
    dragging_out: Arc<AtomicBool>,
    accepted: AtomicBool,
}

impl FileDropTarget {
    fn take_drag(&self) -> Option<AppDrag> {
        APP_DRAGS.with_borrow_mut(|m| m.remove(&self.hwnd))
    }

    fn hover_hook(&self) -> Option<DragHook> {
        DRAG_HOOKS.with_borrow(|m| m.get(&self.hwnd).cloned())
    }

    fn retain_drag(&self, drag: AppDrag, effect: *mut DROPEFFECT) {
        // Shell calls may pump messages and destroy or replace the destination.
        // Drop stale COM objects outside both registries, even after HWND reuse.
        if self.hover_hook().is_some_and(|hook| Rc::ptr_eq(&hook, &drag.hook)) {
            APP_DRAGS.with_borrow_mut(|m| m.insert(self.hwnd, drag));
        } else {
            set_drop_effect(effect, DROPEFFECT_NONE);
        }
    }

    fn emit_drop(&self, ev: FileDrop) {
        let hook = DROP_HOOKS.with_borrow(|m| m.get(&self.hwnd).cloned());
        if let Some(f) = hook {
            f(ev);
        }
    }
}

impl IDropTarget_Impl for FileDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some(hook) = self.hover_hook() {
            let data = pdataobj.as_ref().filter(|obj| has_hdrop(obj)).cloned();
            let mut drag = AppDrag { data, hook, id: None, target: None };
            drag.update(_grfkeystate, *_pt, pdweffect, false);
            self.retain_drag(drag, pdweffect);
            return Ok(());
        }
        let ok = !self.dragging_out.load(Ordering::Acquire) && pdataobj.as_ref().is_some_and(has_hdrop);
        let effect = if ok { choose_drop_effect(pdweffect) } else { DROPEFFECT_NONE };
        set_drop_effect(pdweffect, effect);
        if effect != DROPEFFECT_NONE {
            if !self.accepted.swap(true, Ordering::AcqRel) {
                self.emit_drop(FileDrop::Enter);
            }
        } else if self.accepted.swap(false, Ordering::AcqRel) {
            self.emit_drop(FileDrop::Leave);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some(mut drag) = self.take_drag() {
            drag.update(_grfkeystate, *_pt, pdweffect, false);
            self.retain_drag(drag, pdweffect);
            return Ok(());
        }
        let effect = if self.accepted.load(Ordering::Acquire) && !self.dragging_out.load(Ordering::Acquire) {
            choose_drop_effect(pdweffect)
        } else {
            DROPEFFECT_NONE
        };
        set_drop_effect(pdweffect, effect);
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        drop(self.take_drag());
        if self.accepted.swap(false, Ordering::AcqRel) {
            self.emit_drop(FileDrop::Leave);
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some(mut drag) = self.take_drag() {
            drag.data = pdataobj.as_ref().filter(|obj| has_hdrop(obj)).cloned();
            drag.update(_grfkeystate, *_pt, pdweffect, true);
            if drag.id == Some(DropSite::PinFolder) && choose_drop_effect(pdweffect) != DROPEFFECT_NONE {
                if let Some(paths) = drag.data.as_ref().and_then(read_hdrop) {
                    self.emit_drop(FileDrop::Drop(paths));
                } else {
                    set_drop_effect(pdweffect, DROPEFFECT_NONE);
                }
            }
            return Ok(());
        }
        if self.hover_hook().is_some() {
            set_drop_effect(pdweffect, DROPEFFECT_NONE);
            return Ok(());
        }
        let was_accepted = self.accepted.swap(false, Ordering::AcqRel);
        if self.dragging_out.load(Ordering::Acquire) {
            set_drop_effect(pdweffect, DROPEFFECT_NONE);
            return Ok(());
        }
        let paths = pdataobj.as_ref().and_then(read_hdrop).unwrap_or_default();
        if !paths.is_empty() {
            let effect = choose_drop_effect(pdweffect);
            set_drop_effect(pdweffect, effect);
            self.emit_drop(FileDrop::Drop(paths));
        } else {
            set_drop_effect(pdweffect, DROPEFFECT_NONE);
            if was_accepted {
                self.emit_drop(FileDrop::Leave);
            }
        }
        Ok(())
    }
}

#[implement(IDropSource)]
struct FileDropSource;

impl IDropSource_Impl for FileDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> HRESULT {
        if fescapepressed.as_bool() || (grfkeystate.0 & MK_RBUTTON.0) != 0 {
            DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[implement(IDataObject)]
struct HdropDataObject {
    paths: Vec<String>,
}

fn build_hdrop_global(paths: &[String]) -> windows::core::Result<HGLOBAL> {
    let hdr = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        pt: POINT::default(),
        fNC: BOOL(0),
        fWide: BOOL(1),
    };
    let mut bytes = Vec::with_capacity(size_of::<DROPFILES>() + paths.len() * 64 + 2);
    // SAFETY: `DROPFILES` là struct C đóng gói 1 byte, không có padding chưa khởi tạo.
    bytes.extend_from_slice(unsafe {
        std::slice::from_raw_parts((&raw const hdr).cast::<u8>(), size_of::<DROPFILES>())
    });
    for p in paths {
        for u in p.encode_utf16().chain([0]) {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());

    // SAFETY: Cấp khối `GMEM_MOVEABLE` đúng kích thước, khoá để chép rồi mở khoá; lỗi thì giải phóng ngay.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let ptr = GlobalLock(block).cast::<u8>();
        if ptr.is_null() {
            let err = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(block));
            return Err(err);
        }
        ptr.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        let _ = GlobalUnlock(block);
        Ok(block)
    }
}

fn matches_hdrop_format(pformatetc: *const FORMATETC) -> bool {
    if pformatetc.is_null() {
        return false;
    }
    // SAFETY: Đã kiểm tra khác null; `FORMATETC` là struct POD của COM.
    let fmt = unsafe { &*pformatetc };
    fmt.cfFormat == CF_HDROP.0
        && (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0
        && fmt.dwAspect == DVASPECT_CONTENT.0
}

impl IDataObject_Impl for HdropDataObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
        if !matches_hdrop_format(pformatetcin) {
            return Err(DV_E_FORMATETC.into());
        }
        let hglobal = build_hdrop_global(&self.paths)?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: hglobal },
            pUnkForRelease: ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(&self, _pformatetc: *const FORMATETC, _pmedium: *mut STGMEDIUM) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        if matches_hdrop_format(pformatetc) { S_OK } else { DV_E_FORMATETC }
    }

    fn GetCanonicalFormatEtc(
        &self,
        pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> HRESULT {
        if !pformatectin.is_null() && !pformatetcout.is_null() {
            // SAFETY: Hai con trỏ hợp lệ do COM truyền vào.
            unsafe {
                *pformatetcout = *pformatectin;
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
        if dwdirection != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let fmts = [hdrop_format()];
        // SAFETY: `fmts` sống hết lời gọi; Shell tự sao chép mảng định dạng.
        unsafe { SHCreateStdEnumFmtEtc(&fmts) }
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: Ref<IAdviseSink>,
    ) -> windows::core::Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

fn hdrop_data_object(paths: &[String]) -> IDataObject {
    HdropDataObject { paths: paths.to_vec() }.into()
}

fn file_data_object(path: &str) -> IDataObject {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: Luồng STA đã khởi tạo COM/OLE; ưu tiên `IDataObject` chuẩn của Shell (có sẵn `CF_HDROP`).
    let shell_obj = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None)
            .and_then(|item| item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
    };
    match shell_obj {
        Ok(obj) if has_hdrop(&obj) => obj,
        _ => hdrop_data_object(&[path.to_string()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::*;
    use pilune_core::color::{BLACK, OK, WARN};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, PostQuitMessage, SendMessageW};

    #[test]
    fn trims_after_enough_surfaces_are_dropped() {
        let ui = Ui::new().unwrap();
        let long = Duration::from_secs(3600);
        ui.painter().trim(long);
        crate::painter::note_freed((4 << 20) - 1);
        assert!(!ui.painter().trim(long), "bỏ ít thì chưa đáng dọn");
        crate::painter::note_freed(1);
        assert!(ui.painter().trim(long), "bỏ nhiều mặt vẽ thì phải dọn dù chữ không đổi");
        assert!(!ui.painter().trim(long), "dọn xong thì đếm lại từ đầu");
    }

    #[test]
    fn glass_support_needs_windows_11_and_working_compositor() {
        assert!(!glass_supported(19045, false));
        assert!(glass_supported(22000, false));
        assert!(!glass_supported(26100, true));
    }

    #[test]
    fn run_exits_cleanly_on_quit() {
        // SAFETY: Gửi WM_QUIT trước khi vào run() để kiểm tra thoát sạch.
        unsafe {
            PostQuitMessage(0);
        }
        let mut count = 0usize;
        run(|| count += 1).expect("run() phải thoát sạch khi nhận WM_QUIT");
        assert_eq!(count, 0);
    }

    #[test]
    fn live_size_matches_fresh_button_centres_on_private_desktop() {
        use pilune_core::config::UiSize::*;
        use windows::Win32::System::StationsAndDesktops::{CloseDesktop, CreateDesktopW, HDESK, SetThreadDesktop};
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        // SAFETY: Only the new thread uses this desktop. It exits before the handle is closed.
        let desk = unsafe { CreateDesktopW(w!("PiluneLiveSize"), None, None, Default::default(), 0x1ff, None).unwrap() };
        let raw = desk.0 as usize;
        let result = std::thread::spawn(move || {
            // SAFETY: No windows have been created on this thread yet.
            unsafe { SetThreadDesktop(HDESK(raw as _)).unwrap() };
            let ui = Ui::new().unwrap();
            ui.reduced_motion(true);
            let make = |name| -> Win<usize> {
                if name == "settings" { Win::window(&ui, name, |_| {}).unwrap() }
                else { Win::new(&ui, false, |_| {}).unwrap() }
            };
            let roles = ["bar", "pill", "control", "settings"];
            let live = roles.map(make);
            for (size, dpi) in [(Medium, 96), (Large, 96), (Small, 96), (ExtraLarge, 96), (Medium, 96), (Medium, 144)] {
                ui.set_ui_scale(size.factor());
                for (i, name) in roles.into_iter().enumerate() {
                    let win = &live[i];
                    let fresh = make(name);
                    let scale = size.factor() * if i == 2 { 1.5 } else { dpi as f32 / 96. };
                    let x = if i == 2 { -1600 } else { 0 };
                    let frame = || Frame {
                        id: Key::of(name),
                        rect: RectF { x: 0., y: 0., w: 460., h: 48. },
                        radius: [0.; 4], fill: Fill::Color(BLACK), shadow: Shadow::None,
                        opacity: 1., background_opacity: 1., from: None, into: None, enter: None, leave: None,
                        content: row((0..3).map(|k| text(format!("B{k}"), 12., 500).size(48., 32.)
                            .button("test", k).key(Key::at("button", k), Motion::Slide)).collect::<Vec<_>>())
                            .pad(300., 8., 0., 0.).size(460., 48.),
                    };
                    fresh.origin(x, 0, scale);
                    fresh.set(vec![frame()]);
                    if i == 3 && dpi != 96 {
                        let r = RECT { left: 0, top: 0, right: 690, bottom: 72 };
                        // SAFETY: Synchronous message to our own framed window.
                        unsafe { SendMessageW(win.hwnd(), WM_DPICHANGED, Some(WPARAM(dpi << 16 | dpi)), Some(LPARAM(&raw const r as isize))) };
                    } else if i == 3 && win.is_visible() {
                        win.rescale(scale, vec![frame()]);
                    } else {
                        win.origin(x, 0, scale);
                        win.set(vec![frame()]);
                    }
                    win.visible(true);
                    let bounds = |w: &Win<usize>| {
                        let mut r = RECT::default();
                        // SAFETY: The window belongs to this thread.
                        unsafe { GetWindowRect(w.hwnd(), &mut r).unwrap() };
                        (r.right - r.left, r.bottom - r.top)
                    };
                    assert_eq!(bounds(win), bounds(&fresh), "{name} {size:?}");
                    for k in 0..3 {
                        let key = Key::at("button", k);
                        let pixels = |w: &Win<usize>| w.inner.state.borrow().frames[0].view.layer_bounds(key);
                        let (at, (w, h)) = pixels(win);
                        assert_eq!(pixels(win), pixels(&fresh), "{name} {size:?} {k}");
                        let (cx, cy) = ((at.x + w / 2.) as i32, (at.y + h / 2.) as i32);
                        win.inner.handle_lbutton_down(cx, cy);
                        assert_eq!(win.inner.handle_lbutton_up(cx, cy), [Input::Do(k)], "{name} {size:?}");
                    }
                }
            }
        }).join();
        // SAFETY: The thread has exited.
        unsafe { CloseDesktop(desk).unwrap() };
        result.unwrap();
    }

    #[test]
    fn a_new_scale_that_arrives_while_the_window_is_being_moved_is_ignored() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::window(&ui, "Thử", |_| {}).unwrap();
        let r = RECT { left: 10, top: 20, right: 310, bottom: 220 };
        let send = || {
            // SAFETY: Gửi thẳng cho cửa sổ của luồng này, `r` sống qua lời gọi.
            unsafe { SendMessageW(win.hwnd(), WM_DPICHANGED, Some(WPARAM(144 << 16 | 144)), Some(LPARAM(&raw const r as isize))) }
        };
        let before = win.inner.state.borrow().scale;
        {
            let _moving = win.inner.state.borrow_mut();
            send();
        }
        assert_eq!(win.inner.state.borrow().scale, before);
        send();
        assert_eq!(win.inner.state.borrow().scale, 1.5);
    }

    #[test]
    fn rect_of_returns_destination_even_mid_flight() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(100, 100, 1.0);

        let fid = Key::of("pill");
        let btn_id = Key::of("btn");
        let make = |w: f32, h: f32| Frame {
            id: fid,
            rect: RectF { x: 0.0, y: 0.0, w, h },
            radius: [17.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Small,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: row([Node::new(Kind::Space).size(40.0, 20.0).bg(OK).key(btn_id, Motion::Slide)])
                .size(w, h)
                .pad(12.0, 7.0, 12.0, 7.0),
            enter: None,
            leave: None,
        };

        win.set(vec![make(288.0, 34.0)]);
        assert_eq!(
            win.rect_of(fid),
            Some(RectF { x: 0.0, y: 0.0, w: 288.0, h: 34.0 })
        );

        // Chuyển ngay sang cỡ bảng lớn (đang trượt lò xo): rect_of phải trả đúng đích 438x486 ngay lập tức.
        win.set(vec![make(438.0, 486.0)]);
        assert_eq!(
            win.rect_of(fid),
            Some(RectF { x: 0.0, y: 0.0, w: 438.0, h: 486.0 })
        );
        let br = win.rect_of(btn_id).expect("phải tìm thấy nút con có khoá");
        assert!((br.x - 12.0).abs() < 0.01 && (br.w - 40.0).abs() < 0.01);
        assert_eq!(win.debug_clip_size(fid), Some((438.0, 486.0)));
    }

    #[test]
    fn a_scroll_area_shows_more_when_the_window_grows() {
        std::thread::spawn(|| {
            use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
            let name = windows::core::HSTRING::from(format!("PiluneaTest{}", std::process::id()));
            // SAFETY: Attach a fresh thread before creating windows. Never switch the input desktop.
            unsafe {
                let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
                SetThreadDesktop(desk).unwrap();
            }
            a_scroll_area_shows_more_when_the_window_grows_private();
        }).join().unwrap();
    }

    fn a_scroll_area_shows_more_when_the_window_grows_private() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let (id, page) = (Key::of("window"), Key::of("page"));
        let shown = |w: f32, h: f32| {
            let list = col([Node::new(Kind::Space).size(50., 2000.).bg(OK).key(Key::of("child"), Motion::Slide)]).size(w, h).scroll().key(page, Motion::Slide);
            win.set(vec![Frame { id, ..at_origin(row([list]), w, h) }]);
            win.inner.state.borrow().frames[0].view.holder_size(page)
        };
        assert_eq!(shown(300., 200.), Some((300., 200.)));
        assert_eq!(shown(500., 400.), Some((500., 400.)), "wider and higher");
        assert_eq!(shown(260., 150.), Some((260., 150.)), "and back");

        if ui.build < 22000 { return; }
        ui.set_liquid(true);
        let glass = Win::<()>::resizable(&ui, "Resize test", |_| {}).unwrap();
        glass.origin(0, 0, 1.);
        let update = |w: i32, h: i32| {
            let mut frame = at_origin(text("Settings", 14., 600), w as f32, h as f32);
            frame.fill = Fill::Glass(Box::new(Fill::Color(BLACK.alpha(0.6))));
            glass.rescale(1., vec![frame]);
            assert!(glass.inner.state.borrow().frames[0].glass_visual.is_some());
        };
        update(600, 420);
        glass.visible(true);
        for (w, h) in [(480, 320), (800, 540), (640, 400)] {
            // SAFETY: Only resize our synthetic window on the private desktop.
            unsafe {
                SetWindowPos(glass.hwnd(), None, 0, 0, w, h, SWP_NOACTIVATE | SWP_NOZORDER).unwrap();
            }
            assert_eq!(glass.client_size(), (w, h));
            for (x, y, expected) in [(1, h/2, HTLEFT), (w-1, h/2, HTRIGHT), (w/2, 1, HTTOP),
                (w/2, h-1, HTBOTTOM), (w-2, h-2, HTBOTTOMRIGHT), (w/2, h/2, HTCLIENT)] {
                let at = LPARAM(((y << 16) | x) as isize);
                assert_eq!(glass.inner.on_msg(glass.hwnd(), WM_NCHITTEST, WPARAM(0), at).unwrap().0, expected as isize);
                if expected != HTCLIENT {
                    assert!(glass.inner.on_msg(glass.hwnd(), WM_SETCURSOR, WPARAM(0), LPARAM(expected as isize)).is_none());
                }
            }
            update(w, h);
        }
        glass.toggle_maximize();
        let (w, h) = glass.client_size();
        assert!(w > 0 && h > 0);
        update(w, h);
        glass.toggle_maximize();
        assert_eq!(glass.client_size(), (640, 400));
        update(640, 400);
    }

    #[test]
    fn reusing_a_centered_frame_for_pointer_follow_resets_its_content_offset() {
        let ui = Ui::new().unwrap();
        ui.reduced_motion(true);
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.25);
        win.set(vec![at_origin(row([]).size(0., 40.), 300., 40.)]);
        let root = win.inner.state.borrow().frames[0].view.root.clone();
        // Seed a prior centering offset so the assertion can read the base
        // property without waiting for the compositor to sample the expression.
        root.SetOffset(Vector3 { x: 25., y: 0., z: 0. }).unwrap();

        let content = col([row([]).size(40., 40.)]).size(40., 200.).follow(|_| ());
        win.set(vec![at_origin(content, 40., 200.)]);

        assert_eq!(win.inner.state.borrow().frames[0].view.root, root);
        assert_eq!(root.Offset().unwrap().x, 0.);
    }

    #[test]
    fn reduced_motion_settles_immediately() {
        let ui = Ui::new().unwrap();
        ui.reduced_motion(true);
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        let fid = Key::of("card");
        win.set(vec![Frame {
            id: fid,
            rect: RectF { x: 10.0, y: 10.0, w: 380.0, h: 240.0 },
            radius: [22.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Large,
            background_opacity: 1.,
            opacity: 1.0,
            from: Some(RectF { x: 10.0, y: 10.0, w: 80.0, h: 34.0 }),
            into: Some(RectF { x: 10.0, y: 10.0, w: 80.0, h: 34.0 }),
            content: Node::new(Kind::Space).size(380.0, 240.0).bg(WARN),
            enter: None,
            leave: None,
        }]);
        assert!(win.settled(), "reduced_motion(true) phải đứng yên ngay lập tức");
    }

    #[test]
    fn non_activating_window_preserves_foreground() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: A fresh test thread, never switching the input desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneTestForeground"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let widget: Win<()> = Win::desktop(&ui, |_| {}).unwrap();
        // SAFETY: Read the extended styles of our own window on this private desktop.
        let style = unsafe { GetWindowLongPtrW(widget.hwnd(), windows::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE) } as u32;
        assert_eq!(style & WS_EX_TOPMOST.0, 0);
        assert_ne!(style & WS_EX_NOACTIVATE.0, 0);
        assert_ne!(style & WS_EX_TOOLWINDOW.0, 0);
        // Give this desktop a known active window before showing the overlay.
        let owner: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        owner.visible(true);
        owner.focus();
        use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
        // SAFETY: Only inspect this thread's active window on the private desktop.
        assert_eq!(unsafe { GetActiveWindow() }, owner.hwnd());
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(40, 40, 1.0);
        win.set(vec![Frame {
            id: Key::of("pill"),
            rect: RectF { x: 0.0, y: 0.0, w: 288.0, h: 34.0 },
            radius: [17.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Small,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: text("Pilune", 14.5, 600).size(288.0, 34.0).center(),
            enter: None,
            leave: None,
        }]);
        win.visible(true);
        // SAFETY: Đọc lại cửa sổ foreground sau khi hiện cửa sổ takes_keys = false.
        let fg_after = unsafe { GetForegroundWindow() };
        assert_ne!(fg_after, win.hwnd());
        // SAFETY: A change of foreground on the user's desktop is unrelated.
        assert_eq!(unsafe { GetActiveWindow() }, owner.hwnd());
        win.visible(false);
    }

    #[test]
    fn close_request_keeps_the_window_and_asks_to_dismiss() {
        let ui = Ui::new().unwrap();
        let got = Rc::new(Cell::new(0));
        let seen = got.clone();
        let win: Win<()> = Win::new(&ui, true, move |ev| {
            assert!(matches!(ev, Input::FocusLost));
            seen.set(seen.get() + 1);
        })
        .unwrap();
        // SAFETY: Gửi thẳng tới cửa sổ của chính luồng này.
        unsafe {
            SendMessageW(win.hwnd(), WM_CLOSE, None, None);
            assert!(IsWindow(Some(win.hwnd())).as_bool());
        }
        assert_eq!(got.get(), 1);
    }

    #[test]
    fn shadow_margin_counts_as_outside_and_crossfade_hits_new_content_only() {
        let ui = Ui::new().unwrap();
        let got: Rc<RefCell<Vec<Input<&'static str>>>> = Rc::new(RefCell::new(Vec::new()));
        let got_cb = Rc::clone(&got);
        let win: Win<&'static str> = Win::new(&ui, true, move |ev| {
            got_cb.borrow_mut().push(ev);
        })
        .unwrap();
        win.origin(0, 0, 1.0);

        let fid = Key::of("panel");
        let f_small = Frame {
            id: fid,
            rect: RectF { x: 80.0, y: 80.0, w: 200.0, h: 40.0 },
            radius: [17.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Large,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: Node::new(Kind::Space).size(200.0, 40.0).key(Key::of("old"), Motion::Slide).button("old", "old"),
            enter: None,
            leave: None,
        };
        let f_big = Frame {
            id: fid,
            rect: RectF { x: 80.0, y: 80.0, w: 300.0, h: 200.0 },
            radius: [22.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Large,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: Node::new(Kind::Space).size(300.0, 200.0).key(Key::of("new"), Motion::Slide).button("new", "new"),
            enter: None,
            leave: None,
        };
        win.set(vec![f_small]);
        win.set(vec![f_big]);

        // Trong lúc đang mờ chéo giữa f_small và f_big:
        // 1) Bấm vào vùng bóng đổ (x=50, y=90, ngoài frame.rect.x=80) -> tính là bên ngoài (FocusLost).
        let (sx, sy) = {
            let st = win.inner.state.borrow();
            assert!(!st.frames[0].fading_views.is_empty(), "phải đang trong pha mờ chéo");
            (50 - st.hwnd_rect.left, 90 - st.hwnd_rect.top)
        };
        let out_shadow = win.inner.handle_lbutton_down(sx, sy);
        assert_eq!(out_shadow, vec![Input::FocusLost]);

        // 2) Bấm vào vùng chồng nhau (120, 95) -> chỉ tính cho nội dung mới ("new"), không phải "old".
        let (cx, cy) = {
            let st = win.inner.state.borrow();
            (120 - st.hwnd_rect.left, 95 - st.hwnd_rect.top)
        };
        let _ = win.inner.handle_lbutton_down(cx, cy);
        let up = win.inner.handle_lbutton_up(cx, cy);
        assert_eq!(up, vec![Input::Do("new")]);
    }

    #[test]
    fn carry_threshold_6px_and_accept_drop() {
        #[derive(Clone, Debug, PartialEq)]
        enum Act {
            Click,
            Drop(u64, u64),
        }
        let ui = Ui::new().unwrap();
        let win: Win<Act> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let content = row([
            Node::new(Kind::Space)
                .size(40.0, 40.0)
                .bg(OK)
                .button("drag", Act::Click)
                .carry(7),
            Node::new(Kind::Space)
                .size(60.0, 40.0)
                .bg(WARN)
                .accept(99, Act::Drop),
        ])
        .gap(10.0);
        win.set(vec![Frame {
            id: Key::of("tray"),
            rect: RectF { x: 0.0, y: 0.0, w: 110.0, h: 40.0 },
            radius: [10.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content,
            enter: None,
            leave: None,
        }]);

        let to_client = |lx: i32, ly: i32| {
            let st = win.inner.state.borrow();
            (lx - st.hwnd_rect.left, ly - st.hwnd_rect.top)
        };

        // Kéo 3 px (< 6 px) rồi thả -> tính là Click, không tạo Drop.
        let (x0, y0) = to_client(20, 20);
        let (x1, y1) = to_client(23, 20);
        let _ = win.inner.handle_lbutton_down(x0, y0);
        let _ = win.inner.handle_mouse_move(x1, y1);
        assert!(win.inner.state.borrow().ghost.is_none());
        assert_eq!(win.inner.handle_lbutton_up(x1, y1), vec![Input::Do(Act::Click)]);

        // Kéo sang ô nhận ở x=75 (>= 6 px) -> hiện bóng kéo và thả ra Drop(7, 99).
        let (x2, y2) = to_client(75, 20);
        let _ = win.inner.handle_lbutton_down(x0, y0);
        let _ = win.inner.handle_mouse_move(x2, y2);
        assert!(win.inner.state.borrow().ghost.is_some());
        assert_eq!(
            win.inner.handle_lbutton_up(x2, y2),
            vec![Input::Do(Act::Drop(7, 99))]
        );
        assert!(win.inner.state.borrow().ghost.is_none());
    }

    #[test]
    fn hold_fires_once_and_suppresses_click() {
        #[derive(Clone, Debug, PartialEq)]
        enum Act {
            Click,
            Held,
        }
        let ui = Ui::new().unwrap();
        let win: Win<Act> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        win.set(vec![Frame {
            id: Key::of("f"),
            rect: RectF { x: 0.0, y: 0.0, w: 80.0, h: 40.0 },
            radius: [10.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            opacity: 1.0,
            background_opacity: 1.0,
            from: None,
            into: None,
            content: Node::new(Kind::Space)
                .size(80.0, 40.0)
                .button("tap", Act::Click)
                .on_hold(Act::Held),
            enter: None,
            leave: None,
        }]);

        let _ = win.inner.handle_lbutton_down(40, 20);
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_HOLD), LPARAM(0));
        assert_eq!(win.inner.handle_lbutton_up(40, 20), Vec::<Input<Act>>::new());

        let _ = win.inner.handle_lbutton_down(40, 20);
        assert_eq!(win.inner.handle_lbutton_up(40, 20), [Input::Do(Act::Click)]);

        let _ = win.inner.handle_lbutton_down(40, 20);
        let _ = win.inner.handle_mouse_move(48, 20);
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_HOLD), LPARAM(0));
        assert_eq!(win.inner.handle_lbutton_up(48, 20), [Input::Do(Act::Click)]);
    }

    #[test]
    fn hold_after_rebuild_does_not_click() {
        #[derive(Clone, Debug, PartialEq)]
        enum Act {
            Click,
            Held,
        }
        let ui = Ui::new().unwrap();
        let win: Win<Act> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let row = |hold_id: u64| {
            Frame {
                id: Key::of("f"),
                rect: RectF { x: 0.0, y: 0.0, w: 80.0, h: 40.0 },
                radius: [10.0; 4],
                fill: Fill::Color(BLACK),
                shadow: Shadow::None,
                opacity: 1.0,
                background_opacity: 1.0,
                from: None,
                into: None,
                content: Node::new(Kind::Space)
                    .size(80.0, 40.0)
                    .button("tap", Act::Click)
                    .on_hold(Act::Held)
                    .key(Key::at("row", hold_id), Motion::Slide),
                enter: None,
                leave: None,
            }
        };
        win.set(vec![row(1)]);
        let _ = win.inner.handle_lbutton_down(40, 20);
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_HOLD), LPARAM(0));
        win.set(vec![row(2)]);
        assert_eq!(win.inner.handle_lbutton_up(40, 20), Vec::<Input<Act>>::new());
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Row {
        Click(u64),
        Sort(u64, Sorted),
        Menu(u64),
    }

    fn tile_list_test(run: impl FnOnce(&Win<Row>, Key, &RefCell<Vec<Input<Row>>>)) {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Only the test thread uses this desktop. Never switch the input desktop.
        unsafe {
            let name = HSTRING::from(format!("PiluneTileList{:?}", std::thread::current().id()));
            let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let events = Rc::new(RefCell::new(vec![]));
        let received = events.clone();
        let win = Win::new(&ui, false, move |event| received.borrow_mut().push(event)).unwrap();
        win.origin(0, 0, 1.0);
        run(&win, Key::of("tile-list"), &events);
    }

    fn tile_list(key: Key, ids: &[u64]) -> Frame<Row> {
        let items = ids.iter().map(|&id| {
            Node::new(Kind::Space).size(120., 40.).bg(OK)
                .sort_in(2, id, Some(Row::Sort)).key(Key::at("tile", id), Motion::Slide)
        }).collect::<Vec<_>>();
        at_origin(col(items).size(120., 80.).scroll().key(key, Motion::Slide), 120., 80.)
    }

    #[test]
    fn tile_list_shrinking_at_bottom_keeps_paint_and_press_aligned() {
        tile_list_test(|win, key, _| {
            win.set(vec![tile_list(key, &[1, 2, 3, 4])]);
            win.inner.handle_wheel(30, 20, -240);
            assert_eq!(win.inner.state.borrow().scrolls[&key], 80.);
            win.set(vec![tile_list(key, &[1, 2, 3])]);
            let st = win.inner.state.borrow();
            let hit = hit::at(&st.frames[0].hit, 30., 20.).unwrap();
            assert_eq!(hit.sort.as_ref().unwrap().id, 2);
            assert_eq!(st.scrolls[&key], 40., "paint must start at tile 2 too");
        });
    }

    #[test]
    fn tile_list_press_follows_visible_reorder() {
        tile_list_test(|win, key, _| {
            win.set(vec![tile_list(key, &[1, 2])]);
            win.set(vec![tile_list(key, &[2, 1])]);
            win.inner.handle_lbutton_down(30, 20);
            let st = win.inner.state.borrow();
            assert_eq!(st.active_press.as_ref().unwrap().sort.as_ref().unwrap().id, 1);
        });
    }

    #[test]
    fn tile_list_reorder_between_press_and_threshold_keeps_start() {
        tile_list_test(|win, key, _| {
            win.set(vec![tile_list(key, &[1, 2])]);
            win.inner.handle_lbutton_down(30, 20);
            win.set(vec![tile_list(key, &[2, 1])]);
            let events = win.inner.handle_mouse_move(40, 20);
            assert_eq!(events.first(), Some(&Input::Do(Row::Sort(1, Sorted::Start))));
        });
    }

    #[test]
    fn tile_list_edges_drop_escape_and_lost_capture() {
        tile_list_test(|win, key, events| {
            win.set(vec![tile_list(key, &[1, 2, 3, 4])]);
            win.inner.handle_wheel(30, 20, -240);
            let event = |step| Input::Do(Row::Sort(3, step));
            for end in 0..3 {
                win.inner.handle_lbutton_down(1, 1);
                assert_eq!(win.inner.handle_mouse_move(200, 20), [event(Sorted::Start), event(Sorted::Away)]);
                assert_eq!(win.inner.handle_mouse_move(119, 79), [event(Sorted::Near(4, true))]);
                match end {
                    0 => assert_eq!(win.inner.handle_lbutton_up(119, 79), [event(Sorted::Drop)]),
                    1 => assert_eq!(win.inner.handle_key_down_inner(VK_ESCAPE.0, false, false), [event(Sorted::Cancel)]),
                    _ => {
                        // SAFETY: Send only to our test window on the hidden desktop.
                        unsafe { SendMessageW(win.hwnd(), WM_CAPTURECHANGED, None, None); }
                        assert!(events.borrow().contains(&event(Sorted::Cancel)));
                    }
                }
                assert!(win.inner.state.borrow().active_press.is_none());
            }
        });
    }

    /// Ba khung cạnh nhau như các cụm trên thanh: món `order[i]` rộng `40 + 20 * mã`, cách nhau 10.
    fn row_of(order: &[u64]) -> Vec<Frame<Row>> {
        let mut x = 0.0;
        let frame = |&id: &u64| {
            let w = 40.0 + 20.0 * id as f32;
            let button = Node::new(Kind::Space).size(w - 10.0, 30.0).button("nút", Row::Click(id));
            let content = row([button]).size(w, 30.0).on(Gesture::Right, Row::Menu(id)).sort(id, Some(Row::Sort));
            let rect = RectF { x, y: 0.0, w, h: 30.0 };
            x += w + 10.0;
            Frame { id: Key::at("cụm", id), rect, ..at_origin(content, w, 30.0) }
        };
        order.iter().map(frame).collect()
    }

    #[test]
    fn a_dragged_frame_follows_the_pointer_and_reports_its_neighbours() {
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        // 1 ở 0..60, 2 ở 70..150, 3 ở 160..260.
        win.set(row_of(&[1, 2, 3]));
        let sort = |s| [Input::Do(Row::Sort(1, s))];
        let x_of = |id: u64| {
            let st = win.inner.state.borrow();
            st.frames.iter().find(|f| f.id == Key::at("cụm", id)).unwrap().pos_track.target.x
        };

        // Nhích chưa tới 6 px vẫn là bấm.
        win.inner.handle_lbutton_down(20, 15);
        assert_eq!(win.inner.handle_mouse_move(24, 15), []);
        assert_eq!(win.inner.handle_lbutton_up(24, 15), [Input::Do(Row::Click(1))]);

        // Kéo quá 6 px: khung đi theo chuột, chưa qua giữa món bên cạnh thì chưa báo gì thêm.
        win.inner.handle_lbutton_down(20, 15);
        assert_eq!(win.inner.handle_mouse_move(40, 15), sort(Sorted::Start));
        assert_eq!(x_of(1), 20.0);
        assert_eq!(win.inner.handle_mouse_move(80, 15), sort(Sorted::Near(2, false)));
        assert_eq!(win.inner.handle_mouse_move(115, 15), sort(Sorted::Near(2, true)));
        // Bên ngoài xếp lại hàng: món kia dạt đi, món đang cầm vẫn dưới chuột.
        win.set(row_of(&[2, 1, 3]));
        assert_eq!((x_of(2), x_of(1), x_of(3)), (0.0, 95.0, 160.0));
        assert_eq!(win.inner.handle_mouse_move(116, 15), [], "đang ở đúng chỗ trống của nó");
        // Thả ra thì trượt về chỗ đó.
        assert_eq!(win.inner.handle_lbutton_up(116, 15), sort(Sorted::Drop));
        assert_eq!(x_of(1), 90.0);

        // Kéo xuống khỏi hàng, rồi đưa về; bấm phải là thôi.
        win.inner.handle_lbutton_down(100, 15);
        assert_eq!(win.inner.handle_mouse_move(100, 120), [Sorted::Start, Sorted::Away].map(|s| Input::Do(Row::Sort(1, s))));
        assert_eq!(win.inner.handle_mouse_move(100, 130), []);
        assert_eq!(win.inner.handle_mouse_move(165, 15), sort(Sorted::Near(3, false)));
        assert_eq!(win.inner.handle_button_action(165, 15, Gesture::Right), sort(Sorted::Cancel));
        assert_eq!(win.inner.handle_lbutton_up(165, 15), []);
        assert_eq!(x_of(1), 90.0);

        // Bấm phải lên nút con mở menu của cả cụm.
        assert_eq!(win.inner.handle_button_action(20, 15, Gesture::Right), [Input::Do(Row::Menu(2))]);
    }

    #[test]
    fn the_nearest_place_in_a_grid_is_found_by_row_then_by_column() {
        // Hai ô nửa hàng, một ô trọn hàng, rồi hai ô nửa hàng nữa.
        let r = |x, y, w| RectF { x, y, w, h: 60.0 };
        let marks =
            [(1, r(0.0, 0.0, 200.0)), (2, r(210.0, 0.0, 200.0)), (3, r(0.0, 70.0, 410.0)), (4, r(0.0, 140.0, 200.0)), (5, r(210.0, 140.0, 200.0))];
        let near = |x, y| nearest(&marks, x, y, true, SORT_AWAY, false);
        assert_eq!(near(50.0, 30.0), Some(Sorted::Near(1, false)));
        assert_eq!(near(150.0, 30.0), Some(Sorted::Near(1, true)));
        assert_eq!(near(400.0, 30.0), Some(Sorted::Near(2, true)));
        assert_eq!(near(400.0, 80.0), Some(Sorted::Near(3, false)), "nửa trên của ô trọn hàng");
        assert_eq!(near(20.0, 120.0), Some(Sorted::Near(3, true)), "nửa dưới của ô trọn hàng");
        assert_eq!(near(230.0, 190.0), Some(Sorted::Near(5, false)));
        assert_eq!(near(100.0, 260.0), Some(Sorted::Near(4, false)), "vừa ra khỏi lưới thì vẫn là hàng cuối");
        assert_eq!(near(100.0, 270.0), Some(Sorted::Away));
        assert_eq!(near(480.0, 100.0), Some(Sorted::Away));
        assert_eq!(nearest(&marks[..1], 150.0, 10.0, true, SORT_AWAY, false), Some(Sorted::Near(1, true)));
        assert_eq!(nearest(&[], 0.0, 0.0, true, SORT_AWAY, false), None);
    }

    #[test]
    fn a_dragged_node_inside_a_frame_uses_a_ghost() {
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let chip = |id: u64| Node::new(Kind::Space).size(40.0, 40.0).bg(OK).sort(id, Some(Row::Sort));
        let fixed = Node::new(Kind::Space).size(40.0, 40.0).sort(9, None);
        win.set(vec![at_origin(row([chip(1), chip(2), fixed]), 120.0, 40.0)]);
        win.inner.handle_lbutton_down(10, 10);
        let sort = |s| Input::Do(Row::Sort(1, s));
        assert_eq!(win.inner.handle_mouse_move(90, 10), [sort(Sorted::Start), sort(Sorted::Near(9, false))]);
        assert!(win.inner.state.borrow().ghost.is_some());
        assert_eq!(win.inner.handle_lbutton_up(90, 10), [sort(Sorted::Drop)]);
        assert!(win.inner.state.borrow().ghost.is_none());
        // Món đứng yên thì không kéo được.
        win.inner.handle_lbutton_down(90, 10);
        assert_eq!(win.inner.handle_mouse_move(10, 10), []);
    }

    #[test]
    fn sort_source_item_can_be_dragged_but_is_ignored_as_a_landmark() {
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let mark = |id: u64| {
            Node::new(Kind::Space).size(40.0, 40.0).bg(OK).sort_in(2, id, Some(Row::Sort)).sort_away(20.0)
        };
        let src = |id: u64| {
            Node::new(Kind::Space)
                .size(40.0, 40.0)
                .bg(WARN)
                .sort_in(2, id, Some(Row::Sort))
                .sort_source()
                .sort_away(20.0)
        };
        // Trái: 2 mốc [0..40], [40..80]; cách 40 px; phải: 1 nguồn [120..160].
        let layout_row = row([mark(1), mark(2), Node::new(Kind::Space).size(40.0, 40.0), src(9)]);
        win.set(vec![at_origin(layout_row, 160.0, 40.0)]);
        let sort = |id, s| Input::Do(Row::Sort(id, s));

        // Kéo nguồn 9 từ phải (140, 20) sang giữa mốc 1..2 (30, 20) -> Start, Away (ở ngoài), rồi Near(1, true).
        win.inner.handle_lbutton_down(140, 20);
        assert_eq!(win.inner.handle_mouse_move(130, 20), [sort(9, Sorted::Start), sort(9, Sorted::Away)]);
        assert_eq!(win.inner.handle_mouse_move(30, 20), [sort(9, Sorted::Near(1, true))]);
        assert_eq!(win.inner.handle_lbutton_up(30, 20), [sort(9, Sorted::Drop)]);

        // Kéo mốc 1 sang nằm ngay trên nguồn 9 (140, 20): nguồn không làm mốc nên báo Away, không phải Near(9, _).
        win.inner.handle_lbutton_down(20, 20);
        assert_eq!(win.inner.handle_mouse_move(140, 20), [sort(1, Sorted::Start), sort(1, Sorted::Away)]);
        assert_eq!(win.inner.handle_lbutton_up(140, 20), [sort(1, Sorted::Drop)]);
    }

    #[test]
    fn dragging_near_scroll_edges_auto_scrolls_faster_closer_to_edge_and_stops_when_leaving() {
        let vp = RectF { x: 0.0, y: 0.0, w: 120.0, h: 160.0 };
        // Giữa khung: không cuộn.
        assert_eq!(edge_scroll_delta(vp, 60.0, 80.0, 50.0, 200.0), 0.0);
        // Ngoài khung theo chiều ngang: không cuộn.
        assert_eq!(edge_scroll_delta(vp, 140.0, 150.0, 50.0, 200.0), 0.0);
        // Sát mép dưới cuộn nhanh hơn xa mép dưới.
        let slow_dn = edge_scroll_delta(vp, 60.0, 130.0, 0.0, 200.0);
        let fast_dn = edge_scroll_delta(vp, 60.0, 158.0, 0.0, 200.0);
        assert!(slow_dn > 0.0 && fast_dn > slow_dn, "slow={slow_dn} fast={fast_dn}");
        // Đã chạm đáy thì dừng.
        assert_eq!(edge_scroll_delta(vp, 60.0, 158.0, 200.0, 200.0), 0.0);
        // Sát mép trên cuộn lên nhanh hơn xa mép trên, chạm đỉnh thì dừng.
        let slow_up = edge_scroll_delta(vp, 60.0, 30.0, 100.0, 200.0);
        let fast_up = edge_scroll_delta(vp, 60.0, 2.0, 100.0, 200.0);
        assert!(slow_up < 0.0 && fast_up < slow_up, "slow={slow_up} fast={fast_up}");
        assert_eq!(edge_scroll_delta(vp, 60.0, 2.0, 0.0, 200.0), 0.0);

        // Kiểm tra trên Win thật: 10 ô cao 40 px trong khung cuộn cao 160 px.
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let sk = Key::of("sort-scroll-list");
        let items: Vec<Node<Row>> = (1..=10)
            .map(|id| {
                Node::new(Kind::Space)
                    .size(120.0, 40.0)
                    .bg(OK)
                    .sort_in(2, id, Some(Row::Sort))
                    .key(Key::at("tile", id), Motion::Slide)
            })
            .collect();
        let list = col(items).size(120.0, 160.0).scroll().key(sk, Motion::Slide);
        win.set(vec![at_origin(list, 120.0, 160.0)]);
        assert!(!win.inner.state.borrow().sort_scroll_timer);

        // Kéo ô 1 xuống sát mép dưới (y = 152, cách đáy 8 px < 36 px) -> bật đồng hồ tự cuộn.
        win.inner.handle_lbutton_down(60, 20);
        win.inner.handle_mouse_move(60, 152);
        assert!(win.inner.state.borrow().sort_scroll_timer, "phải bật đồng hồ khi kéo sát mép dưới");

        // Chuột đứng yên, mỗi nhịp tự cuộn thêm và bắt được ô mới trượt vào tầm nhìn.
        let mut saw_lower = false;
        for _ in 0..20 {
            let events = win.inner.tick_sort_scroll();
            if events.iter().any(|e| matches!(e, Input::Do(Row::Sort(1, Sorted::Near(id, _))) if *id >= 5)) {
                saw_lower = true;
            }
        }
        let after_down = win.inner.state.borrow().scrolls.get(&sk).copied().unwrap_or(0.0);
        assert!(after_down > 100.0, "phải tự cuộn xuống khi giữ chuột ở mép dưới: {after_down}");
        assert!(saw_lower, "tự cuộn phải cập nhật vị trí mốc mới vào khung nhìn");

        // Rời mép vào giữa khung (y = 80) -> đồng hồ tắt ngay.
        win.inner.handle_mouse_move(60, 80);
        assert!(!win.inner.state.borrow().sort_scroll_timer, "rời mép thì phải tắt đồng hồ");

        // Đưa lên sát mép trên (y = 8) -> bật đồng hồ và cuộn ngược lên.
        win.inner.handle_mouse_move(60, 8);
        assert!(win.inner.state.borrow().sort_scroll_timer);
        for _ in 0..10 {
            win.inner.tick_sort_scroll();
        }
        let after_up = win.inner.state.borrow().scrolls.get(&sk).copied().unwrap_or(0.0);
        assert!(after_up < after_down, "phải tự cuộn lên: {after_up} < {after_down}");

        // Thả tay -> đồng hồ tắt.
        win.inner.handle_lbutton_up(60, 8);
        assert!(!win.inner.state.borrow().sort_scroll_timer);
    }

    #[test]
    fn fast_click_opens_pressed_app_even_if_row_shifts_before_release() {
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let app_row = |ids: &[u64], widths: &[f32]| {
            let cells: Vec<_> = ids
                .iter()
                .zip(widths)
                .map(|(&id, &w)| {
                    Node::new(Kind::Space)
                        .size(w, 34.0)
                        .key(Key::at("app", id), Motion::Slide)
                        .button("app", Row::Click(id))
                })
                .collect();
            let total: f32 = widths.iter().sum();
            vec![at_origin(row(cells), total, 34.0)]
        };

        // 1. Nhấn trên app 2 (x = 31..62), rồi một app mới (99) mở vào trước đẩy app 2 sang 62..93.
        win.set(app_row(&[1, 2, 3], &[31.0, 31.0, 31.0]));
        win.inner.handle_lbutton_down(45, 17);
        win.set(app_row(&[99, 1, 2, 3], &[31.0, 31.0, 31.0, 31.0]));
        assert_eq!(win.inner.handle_lbutton_up(45, 17), [Input::Do(Row::Click(2))]);

        // 2. Nhấn trên app 2, rồi phóng to làm các ô dịch chỗ trước khi thả.
        win.set(app_row(&[1, 2, 3], &[31.0, 31.0, 31.0]));
        win.inner.handle_lbutton_down(45, 17);
        win.set(app_row(&[1, 2, 3], &[42.0, 48.0, 42.0]));
        assert_eq!(win.inner.handle_lbutton_up(45, 17), [Input::Do(Row::Click(2))]);

        // 3. Kéo chuột ra xa hẳn nút thường rồi thả thì vẫn huỷ bấm.
        win.set(app_row(&[1, 2, 3], &[31.0, 31.0, 31.0]));
        win.inner.handle_lbutton_down(15, 17);
        assert_eq!(win.inner.handle_lbutton_up(85, 17), []);
    }

    #[test]
    fn dragging_on_a_compact_bar_never_moves_the_window() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: A fresh test thread, never switching the input desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneTestCompact"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<Row> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(-1920, 0, 1.25);
        win.compact_overlay(true);
        win.drag_room(320.0);
        let chip = |id: u64, x: f32| {
            let content = Node::new(Kind::Space).size(60.0, 30.0).bg(OK).sort(id, Some(Row::Sort));
            Frame { id: Key::at("chip", id), rect: RectF { x, y: 826.0, w: 60.0, h: 30.0 }, ..at_origin(content, 60.0, 30.0) }
        };
        win.set(vec![chip(1, 8.0), chip(2, 80.0)]);
        win.visible(true);
        let start = win.inner.state.borrow().hwnd_rect;
        let client = |x: i32, y: i32| (x * 5 / 4 - 1920 - start.left, y * 5 / 4 - start.top);
        let (x, y) = client(30, 840);
        win.inner.handle_lbutton_down(x, y);
        for i in 1..=80 {
            let (x, y) = client(30 - i, 840 - i * 9);
            win.inner.handle_mouse_move(x, y);
            let st = win.inner.state.borrow();
            assert_eq!((st.hwnd_rect.left, st.hwnd_rect.top), (start.left, start.top));
            let held = st.frames.iter().find_map(|f| f.held).unwrap();
            assert!((lifted_rect(held).y * 1.25) as i32 >= start.top, "món đang kéo không bị cắt");
        }
        win.inner.handle_lbutton_up(0, 0);
        assert_eq!(win.inner.state.borrow().hwnd_rect.top, start.top);
    }

    #[test]
    fn bar_and_pill_share_sort_targets_in_both_directions() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Both overlays belong to this test thread's private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PilunePillSort"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let bar = Win::new(&ui, false, |_| {}).unwrap();
        let pill = Win::new(&ui, false, |_| {}).unwrap();
        for (win, x, id) in [(&bar, 80., 1), (&pill, 10., 2)] {
            win.origin(-1920, -400, 1.5);
            let content = row([]).size(60., 40.).bg(OK).sort(id, Some(Row::Sort));
            win.set(vec![Frame { rect: RectF { x, y: 200., w: 60., h: 40. }, ..at_origin(content, 60., 40.) }]);
            win.visible(true);
        }
        pill.share_sort_row(&bar, true);
        for (source, start, end, id, target, after) in [(&pill, 60, 190, 2, 1, true), (&bar, 165, 30, 1, 2, false)] {
            source.inner.handle_lbutton_down(start, 330);
            let events = source.inner.handle_mouse_move(end, 330);
            assert!(events.contains(&Input::Do(Row::Sort(id, Sorted::Near(target, after)))), "{events:?}");
            assert!(source.inner.handle_lbutton_up(end, 330).contains(&Input::Do(Row::Sort(id, Sorted::Drop))));
        }
    }

    #[test]
    fn dock_custom_sort_crosses_windows_and_uses_release_position() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: This thread creates both overlays on a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneDockSort"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        for below in [false, true] {
            let bar = Win::new(&ui, false, |_| {}).unwrap();
            let pop = Win::new(&ui, true, |_| {}).unwrap();
            let chip = |id| row([]).size(40., 40.).bg(OK).sort_in(1, id, Some(Row::Sort));
            let (by, py) = if below { (200., 100.) } else { (0., 100.) };
            for (win, y, content) in [
                (&bar, by, row([chip(1), chip(2)])),
                (&pop, py, row([chip(3).sort_source()])),
            ] {
                win.origin(-1920, -400, 1.5);
                win.set(vec![Frame { rect: RectF { x: 0., y, w: 80., h: 40. }, ..at_origin(content, 80., 40.) }]);
                win.visible(true);
            }
            bar.link_sort(&pop, 1, |id, target, after, _, count| {
                assert_eq!(count, 2);
                Row::Sort(id, Sorted::Near(target, after))
            });
            let y = |v: f32| ((v + 20.) * 1.5) as i32;
            pop.inner.handle_lbutton_down(20, y(py));
            pop.inner.handle_mouse_move(30, y(by));
            assert!(pop.inner.state.borrow().ghost.is_some());
            assert_eq!(pop.inner.handle_lbutton_up(108, y(by)), [Input::Do(Row::Sort(3, Sorted::Near(2, true)))]);
            assert!(pop.inner.state.borrow().ghost.is_none());
            bar.inner.handle_lbutton_down(20, y(by));
            bar.inner.handle_mouse_move(30, y(py));
            assert_eq!(bar.inner.handle_lbutton_up(30, y(py)), [Input::Do(Row::Sort(1, Sorted::Near(3, false)))]);
            bar.inner.handle_lbutton_down(20, y(by));
            bar.inner.handle_mouse_move(30, y(py));
            assert_eq!(pop.inner.handle_key_down_inner(VK_ESCAPE.0, false, false), [Input::Do(Row::Sort(1, Sorted::Cancel))]);
            assert!(bar.inner.state.borrow().ghost.is_none());
            assert!(bar.inner.handle_lbutton_up(30, y(py)).is_empty());
            bar.unlink_sort();
            bar.inner.handle_lbutton_down(20, y(by));
            bar.inner.handle_mouse_move(35, y(by));
            assert_eq!(bar.inner.handle_lbutton_up(108, y(by)), [
                Input::Do(Row::Sort(1, Sorted::Near(2, true))), Input::Do(Row::Sort(1, Sorted::Drop)),
            ]);
        }
    }

    #[test]
    fn sort_groups_isolate_app_icons_from_clusters() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Ev {
            Click(u64),
            ClusterSort(u64, Sorted),
            AppSort(u64, Sorted),
        }
        let ui = Ui::new().unwrap();
        let win: Win<Ev> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);

        let logo = Node::new(Kind::Space).size(31.0, 34.0).button("start", Ev::Click(0));
        let app_node = |id: u64| {
            Node::new(Kind::Space)
                .size(31.0, 34.0)
                .bg(OK)
                .key(Key::at("app", id), Motion::Slide)
                .button("app", Ev::Click(id))
                .sort_in(1, id, Some(Ev::AppSort))
        };
        // Cụm app ở x = 0..105 (lề 6 + logo 31 + app1 31 + app2 31 + lề 6), cụm khác ở x = 120..180.
        let apps_cluster = row([logo, app_node(1), app_node(2)])
            .pad(6.0, 0.0, 6.0, 0.0)
            .size(105.0, 34.0)
            .sort(100, Some(Ev::ClusterSort));
        let other_cluster = Node::new(Kind::Space)
            .size(60.0, 34.0)
            .sort(200, Some(Ev::ClusterSort));
        win.set(vec![
            Frame { id: Key::of("apps"), rect: RectF { x: 0.0, y: 0.0, w: 105.0, h: 34.0 }, ..at_origin(apps_cluster, 105.0, 34.0) },
            Frame { id: Key::of("other"), rect: RectF { x: 120.0, y: 0.0, w: 60.0, h: 34.0 }, ..at_origin(other_cluster, 60.0, 34.0) },
        ]);

        // Kéo từ logo Windows (x=20) kéo cả cụm trong nhóm 0, nhường chỗ với cụm 200.
        win.inner.handle_lbutton_down(20, 17);
        assert_eq!(
            win.inner.handle_mouse_move(140, 17),
            [Input::Do(Ev::ClusterSort(100, Sorted::Start)), Input::Do(Ev::ClusterSort(100, Sorted::Near(200, false)))]
        );
        assert_eq!(win.inner.handle_lbutton_up(140, 17), [Input::Do(Ev::ClusterSort(100, Sorted::Drop))]);

        // Kéo từ icon app 1 (x=50) chỉ kéo trong nhóm 1: tới app 2 (x=88) báo Near(2, true), không đụng cụm 200.
        win.inner.handle_lbutton_down(50, 17);
        assert_eq!(
            win.inner.handle_mouse_move(88, 17),
            [Input::Do(Ev::AppSort(1, Sorted::Start)), Input::Do(Ev::AppSort(1, Sorted::Near(2, true)))]
        );
        // Kéo xa ngang ra khỏi hàng app (x = 180, cách mép app 2 > 64 px) báo Away.
        assert_eq!(win.inner.handle_mouse_move(180, 17), [Input::Do(Ev::AppSort(1, Sorted::Away))]);
        // Bấm chuột phải huỷ kéo.
        assert_eq!(win.inner.handle_button_action(180, 17, Gesture::Right), [Input::Do(Ev::AppSort(1, Sorted::Cancel))]);
        assert_eq!(win.inner.handle_lbutton_up(180, 17), []);
    }

    #[test]
    fn sort_nest_reports_over_on_center_near_on_edges_and_sort_away_tightens_exit() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Ev {
            Sort(u64, Sorted),
        }
        let ui = Ui::new().unwrap();
        let win: Win<Ev> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);

        // Hai ô app rộng 31 px cạnh nhau (0..31 và 31..62), cho phép gộp nhóm (`sort_nest`).
        let cell = |id: u64| {
            Node::new(Kind::Space)
                .size(31.0, 34.0)
                .bg(OK)
                .key(Key::at("app", id), Motion::Slide)
                .sort_in(1, id, Some(Ev::Sort))
                .sort_nest()
        };
        win.set(vec![at_origin(row([cell(1), cell(2)]), 62.0, 34.0)]);

        // Kéo app 1 tới giữa app 2 (x = 46, nằm trong 31 + 25%..75% = 38.75..54.25) -> Over(2).
        win.inner.handle_lbutton_down(15, 17);
        assert_eq!(
            win.inner.handle_mouse_move(46, 17),
            [Input::Do(Ev::Sort(1, Sorted::Start)), Input::Do(Ev::Sort(1, Sorted::Over(2)))]
        );
        // Rời giữa về lại ô của chính app 1 (x = 15) -> phải thoát Over bằng Near(2, false).
        assert_eq!(win.inner.handle_mouse_move(15, 17), [Input::Do(Ev::Sort(1, Sorted::Near(2, false)))]);
        // Kéo lại vào giữa -> Over(2), rồi kéo qua mép phải (x = 58 > 54.25) -> Near(2, true).
        assert_eq!(win.inner.handle_mouse_move(46, 17), [Input::Do(Ev::Sort(1, Sorted::Over(2)))]);
        assert_eq!(win.inner.handle_mouse_move(58, 17), [Input::Do(Ev::Sort(1, Sorted::Near(2, true)))]);
        assert_eq!(win.inner.handle_lbutton_up(58, 17), [Input::Do(Ev::Sort(1, Sorted::Drop))]);

        // Hàng nhóm nhỏ với ngưỡng rời `sort_away(20.0)`: kéo lên 25 px (trên đỉnh 34 px -> off_y = 25) báo Away.
        let group_cell = |id: u64| {
            Node::new(Kind::Space)
                .size(36.0, 36.0)
                .bg(OK)
                .key(Key::at("gapp", id), Motion::Slide)
                .sort_in(3, id, Some(Ev::Sort))
                .sort_away(20.0)
        };
        win.set(vec![Frame {
            id: Key::of("group"),
            rect: RectF { x: 0.0, y: 60.0, w: 72.0, h: 36.0 },
            ..at_origin(row([group_cell(1), group_cell(2)]), 72.0, 36.0)
        }]);
        win.inner.handle_lbutton_down(18, 78);
        assert_eq!(
            win.inner.handle_mouse_move(18, 35),
            [Input::Do(Ev::Sort(1, Sorted::Start)), Input::Do(Ev::Sort(1, Sorted::Away))]
        );
        assert_eq!(win.inner.handle_lbutton_up(18, 35), [Input::Do(Ev::Sort(1, Sorted::Drop))]);
    }

    #[test]
    fn vietnamese_input_typing_and_enter_submit() {
        let ui = Ui::new().unwrap();
        let win: Win<String> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let inp = Node::new(Kind::Input {
            hint: "Thêm việc...".into(),
            style: TextStyle::new(14.0, 500),
            make: |s| s,
            live: None,
        secret: false,
        })
        .size(240.0, 32.0)
        .pad(8.0, 4.0, 8.0, 4.0);
        win.set(vec![Frame {
            id: Key::of("todo"),
            rect: RectF { x: 0.0, y: 0.0, w: 240.0, h: 32.0 },
            radius: [10.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: inp,
            enter: None,
            leave: None,
        }]);
        {
            let mut st = win.inner.state.borrow_mut();
            win.inner.autofocus_input(&mut st);
        }
        // Gõ "Tiếng Việt" theo từng mã UTF-16 (tương tự UniKey gửi WM_CHAR + VK_BACK).
        for ch in "Tiếngx".encode_utf16() {
            win.inner.handle_char(ch);
        }
        assert!(win.inner.handle_key_down(VK_BACK.0).is_empty());
        for ch in " Việt".encode_utf16() {
            win.inner.handle_char(ch);
        }
        let submitted = win.inner.handle_key_down(VK_RETURN.0);
        assert_eq!(submitted, vec![Input::Do("Tiếng Việt".to_string())]);
        assert_eq!(win.inner.handle_key_down(VK_ESCAPE.0), vec![Input::Escape]);
    }

    #[test]
    fn typed_text_survives_a_new_frame() {
        let ui = Ui::new().unwrap();
        let win: Win<String> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        // Ô gõ không có khoá, và một dòng chữ khác đổi trong lúc đang gõ.
        let frame = |clock: &str| Frame {
            id: Key::of("todo"),
            rect: RectF { x: 0.0, y: 0.0, w: 240.0, h: 60.0 },
            radius: [10.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: col([
                text(clock, 12.0, 500),
                Node::new(Kind::Input { hint: "Thêm việc...".into(), style: TextStyle::new(14.0, 500), make: |s| s, live: None, secret: false })
                    .size(240.0, 32.0),
            ]),
            enter: None,
            leave: None,
        };
        win.set(vec![frame("19:30")]);
        win.inner.autofocus_input(&mut win.inner.state.borrow_mut());
        for ch in "abc".encode_utf16() {
            win.inner.handle_char(ch);
        }
        win.set(vec![frame("19:31")]);
        assert_eq!(win.inner.handle_key_down(VK_RETURN.0), vec![Input::Do("abc".to_string())]);
    }

    #[test]
    fn clicking_input_in_hover_window_requests_keys() {
        let ui = Ui::new().unwrap();
        let win: Win<String> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let inp = Node::new(Kind::Input {
            hint: "Thêm...".into(),
            style: TextStyle::new(14.0, 500),
            make: |s| s,
            live: None,
            secret: false,
        })
        .size(240.0, 36.0);
        win.set(vec![at_origin(inp, 240.0, 36.0)]);
        assert_eq!(win.inner.handle_lbutton_down(40, 18), vec![Input::WantKeys]);
        assert!(win.inner.state.borrow().input_state.is_some());

        // Khi đã được cấp quyền gõ thì không gửi lại `WantKeys`.
        win.takes_keys(true);
        assert_eq!(win.inner.handle_lbutton_down(40, 18), vec![]);
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Say {
        Typed(String),
        Nav(Nav),
        Enter(String),
    }

    fn search(value: &str, turn: u32, nav: fn(Nav) -> Option<Say>) -> Node<Say> {
        Node::new(Kind::Input {
            hint: "Tìm".into(),
            style: TextStyle::new(20.0, 500),
            make: Say::Enter,
            live: Some(Live { value: value.into(), turn, typed: Say::Typed, nav }),
        secret: false,
        })
        .size(240.0, 32.0)
        .key(Key::of("search"), Motion::Slide)
    }

    fn at_origin<A>(content: Node<A>, w: f32, h: f32) -> Frame<A> {
        Frame {
            id: Key::of("start"),
            rect: RectF { x: 0.0, y: 0.0, w, h },
            radius: [10.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content,
            enter: None,
            leave: None,
        }
    }

    #[test]
    fn wave_changes_only_live_heights_and_keeps_diff_in_sync() {
        use crate::painter::PAINTS;
        let ui = Ui::new().unwrap();
        let win = Win::<()>::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.25);
        let key = Key::of("start");
        let bars = |step: usize| -> [(Key, f32); 4] {
            std::array::from_fn(|i| (Key::at("wave", i), (2 + (step + i) % 13) as f32))
        };
        let make = |step| {
            let row = row(bars(step).map(|(k, h)| Node::new(Kind::Space)
                .size(2.5, h).bg(OK).radius(2.).key(k, Motion::Jump)))
                .gap(2.5).h(Len::Px(14.)).align(Align::Center);
            at_origin(row, 20., 14.)
        };
        assert!(!win.centered_heights(key, &bars(0)));
        win.set(vec![make(0)]);
        PAINTS.set(0);
        for step in 1..=600 {
            assert!(win.centered_heights(key, &bars(step)));
        }
        assert_eq!(PAINTS.get(), 0);
        let target = make(600);
        let laid = layout(ui.ink(), &target.content, 20., 14.);
        let st = win.inner.state.borrow();
        for (k, _) in bars(600) {
            let (_, rect) = st.frames[0].view.place_of(k).unwrap();
            let expected = layer::extract(key, &target.content, &laid);
            assert_eq!(rect, expected.layers.iter().find(|s| s.key == k).unwrap().rect);
        }
        drop(st);
        ui.reduced_motion(true);
        assert!(!win.centered_heights(key, &bars(601)));
    }

    #[test]
    fn swipe_cancelled_when_monitor_moves_or_escape_during_glide() {
        let ui = Ui::new().unwrap();
        let mut switched = Vec::new();
        for moved in [true, false] {
            let win = Win::new(&ui, false, |_| {}).unwrap();
            win.set(vec![at_origin(row([]), 400., 100.)]);
            win.paging(0, 2, |n| n);
            let w = &win.inner;
            w.handle_lbutton_down(300, 40);
            assert_eq!(w.handle_mouse_move(95, 40), [Input::PreparePage(1)]);
            win.prepare_page(1, || at_origin(row([]), 400., 200.)).unwrap();
            if moved {
                win.origin(800, 0, 1.);
            }
            w.handle_lbutton_up(95, 40);
            if !moved {
                w.handle_key_down_inner(VK_ESCAPE.0, false, false);
            }
            let events = w.tick_page(Instant::now() + Duration::from_secs(1));
            switched.push(events.contains(&Input::Do(1)));
        }
        assert_eq!(switched, [false, false]);
    }

    #[test]
    fn drag_out_passes_the_pressed_item_once_and_preserves_a_short_click() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let node = row([]).size(400., 100.).button("Copy", 1).carry(42).on(Gesture::DragOut, 2);
        win.origin(0, 0, 2.);
        win.set(vec![at_origin(node, 400., 100.)]);
        let w = &win.inner;
        w.handle_lbutton_down(100, 40);
        assert!(w.handle_mouse_move(110, 40).is_empty());
        assert_eq!(w.handle_lbutton_up(110, 40), [Input::Do(1)]);
        w.handle_lbutton_down(100, 40);
        assert_eq!(w.handle_mouse_move(120, 40), [Input::Do(2)]);
        assert!(w.handle_mouse_move(150, 40).is_empty());
        assert!(w.handle_lbutton_up(150, 40).is_empty());
    }

    #[test]
    fn drag_does_not_transfer_to_replacement_slider() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let frame = |id| at_origin(row([]).size(400., 100.).drag(id, 0., |slot, _| slot), 400., 100.);
        win.set(vec![frame(42)]);
        win.paging(0, 2, |n| n as u64);
        let w = &win.inner;
        assert_eq!(w.handle_lbutton_down(100, 40), [Input::Do(42)]);
        win.set(vec![frame(42)]);
        assert_eq!(w.handle_mouse_move(130, 40), [Input::Do(42)]);
        win.set(vec![frame(43)]);
        assert!(w.handle_mouse_move(150, 40).is_empty());
        assert!(w.handle_lbutton_up(150, 40).is_empty());
    }

    #[test]
    fn hover_details_are_immediate_and_local_to_the_overlay() {
        let ui = Ui::new().unwrap();
        let win = Win::<usize>::new(&ui, false, |_| {}).unwrap();
        let cell = row([]).size(11., 11.).hover(WHITE).instant_tip("Ngày mẫu");
        win.set(vec![at_origin(row([cell]).pad(40., 20., 0., 0.), 300., 100.)]);
        let w = &win.inner;
        assert!(w.handle_mouse_move(45, 25).is_empty());
        assert!(w.state.borrow().tip_pending.is_none());
        assert!(w.state.borrow().tip_overlay.is_some());
        assert!(w.handle_mouse_move(45, 32).is_empty());
        assert!(w.state.borrow().tip_overlay.is_none());
    }

    #[test]
    fn wheel_turn_passes_the_destination_and_stops_exactly() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the test thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneWheelBounce"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        ui.reduced_motion(false);
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let w = &win.inner;
        let frame = || at_origin(row([]).size(400., 100.), 400., 100.);
        win.set(vec![frame()]);
        win.paging(0, 2, |n| n);
        assert_eq!(w.handle_wheel(50, 50, -120), [Input::PreparePage(1)]);
        win.prepare_page(1, frame).unwrap();
        let now = Instant::now();
        assert!(w.tick_page(now + Duration::from_millis(260)).is_empty());
        assert!(w.state.borrow().pages.as_ref().unwrap().dx < -400.);
        assert_eq!(w.tick_page(now + Duration::from_secs(1)), [Input::Do(1)]);
        assert!(!w.state.borrow().pages.as_ref().unwrap().busy());
        assert_eq!(w.state.borrow().pages.as_ref().unwrap().dx, 0.);
        assert!(w.tick_page(now + Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn wheel_pages_reverse_bounce_and_respect_scroll_owner() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let w = &win.inner;
        let frame = || at_origin(row([]).size(400., 100.), 400., 100.);
        win.set(vec![frame()]);
        win.paging(0, 3, |n| n);
        let end = || w.tick_page(Instant::now() + Duration::from_secs(1));
        assert!(w.handle_wheel(50, 50, 120).is_empty());
        assert_eq!(end(), [Input::Do(0)]);
        assert_eq!(w.handle_wheel(50, 50, -120), [Input::PreparePage(1)]);
        win.prepare_page(1, frame).unwrap();
        assert!(w.tick_page(Instant::now() + Duration::from_millis(60)).is_empty());
        assert!(w.page_wheel(-120, false).is_empty());
        assert_eq!(end(), [Input::Do(0)]);
        assert_eq!(w.page_wheel(30, false), []);
        assert_eq!(w.page_wheel(30, false), [Input::PreparePage(1)]);
        win.prepare_page(1, frame).unwrap();
        assert_eq!(end(), [Input::Do(1)]);
        for _ in 0..5 { assert!(w.page_wheel(30, false).is_empty()); }
        assert_eq!(w.page_wheel(120, false), [Input::PreparePage(2)]);
        win.prepare_page(2, frame).unwrap();
        assert_eq!(end(), [Input::Do(2)]);
        assert!(w.page_wheel(120, false).is_empty());
        assert_eq!(end(), [Input::Do(2)]);
        win.paging_motion(1, 3, |n| n, false);
        assert_eq!(w.handle_wheel(50, 50, 120), [Input::Do(0)]);
        let list = col([space().size(300., 200.)]).size(300., 100.).scroll().key(Key(88), Motion::Jump);
        win.set(vec![at_origin(list, 400., 100.)]);
        for _ in 0..5 { assert!(w.handle_wheel(50, 50, -120).is_empty()); }
        assert_eq!(w.state.borrow().scrolls.get(&Key(88)), Some(&100.));
        assert!(w.handle_wheel(350, 50, -120).is_empty());
    }

    #[test]
    fn wheel_raises_the_next_page_from_below_but_keys_slide_sideways() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let frame = |h: f32| at_origin(row([]).size(400., h), 400., h);
        win.set(vec![frame(300.)]);
        win.paging(0, 2, |n| n);
        let w = &win.inner;
        let halfway = || {
            assert!(w.tick_page(Instant::now() + Duration::from_millis(40)).is_empty());
            let at = w.state.borrow().frames[0].view.root.Offset().unwrap();
            assert_eq!(w.tick_page(Instant::now() + Duration::from_secs(1)).len(), 1);
            at
        };
        assert_eq!(w.handle_wheel(50, 50, -120), [Input::PreparePage(1)]);
        win.prepare_page(1, || frame(200.)).unwrap();
        let at = halfway();
        assert!(at.x == 0. && at.y < 0., "trang cũ phải đi lên");
        assert_eq!(w.handle_wheel(50, 50, 120), [Input::PreparePage(0)]);
        win.prepare_page(0, || frame(300.)).unwrap();
        let at = halfway();
        assert!(at.x == 0. && at.y > 0., "lăn ngược thì trang cũ đi xuống");
        assert_eq!(w.handle_key_down_inner(VK_RIGHT.0, false, false), [Input::PreparePage(1)]);
        win.prepare_page(1, || frame(200.)).unwrap();
        let at = halfway();
        assert!(at.x < 0. && at.y == 0.);
    }

    #[test]
    fn wheel_control_owns_vertical_scroll_but_horizontal_swipe_changes_page() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let volume = row([]).size(180., 50.).wheel(|n| 100 + n);
        win.set(vec![at_origin(volume, 400., 100.)]);
        win.paging(0, 2, |n| n as i32);
        let w = &win.inner;
        assert_eq!(w.handle_wheel(50, 25, -120), [Input::Do(99)]);
        assert_eq!(w.handle_wheel(50, 25, 120), [Input::Do(101)]);
        w.handle_lbutton_down(60, 25);
        assert_eq!(w.handle_mouse_move(30, 25), [Input::PreparePage(1)]);
        win.prepare_page(1, || at_origin(row([]), 400., 100.)).unwrap();
        w.handle_lbutton_up(-160, 25);
        assert_eq!(w.tick_page(Instant::now() + Duration::from_secs(1)), [Input::Do(1)]);
    }

    #[test]
    fn vertical_pan_locks_direction_and_click_still_seeks() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let content = col([row([]).size(400., 100.).button("Câu", 90)])
            .size(400., 100.).scroll().pan_lines(|n| n);
        win.set(vec![at_origin(content, 400., 100.)]);
        win.paging(1, 2, |n| n as i32);
        let w = &win.inner;
        w.handle_lbutton_down(200, 70);
        assert_eq!(w.handle_lbutton_up(200, 70), [Input::Do(90)]);
        w.handle_lbutton_down(200, 70);
        assert_eq!(w.handle_mouse_move(201, 24), [Input::Do(-1)]);
        assert!(w.handle_lbutton_up(340, 23).is_empty());
        w.handle_lbutton_down(200, 70);
        assert_eq!(w.handle_mouse_move(330, 60), [Input::PreparePage(0)]);
        win.prepare_page(0, || at_origin(row([]), 400., 100.)).unwrap();
        w.handle_lbutton_up(390, 60);
        assert_eq!(w.tick_page(Instant::now() + Duration::from_secs(1)), [Input::Do(0)]);
    }

    #[test]
    fn horizontal_swipe_cancels_click_and_preserves_vertical_tile_sort() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, false, |_| {}).unwrap();
        let content = row([]).size(400., 100.).button("Mở", 10usize)
            .sort_in(2, 42, Some(|_, _| 11));
        win.set(vec![at_origin(content, 400., 100.)]);
        win.paging(0, 3, |n| n);
        let w = &win.inner;
        assert_eq!(w.handle_key_down_inner(VK_RIGHT.0, false, false), [Input::PreparePage(1)]);
        assert_eq!(w.handle_key_down_inner(VK_TAB.0, true, true), [Input::PreparePage(2)]);
        assert_eq!(w.page_wheel(30, false), []);
        assert_eq!(w.page_wheel(35, false), [Input::PreparePage(1)]);
        w.handle_lbutton_down(200, 40);
        assert_eq!(w.handle_mouse_move(193, 40), []);
        assert_eq!(w.handle_lbutton_up(193, 40), [Input::Do(10)]);
        w.handle_lbutton_down(200, 40);
        assert_eq!(w.handle_mouse_move(172, 41), [Input::PreparePage(1)]);
        win.prepare_page(1, || at_origin(row([]), 400., 200.)).unwrap();
        assert!(w.handle_mouse_move(40, 41).is_empty());
        assert_eq!(win.debug_clip_size(Key::of("start")), Some((400., 140.)));
        assert!(w.handle_lbutton_up(40, 41).is_empty());
        assert_eq!(w.tick_page(Instant::now() + Duration::from_secs(1)), [Input::Do(1)]);
        win.paging(1, 3, |n| n);
        win.set(vec![at_origin(row([]).size(400., 100.).sort_in(2, 42, Some(|_, _| 11)), 400., 100.)]);
        w.handle_lbutton_down(200, 40);
        assert!(w.handle_mouse_move(199, 61).contains(&Input::Do(11)));
        w.handle_lbutton_up(199, 61);
    }

    fn search_win(ui: &Rc<Ui>, nav: fn(Nav) -> Option<Say>) -> (Win<Say>, impl Fn(&str, u32) + use<>) {
        let win: Win<Say> = Win::new(ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let inner = Rc::clone(&win.inner);
        let show = move |v: &str, turn: u32| {
            // Dòng kết quả phía dưới đổi theo từng phím.
            let page = col([search(v, turn, nav), text(format!("kết quả {v}"), 14.0, 500)]);
            inner.apply_frames(vec![at_origin(page, 240.0, 80.0)], false)
        };
        show("", 0);
        win.inner.autofocus_input(&mut win.inner.state.borrow_mut());
        (win, show)
    }

    fn typed(s: &str) -> Option<Input<Say>> {
        Some(Input::Do(Say::Typed(s.into())))
    }

    fn text_of(win: &Win<Say>) -> (String, usize) {
        let st = win.inner.state.borrow();
        let i = st.input_state.as_ref().expect("ô tìm phải còn giữ quyền gõ");
        (i.text.clone(), i.caret)
    }

    #[test]
    fn shelf_select_all_is_scoped_to_the_active_view() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let page = text("file", 14., 500).on(Gesture::SelectAll, 42);
        win.inner.apply_frames(vec![at_origin(page, 240., 80.)], false);
        let press = |ctrl| win.inner.handle_key_down_inner(VK_A.0, ctrl, false);
        assert!(press(false).is_empty());
        assert_eq!(press(true), [Input::Do(42)]);
        win.inner.apply_frames(vec![at_origin(text("other", 14., 500), 240., 80.)], false);
        assert!(press(true).is_empty());
    }

    #[test]
    fn shelf_preview_space_preserves_search_spaces() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |_| None);
        let action = Say::Nav(Nav::Space);
        let page = col([search("", 0, |_| None),
            text("file", 14., 500).on(Gesture::DefaultPreview, action.clone())]);
        win.inner.apply_frames(vec![at_origin(page, 240., 80.)], false);
        let space = |ctrl| win.inner.handle_key_down_inner(VK_SPACE.0, ctrl, false);
        assert_eq!(space(false), [Input::Do(action.clone())]);
        assert_eq!(win.inner.handle_char(32), None);
        assert_eq!(win.inner.handle_char(97), typed("a"));
        assert!(space(false).is_empty());
        assert_eq!(win.inner.handle_char(32), typed("a "));
        assert!(space(true).is_empty());
        assert_eq!(win.inner.handle_key_down_inner(VK_F3.0, false, false), [Input::Do(action)]);
        assert_eq!(text_of(&win).0, "a ");
    }

    #[test]
    fn live_input_reports_each_change_once() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |_| None);
        let ch = |c: char| win.inner.handle_char(c as u16);
        assert_eq!(ch('d'), typed("d"));
        // UniKey sửa dấu bằng cách xoá rồi gõ lại.
        assert_eq!(win.inner.handle_key_down(VK_BACK.0), [typed("").unwrap()]);
        assert_eq!(ch('đ'), typed("đ"));
        assert_eq!(win.inner.paste("ồ án\r\n  2 "), typed("đồ án    2"));
        // Không đổi chữ thì không báo.
        for vk in [VK_HOME, VK_LEFT, VK_BACK, VK_END, VK_DELETE] {
            assert_eq!(win.inner.handle_key_down(vk.0), [], "{vk:?}");
        }
        assert_eq!(win.inner.paste(""), None);
        win.inner.state.borrow_mut().input_state.as_mut().unwrap().delete_word();
        assert_eq!(text_of(&win), ("đồ án    ".into(), 9));
        win.inner.state.borrow_mut().input_state.as_mut().unwrap().delete_word();
        assert_eq!(text_of(&win), ("đồ ".into(), 3));
    }

    /// Mỗi bộ gõ tiếng Việt sửa chữ một kiểu, ô gõ phải ra đúng chữ với cả bốn.
    #[test]
    fn every_way_vietnamese_keyboards_fix_a_word() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |_| None);
        let chars = |s: &str| s.encode_utf16().for_each(|u| drop(win.inner.handle_char(u)));
        let key = |vk: VIRTUAL_KEY, ctrl, shift| win.inner.handle_key_down_inner(vk.0, ctrl, shift);
        let told = || win.inner.state.borrow().input_state.as_ref().unwrap().told.clone();
        let clear = || {
            key(VK_A, true, false);
            key(VK_BACK, false, false);
            assert_eq!(text_of(&win), (String::new(), 0));
        };

        // 1. Xoá lùi rồi gõ lại.
        chars("tieng");
        for _ in 0..3 {
            key(VK_BACK, false, false);
        }
        chars("ếng");
        assert_eq!(text_of(&win), ("tiếng".into(), 5));

        // 2. Bôi đen bằng Shift+Trái rồi gõ đè.
        clear();
        chars("vie");
        key(VK_LEFT, false, true);
        chars("ệt");
        assert_eq!(text_of(&win), ("việt".into(), 4));

        // 3. Chép chữ có dấu vào clipboard rồi dán: giữ nguyên từng dấu cách.
        clear();
        chars("ch");
        assert_eq!(win.inner.insert_pasted("ữ "), typed("chữ "));

        // 4. Dấu rời: mỗi lần xoá chỉ mất một dấu, còn chữ báo ra ngoài thì đã ghép.
        clear();
        chars("e\u{302}\u{301}");
        assert_eq!(told(), "ế");
        key(VK_BACK, false, false);
        assert_eq!(told(), "ê");

        // 5. Gửi thẳng mã Unicode.
        clear();
        let raw = |code: usize| win.inner.on_msg(win.hwnd(), WM_UNICHAR, WPARAM(code), LPARAM(0));
        assert_eq!(raw(UNICODE_NOCHAR as usize), Some(LRESULT(1)));
        assert_eq!(raw('đ' as usize), Some(LRESULT(0)));
        assert_eq!(text_of(&win).0, "đ");

        // 6. Bộ gõ của Windows soạn cả từ: đang soạn đã tìm được, bỏ dở thì chữ mất theo.
        clear();
        chars("bộ ");
        win.inner.state.borrow_mut().input_state.as_mut().unwrap().comp = "gõ".into();
        assert_eq!(win.inner.tell(&mut win.inner.state.borrow_mut()), typed("bộ gõ"));
        win.inner.on_msg(win.hwnd(), WM_IME_ENDCOMPOSITION, WPARAM(0), LPARAM(0));
        assert_eq!(told(), "bộ ");
    }

    #[test]
    fn selected_text_is_replaced_moved_past_and_removed() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |_| None);
        let key = |vk: VIRTUAL_KEY, ctrl, shift| win.inner.handle_key_down_inner(vk.0, ctrl, shift);
        win.inner.paste("một hai ba");
        key(VK_HOME, false, true);
        let marked = || win.inner.state.borrow().input_state.as_ref().unwrap().selected_text().map(String::from);
        assert_eq!(marked().as_deref(), Some("một hai ba"));
        // Mũi tên không kèm Shift thì đứng ở đầu đoạn vừa bôi.
        key(VK_RIGHT, false, false);
        assert_eq!((marked(), text_of(&win).1), (None, 10));
        for _ in 0..2 {
            key(VK_LEFT, false, true);
        }
        key(VK_DELETE, false, false);
        assert_eq!(text_of(&win), ("một hai ".into(), 8));
        key(VK_A, true, false);
        win.inner.handle_char('x' as u16);
        assert_eq!(text_of(&win), ("x".into(), 1));
    }

    #[test]
    fn value_from_outside_replaces_text_without_echo() {
        let ui = Ui::new().unwrap();
        let (win, show) = search_win(&ui, |_| None);
        for c in "abc".encode_utf16() {
            win.inner.handle_char(c);
        }
        // Bên ngoài trả lời chậm hơn tay gõ: chữ mới hơn không được mất.
        for late in ["", "a", "ab"] {
            show(late, 0);
            assert_eq!(text_of(&win), ("abc".into(), 3), "sau khi nhận '{late}'");
        }
        show("abc", 0);
        // Bên ngoài xoá ô tìm.
        show("", 1);
        assert_eq!(text_of(&win), (String::new(), 0));
        // Gõ rồi Esc trong cùng một lượt: bên ngoài đi từ rỗng về rỗng, nhưng ô thì đang có chữ.
        assert_eq!(win.inner.handle_char('x' as u16), typed("x"));
        show("", 2);
        assert_eq!(text_of(&win), (String::new(), 0));
        show("đổi hẳn", 3);
        assert_eq!(text_of(&win), ("đổi hẳn".into(), 7));
    }

    #[test]
    fn ime_composition_is_reported_while_it_is_being_typed() {
        let ui = Ui::new().unwrap();
        let (win, show) = search_win(&ui, |_| None);
        let set = |text: &str, comp: &str| {
            let mut st = win.inner.state.borrow_mut();
            let i = st.input_state.as_mut().unwrap();
            i.insert_str(text);
            i.comp = comp.into();
            win.inner.edited(&mut st)
        };
        assert_eq!(set("", "ti"), typed("ti"));
        // Danh sách đổi giữa lúc soạn không được làm mất chữ đang soạn.
        show("", 0);
        assert_eq!(win.inner.state.borrow().input_state.as_ref().unwrap().comp, "ti");
        assert_eq!(set("tiếng", ""), typed("tiếng"));
        // Chốt đúng chữ đã báo thì không báo lại lần nữa.
        assert_eq!(set("", " Việt"), typed("tiếng Việt"));
        assert_eq!(set(" Việt", ""), None);
    }

    #[test]
    fn arrows_go_to_nav_and_left_right_only_when_empty() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |n| Some(Say::Nav(n)));
        let key = |vk: VIRTUAL_KEY| win.inner.handle_key_down(vk.0);
        let nav = |n| [Input::Do(Say::Nav(n))];
        assert_eq!(key(VK_DOWN), nav(Nav::Down));
        assert_eq!(key(VK_LEFT), nav(Nav::Left));
        win.inner.handle_char('a' as u16);
        assert_eq!(key(VK_LEFT), []);
        assert_eq!(text_of(&win), ("a".into(), 0));
        assert_eq!(key(VK_UP), nav(Nav::Up));
        assert_eq!(key(VK_RETURN), nav(Nav::Enter { ctrl: false, shift: false }));
        assert_eq!(text_of(&win).0, "a");

        // Không nhận thì ô làm như ô thường.
        let (win, _) = search_win(&ui, |_| None);
        win.inner.handle_char('a' as u16);
        assert_eq!(win.inner.handle_key_down(VK_RETURN.0), [Input::Do(Say::Enter("a".into()))]);
    }

    #[test]
    fn live_shortcuts_consume_matching_char_and_unhandled_keys_still_type() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |n| Some(Say::Nav(n)));
        assert_eq!(win.inner.handle_key_down_inner(u16::from(b'3'), false, false), [Input::Do(Say::Nav(Nav::Digit(3)))]);
        assert_eq!(win.inner.handle_char(u16::from(b'3')), None, "phím tắt 3 không được gõ vào ô tìm");
        assert_eq!(text_of(&win).0, "");
        assert_eq!(win.inner.handle_key_down_inner(VK_SPACE.0, false, false), [Input::Do(Say::Nav(Nav::Space))]);
        assert_eq!(win.inner.handle_char(u16::from(b' ')), None);
        assert_eq!(win.inner.handle_key_down_inner(VK_P.0, true, false), [Input::Do(Say::Nav(Nav::Pin))]);
        assert_eq!(win.inner.handle_key_down_inner(VK_DELETE.0, false, false), [Input::Do(Say::Nav(Nav::Delete))]);

        // Đang bôi đen chữ thì Del xoá chữ, không xoá mục đang chọn.
        win.inner.paste("bỏ");
        win.inner.handle_key_down_inner(VK_A.0, true, false);
        let out = win.inner.handle_key_down_inner(VK_DELETE.0, false, false);
        assert!(!out.contains(&Input::Do(Say::Nav(Nav::Delete))), "{out:?}");
        assert_eq!(text_of(&win).0, "");

        // Khi ô đã có chữ thì 3 và dấu cách vẫn gõ bình thường.
        win.inner.handle_char(u16::from(b'a'));
        assert_eq!(win.inner.handle_key_down_inner(u16::from(b'3'), false, false), []);
        win.inner.handle_char(u16::from(b'3'));
        assert_eq!(text_of(&win).0, "a3");

        // Ô không nhận Digit/Space (như Start) thì gõ bình thường kể cả khi trống.
        let (start, _) = search_win(&ui, |n| matches!(n, Nav::Up | Nav::Down | Nav::Enter { .. }).then_some(Say::Nav(n)));
        assert_eq!(start.inner.handle_key_down_inner(u16::from(b'1'), false, false), []);
        start.inner.handle_char(u16::from(b'1'));
        assert_eq!(text_of(&start).0, "1");
    }

    #[test]
    fn bar_navigation_only_cycles_launcher_buttons() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: This test thread has no windows and never switches the input desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneBarKeys"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let button = |n| text("App", 14., 500).button("App", n).on(Gesture::Right, n + 10);
        win.set(vec![at_origin(row([button(0), button(1), button(2)]), 200., 40.)]);
        let key = |vk: VIRTUAL_KEY| win.inner.handle_key_down_inner(vk.0, false, false);
        assert!(win.focus_buttons(Some(|n| *n > 0), false));
        assert_eq!(key(VK_RETURN), [Input::Do(1)]);
        key(VK_LEFT);
        assert_eq!(key(VK_APPS), [Input::Do(12)]);
        assert!(win.focus_buttons(Some(|n| *n > 0), true));
        assert_eq!(win.inner.handle_key_down_inner(VK_F10.0, false, true), [Input::Do(11)]);
        win.bar_edge(Edge::Left);
        key(VK_DOWN);
        assert_eq!(key(VK_RETURN), [Input::Do(2)]);
        assert_eq!(key(VK_ESCAPE), [Input::Escape]);
        win.set(vec![at_origin(row([button(2), button(3)]).size(200., 40.), 200., 40.)]);
        assert!(win.focus_buttons(Some(|n| *n > 0), false));
        assert_eq!(key(VK_RETURN), [Input::Do(2)]);
        win.set(vec![at_origin(row([button(3)]).size(200., 40.), 200., 40.)]);
        assert!(win.focus_buttons(Some(|n| *n > 0), false));
        assert_eq!(key(VK_RETURN), [Input::Do(3)]);
        let button = |name, n| text("App", 14., 500).button(name, n);
        win.set(vec![at_origin(row([button("One", 1), button("Two", 2), button("Three", 3)]), 200., 40.)]);
        assert!(win.focus_buttons(Some(|_| true), false));
        access::focus_named(&win.inner, "Two");
        assert_eq!(key(VK_RETURN), [Input::Do(2)]);
        key(VK_DOWN);
        assert_eq!(key(VK_RETURN), [Input::Do(3)]);
    }

    #[test]
    fn focus_ring_follows_its_button_and_leaves_with_it() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let button = |n: i32| row([]).size(40., 30.).button(n.to_string(), n);
        let show = |n: &[i32]| win.set(vec![at_origin(row(n.iter().map(|n| button(*n)).collect::<Vec<_>>()), 200., 40.)]);
        let ring = || {
            let st = win.inner.state.borrow();
            let v = &st.focus_ring.as_ref().unwrap().visual;
            (v.Opacity().unwrap() > 0.).then(|| v.Offset().unwrap().x)
        };
        show(&[1, 2, 3]);
        access::focus_named(&win.inner, "2");
        assert_eq!(ring(), Some(40.));
        show(&[9, 1, 2, 3]);
        assert_eq!(ring(), Some(80.), "the button moved");
        show(&[9, 1, 5, 3]);
        assert_eq!(ring(), Some(80.), "another button took its place, as a switch does");
        assert_eq!(win.inner.handle_key_down_inner(VK_RETURN.0, false, false), [Input::Do(5)]);
        show(&[9]);
        assert_eq!(ring(), None);
        assert!(win.inner.state.borrow().kbd_focus.is_none());
        show(&[1, 2]);
        access::focus_named(&win.inner, "2");
        win.inner.on_msg(win.hwnd(), WM_ACTIVATE, WPARAM(WA_INACTIVE as usize), LPARAM(0));
        assert_eq!(ring(), None, "another window has the keyboard");
    }

    #[test]
    fn rolling_digits_read_as_one_number() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let digits = |s: &str| row(s.chars().map(|c| text(c.to_string(), 14., 500)).collect::<Vec<_>>());
        win.set(vec![at_origin(row([digits("00:05"), digits("80").on(Gesture::Click, 1), row([text("CPU", 14., 500), text("5%", 14., 500)])]), 200., 40.)]);
        assert_eq!(access::names(&win.inner), ["00:05", "80", "CPU", "5%"]);
    }

    #[test]
    fn fullscreen_bar_focus_ends_on_blank_space_click() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: The test never switches the input desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneBarBlank"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        win.set(vec![at_origin(row([text("App", 14., 500).button("App", 1)]).size(200., 40.), 200., 40.)]);
        assert!(win.focus_buttons(Some(|_| true), false));
        assert_eq!(win.inner.handle_lbutton_down(190, 20), [Input::FocusLost]);
    }

    #[test]
    fn frame_on_nav_handles_arrows_enter_apps_and_shift_f10() {
        let ui = Ui::new().unwrap();
        let win: Win<TrayNav> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let root = col([text("Khay", 14.0, 500)]).size(200.0, 100.0).on_nav(Some);
        win.set(vec![at_origin(root, 200.0, 100.0)]);

        assert_eq!(win.inner.handle_key_down_inner(VK_RIGHT.0, false, false), [Input::Do(TrayNav::Right)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_LEFT.0, false, false), [Input::Do(TrayNav::Left)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_UP.0, false, false), [Input::Do(TrayNav::Up)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_DOWN.0, false, false), [Input::Do(TrayNav::Down)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_RETURN.0, false, false), [Input::Do(TrayNav::Enter)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_APPS.0, false, false), [Input::Do(TrayNav::Menu)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_F10.0, false, true), [Input::Do(TrayNav::Menu)]);
        assert_eq!(win.inner.handle_key_down_inner(VK_F10.0, false, false), []);
        assert_eq!(win.inner.handle_key_down_inner(VK_ESCAPE.0, false, false), [Input::Escape]);
    }

    #[test]
    fn tab_flushes_pending_vietnamese_and_paste_before_changing_field() {
        let ui = Ui::new().unwrap();
        let win: Win<String> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let field = |secret| Node::new(Kind::Input {
            hint: String::new(), style: TextStyle::new(14., 500), make: |s| s,
            live: Some(Live { value: String::new(), turn: 0, typed: |s| s, nav: |_| None }),
            secret,
        }).size(180., 32.).key(Key::at("field", secret), Motion::Slide);
        win.set(vec![at_origin(col([field(false), field(true)]).size(240., 120.), 240., 120.)]);
        win.inner.autofocus_input(&mut win.inner.state.borrow_mut());
        win.inner.state.borrow_mut().input_state.as_mut().unwrap().insert_str("thư@example.org");
        let tab = |shift| win.inner.handle_key_down_inner(VK_TAB.0, false, shift);
        assert_eq!(tab(false), [Input::Do("thư@example.org".into())]);
        assert!(win.inner.state.borrow().input_state.as_ref().unwrap().secret);
        let mut pasted: Vec<_> = win.inner.paste("abcd efgh").into_iter().collect();
        pasted.extend(tab(true));
        assert_eq!(pasted, [Input::Do("abcd efgh".into())]);
        assert!(!win.inner.state.borrow().input_state.as_ref().unwrap().secret);
    }

    #[test]
    fn ctrl_f_focuses_settings_find_input() {
        let ui = Ui::new().unwrap();
        let win: Win<String> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let find = Node::new(Kind::Input {
            hint: "Tìm cài đặt".into(),
            style: TextStyle::new(14.0, 500),
            make: |s| s,
            live: Some(Live { value: String::new(), turn: 0, typed: |s| s, nav: |_| None }),
            secret: false,
        })
        .size(180.0, 32.0)
        .key(Key::of("settings-find"), Motion::Slide);
        let other = Node::new(Kind::Input {
            hint: "Khác".into(),
            style: TextStyle::new(14.0, 500),
            make: |s| s,
            live: Some(Live { value: String::new(), turn: 0, typed: |s| s, nav: |_| None }),
            secret: false,
        })
        .size(180.0, 32.0)
        .key(Key::of("other-input"), Motion::Slide);
        win.set(vec![at_origin(col([other, find]).size(240.0, 120.0), 240.0, 120.0)]);
        assert!(win.inner.state.borrow().input_state.is_none());

        assert!(win.inner.handle_key_down_inner(VK_F.0, true, false).is_empty());
        assert_eq!(
            win.inner.state.borrow().input_state.as_ref().and_then(|i| i.layer_key),
            Some(Key::of("settings-find")),
            "Ctrl+F phải chọn đúng ô Tìm cài đặt"
        );
        assert_eq!(win.inner.handle_char('k' as u16), Some(Input::Do("k".into())));
    }

    #[test]
    fn compact_windows_survive_missing_and_late_commits() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        use windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
        // SAFETY: Luồng thử chỉ dùng desktop ẩn, không đổi màn hình nhập liệu.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneThuMatKhung"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let make = |id: usize| {
            let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
            win.compact_overlay(true);
            win.set(vec![at_origin(crate::node::text("1", 12., 400), 64., 32.)]);
            let tx = tx.clone();
            // Chỉ hẹn giờ, cố ý không gửi callback từ Composition.
            let request = FirstFrame::arm(move || { let _ = tx.send(id); }).unwrap();
            let weak = Arc::downgrade(&request);
            win.inner.state.borrow_mut().first_commit = Some(request);
            (win, weak)
        };
        let (cancelled, _) = make(4);
        cancelled.visible(false);
        assert!(cancelled.inner.state.borrow().first_commit.is_none());
        let (closed, _) = make(5);
        drop(closed);
        let windows = [make(0), make(1), make(2), make(3)];
        let start = Instant::now();
        let mut shown = 0;
        while shown < windows.len() {
            assert!(start.elapsed() < Duration::from_secs(2));
            // SAFETY: Chỉ bơm tin của các HWND thuộc luồng thử.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            while let Ok(id) = rx.try_recv() {
                // Tin thức có thể đã nằm trong hàng đợi lúc đóng. Chỉ cửa sổ vẫn chờ được hiện.
                if id >= windows.len() { continue; }
                let (win, late) = &windows[id];
                assert!(!win.is_visible());
                assert!(win.first_frame_ready(|| {}));
                late.upgrade().unwrap().signal();
                win.visible(true);
                assert!(win.inner.state.borrow().first_commit.is_none());
                shown += 1;
            }
            std::thread::yield_now();
        }
        assert!(!cancelled.is_visible());
    }

    #[test]
    fn compact_overlay_restores_content_before_showing() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Chỉ đặt luồng thử lên desktop ẩn. Không chuyển desktop nhập liệu.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneThuLopPhu"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        ui.reduced_motion(true);
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(-1920, 0, 1.25);
        win.compact_overlay(true);
        let mut frame = at_origin(crate::node::text("1", 12., 400), 160., 72.);
        frame.rect.x = 600.;
        frame.rect.y = 420.;
        win.set(vec![frame]);
        use windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(!win.first_frame_ready(move || { let _ = tx.send(()); }));
        let start = Instant::now();
        while rx.try_recv().is_err() {
            assert!(start.elapsed() < Duration::from_secs(3));
            // SAFETY: Chỉ bơm tin của luồng thử trên desktop ẩn.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!win.is_visible());
        assert!(win.first_frame_ready(|| {}));
        win.visible(true);
        let area = win.inner.state.borrow().area;
        assert_eq!(win.inner.state.borrow().hwnd_rect, area);
        assert!(area.right - area.left < 400 && area.bottom - area.top < 300);
        assert!(win.inner.covers(LPARAM((530 << 16) | ((-1160_isize) & 0xffff))));
        win.visible(false);
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_HIDDEN_DISCARD), LPARAM(0));
        assert!(win.inner.state.borrow().frames.is_empty());
        win.visible(true);
        assert_eq!(win.inner.state.borrow().frames.len(), 1);
        assert_eq!(win.inner.state.borrow().hwnd_rect, area);
        // Game đóng khi lớp phủ còn hiện: về lại góc màn hình ngay, nội dung giữ nguyên chỗ.
        win.compact_overlay(false);
        let st = win.inner.state.borrow();
        assert!(!st.compact && st.visible);
        assert_eq!((st.hwnd_rect.left, st.hwnd_rect.top), (-1920, 0));
        assert_eq!(st.area, area);
        drop(st);
        win.compact_overlay(true);
        assert!(!win.inner.state.borrow().compact, "chỉ thu gọn lúc đang ẩn");
        win.visible(false);
    }

    #[test]
    fn ram_hidden_frames_drop_old_content() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Không chuyển desktop, chỉ tạo HWND trên desktop thử.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneRamFrame"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.set(vec![at_origin(crate::node::text("1", 12., 400), 64., 32.)]);
        win.visible(true);
        win.visible(false);
        win.set(Vec::new());
        assert!(win.inner.state.borrow().saved_frames.is_empty());
    }

    #[test]
    fn automation_on_private_desktop() {
        use windows::Win32::System::Com::*;
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop, HDESK};
        use windows::Win32::UI::Accessibility::*;
        use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, PM_REMOVE};
        // SAFETY: Both test threads attach before creating any windows. Never switch desktops.
        let desk = unsafe {
            let d = CreateDesktopW(w!("PiluneAutomation"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(d).unwrap();
            d.0 as usize
        };
        let ui = Ui::new().unwrap();
        let invoked = Rc::new(Cell::new(false));
        let flag = invoked.clone();
        let moved = Rc::new(Cell::new(false));
        let slider_flag = moved.clone();
        let win = Win::new(&ui, true, move |event| {
            if let Input::Do(42) = event { flag.set(true); }
            if let Input::Do(50) = event { slider_flag.set(true); }
        }).unwrap();
        win.origin(100, 100, 1.);
        let secret = Node::new(Kind::Input {
            hint: "Key".into(), style: TextStyle::new(14., 500), make: |_| 0, live: None, secret: true,
        }).size(200., 32.);
        let button = space().size(200., 32.).button("Apply", 42);
        let slider = space().size(200., 32.).drag(0, 10., |_, x| (x * 100.).round() as i32)
            .control(Control::Slider { min: 20, max: 60, value: 25 }).tip("Size");
        win.set(vec![at_origin(col([button, secret, slider]), 200., 96.)]);
        win.visible(true);
        assert!(!access::connected(win.hwnd()));
        let handle = win.hwnd().0 as usize;
        let (tx, rx) = std::sync::mpsc::channel();
        let client = std::thread::spawn(move || {
            // SAFETY: The client owns this MTA thread. Only handle values cross apartments.
            unsafe {
                SetThreadDesktop(HDESK(desk as _)).unwrap();
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
                let api: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                let root = api.ElementFromHandle(HWND(handle as _)).unwrap();
                let walker = api.RawViewWalker().unwrap();
                let button = walker.GetFirstChildElement(&root).unwrap();
                assert_eq!(button.CurrentName().unwrap(), "Apply");
                assert_eq!(button.CurrentControlType().unwrap(), UIA_ButtonControlTypeId);
                let r = button.CurrentBoundingRectangle().unwrap();
                assert_eq!((r.left, r.top, r.right, r.bottom), (100, 100, 300, 132));
                let edit = walker.GetNextSiblingElement(&button).unwrap();
                assert_eq!(edit.CurrentControlType().unwrap(), UIA_EditControlTypeId);
                assert!(edit.CurrentIsPassword().unwrap().as_bool());
                assert_eq!(edit.CurrentName().unwrap(), "Key");
                if let Ok(value) = edit.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                    value.SetValue(&windows::core::BSTR::from("private-test-value")).unwrap();
                    if let Ok(s) = value.CurrentValue() { assert!(s.is_empty()); }
                    assert_eq!(edit.CurrentName().unwrap(), "Key");
                }
                let slider = walker.GetNextSiblingElement(&edit).unwrap();
                assert_eq!(slider.CurrentControlType().unwrap(), UIA_SliderControlTypeId);
                let range = slider.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId).unwrap();
                assert_eq!(range.CurrentValue().unwrap(), 25.);
                range.SetValue(40.).unwrap();
                button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).unwrap().Invoke().unwrap();
                tx.send(()).unwrap();
                for _ in 0..1000 {
                    if button.CurrentName().is_err() { return; }
                }
                panic!("Detached provider still responds");
            }
        });
        let mut window = Some(win);
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(30));
            if rx.try_recv().is_ok() { drop(window.take()); }
            let mut msg = MSG::default();
            // SAFETY: Dispatch only this private thread's messages.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::yield_now();
        }
        client.join().unwrap();
        assert!(!access::connected(HWND(handle as _)));
        assert!(invoked.get());
        assert!(moved.get());
    }

    #[test]
    #[ignore = "Frame CPU benchmark"]
    fn access_frame_cycles() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the benchmark thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneFrameCost"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();

        use windows::Win32::System::{Threading::GetCurrentThread, WindowsProgramming::QueryThreadCycleTime};
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let cycles = || {
            let mut n = 0;
            // SAFETY: Read the calling thread's counter.
            unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n).unwrap() };
            n
        };
        let mut samples = [0; 21];
        for sample in &mut samples {
            let start = cycles();
            for _ in 0..200 {
                let row = Node::new(Kind::Space).size(200., 32.).button("row", ());
                win.inner.apply_frames(vec![at_origin(row, 200., 32.)], false);
            }
            *sample = (cycles() - start) / 200;
        }
        samples.sort();
        eprintln!("cycles/frame p25 median p75 {} {} {}", samples[5], samples[10], samples[15]);
    }

    #[test]
    fn v37_focus_on_private_desktop() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
        // SAFETY: Chỉ gắn luồng thử chưa có cửa sổ vào desktop riêng, không chuyển desktop người dùng.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneThuTieuDiem"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let pill: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        let pop: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        pill.visible(true);
        pill.focus();
        // SAFETY: Chỉ hỏi tiêu điểm của luồng thử.
        assert_eq!(unsafe { GetFocus() }, pill.hwnd());
        pop.visible(true);
        pop.focus();
        pill.visible(false);
        // SAFETY: Chỉ hỏi tiêu điểm của luồng thử.
        assert_eq!(unsafe { GetFocus() }, pop.hwnd());
    }

    #[test]
    fn focus_survives_a_rebuild() {
        let ui = Ui::new().unwrap();
        let (win, _) = search_win(&ui, |_| None);
        win.inner.handle_char('a' as u16);
        // Đổi hẳn nội dung khung nhưng ô tìm vẫn cùng khoá.
        let page = col([text("Trang khác", 14.0, 500), search("a", 0, |_| None)]).key(Key::of("other"), Motion::Slide);
        win.set(vec![at_origin(page, 240.0, 120.0)]);
        assert_eq!(text_of(&win), ("a".into(), 1));
        assert_eq!(win.inner.handle_char('b' as u16), typed("ab"));
        let st = win.inner.state.borrow();
        assert!(st.input_overlay.as_ref().unwrap().parent == st.frames[0].view.root);
    }

    #[test]
    fn typed_text_scrolls_with_its_box() {
        let ui = Ui::new().unwrap();
        let win: Win<Say> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let gap = || Node::new(Kind::Space).size(240.0, 90.0);
        let page = col([gap(), search("", 0, |_| None), gap()]).size(240.0, 100.0).key(Key::of("page"), Motion::Slide).scroll();
        win.set(vec![at_origin(col([page]), 240.0, 100.0)]);
        win.inner.autofocus_input(&mut win.inner.state.borrow_mut());
        let boxed = || win.rect_of(Key::of("search")).unwrap().y;
        // Chỗ thật của chữ: cộng dồn vị trí của mọi khung chứa nó.
        let drawn = || {
            let st = win.inner.state.borrow();
            let io = st.input_overlay.as_ref().unwrap();
            let mut y = io.visual.Offset().unwrap().y + LAYER_PAD_PX as f32;
            let mut up = io.visual.Parent().ok();
            while let Some(v) = up {
                y += v.Offset().unwrap().y;
                up = v.Parent().ok();
            }
            y
        };
        assert_eq!((boxed(), drawn()), (90.0, 90.0));
        win.inner.handle_wheel(50, 50, -120);
        assert_eq!((boxed(), drawn()), (50.0, 50.0));
        win.inner.handle_char('a' as u16);
        assert_eq!((boxed(), drawn()), (50.0, 50.0));
        // Cuộn khuất thì chữ bị cắt cùng ô, không nằm đè lên phần khác của cửa sổ.
        let st = win.inner.state.borrow();
        assert!(st.input_overlay.as_ref().unwrap().parent != st.frames[0].view.root);
    }

    #[test]
    fn follow_end_respects_scroll_and_multiline_enter() {
        let ui = Ui::new().unwrap();
        let (field, _) = search_win(&ui, |_| None);
        field.inner.state.borrow_mut().input_state.as_mut().unwrap().style.lines = 3;
        field.inner.handle_char('a' as u16);
        assert_eq!(field.inner.handle_key_down_inner(VK_RETURN.0, false, true), [typed("a\n").unwrap()]);
        assert_eq!(text_of(&field), ("a\n".into(), 2));

        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let key = Key::of("list");
        let show = |h: f32| {
            let end = Key::of("end");
            let line = Node::new(Kind::Space).size(100.0, h).key(end, Motion::Jump);
            let mut list = col([line]).size(100.0, 100.0).key(key, Motion::Jump).scroll().reveal(end, 0, false);
            list.reveal.as_mut().unwrap().follow_end = true;
            win.set(vec![at_origin(col([list]), 100.0, 100.0)]);
            win.inner.state.borrow().scrolls.get(&key).copied().unwrap_or_default()
        };
        assert_eq!(show(200.0), 100.0);
        assert_eq!(show(240.0), 140.0);
        win.inner.handle_wheel(50, 50, 120);
        assert_eq!(show(280.0), 100.0);
        win.inner.handle_wheel(50, 50, -240);
        assert_eq!(show(300.0), 200.0);
    }

    #[test]
    fn reveal_scrolls_only_when_needed() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        // 10 dòng cao 40 trong khung cao 100.
        let show = |i: usize, turn: u32, top: bool| {
            let line = |i| Node::new(Kind::Space).size(100.0, 40.0).key(Key::at("line", i), Motion::Slide);
            let list = col((0..10).map(line).collect::<Vec<_>>()).size(100.0, 100.0);
            let list = list.key(Key::of("list"), Motion::Slide).scroll().reveal(Key::at("line", i), turn, top);
            win.set(vec![at_origin(col([list]), 100.0, 100.0)]);
            win.inner.state.borrow().scrolls.get(&Key::of("list")).copied().unwrap_or(0.0)
        };
        assert_eq!(show(1, 1, false), 0.0);
        assert_eq!(show(2, 2, false), 28.0);
        assert_eq!(show(9, 3, false), 300.0);
        assert_eq!(show(8, 4, false), 300.0);
        assert_eq!(show(5, 5, false), 192.0);
        assert_eq!(show(6, 6, true), 240.0);
        // Chỗ bấm đi theo nội dung đã cuộn.
        assert_eq!(win.rect_of(Key::at("line", 6)).unwrap().y, 0.0);
        // Cùng số thì không giành với người dùng.
        win.inner.handle_wheel(50, 50, 120);
        assert_eq!(show(6, 6, true), 200.0);
        // Nút cuộn mất rồi hiện lại thì bắt đầu từ đầu.
        win.set(vec![at_origin(text("khác", 14.0, 500), 100.0, 100.0)]);
        assert_eq!(show(0, 6, false), 0.0);
    }

    #[test]
    fn a_late_layer_slips_in_at_its_place() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let dot = |name: &str| Node::new(Kind::Space).size(40.0, 40.0).bg(OK).key(Key::of(name), Motion::Slide);
        let show = |names: &[&str]| {
            win.set(vec![at_origin(stack(names.iter().map(|n| dot(n)).collect::<Vec<_>>()), 40.0, 40.0)]);
            win.inner.state.borrow().frames[0].view.order(None)[1..].to_vec()
        };
        let keys = |names: &[&str]| names.iter().map(|n| Some(Key::of(n))).collect::<Vec<_>>();
        assert_eq!(show(&["nút", "icon"]), keys(&["nút", "icon"]));
        // Trạng thái tới muộn: nền xanh hiện ra giữa nút và icon.
        assert_eq!(show(&["nút", "nền", "icon"]), keys(&["nút", "nền", "icon"]));
        assert_eq!(show(&["dưới cùng", "nút", "nền", "icon"]), keys(&["dưới cùng", "nút", "nền", "icon"]));
    }

    #[test]
    fn scroll_grip_defers_to_edge_buttons_except_on_thumb() {
        let key = Key::of("list");
        let node = col((0..10).map(|_| row([]).size(140., 24.).button("Đóng", ())).collect::<Vec<_>>())
            .size(140., 120.).key(key, Motion::Slide).scroll();
        let ui = Ui::new().unwrap();
        let laid = crate::layout(ui.ink(), &node, 140., 120.);
        let tree = hit::build(&node, &laid, (0., 0.), &Default::default());
        let pick = |x, y| hit::grip_at(&tree, &Default::default(), x, y);
        assert!(pick(135., 10.).is_some());
        assert!(pick(131., 10.).is_none());
        assert!(pick(135., 90.).is_none());
    }

    #[test]
    fn scroll_grip_follows_drag_and_stops_at_the_end() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let key = Key::of("grip-list");
        let list = col((0..10).map(|i| text(format!("Dòng {i}"), 13., 500).size(130., 24.)).collect::<Vec<_>>())
            .size(140., 120.).key(key, Motion::Slide).scroll();
        win.set(vec![at_origin(list, 140., 120.)]);
        let mut st = win.inner.state.borrow_mut();
        let fid = st.frames[0].id;
        st.grip_drag = Some((fid, key, 10.));
        win.inner.drag_scroll(&mut st, 40.);
        assert_eq!(st.scrolls[&key], 60.);
        win.inner.drag_scroll(&mut st, 500.);
        assert_eq!(st.scrolls[&key], 120.);
    }

    #[test]
    fn a_list_that_starts_or_stops_scrolling_keeps_every_row() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let line = |i: usize| text(format!("dòng {i}"), 12.0, 500).size(100.0, 20.0).key(Key::at("line", i), Motion::Slide);
        // Tiêu đề không có khoá nên là hình của chính nút cuộn.
        let show = |n: usize, scroll: bool, keyed: bool, word: &str| {
            let mut kids = vec![text(word, 12.0, 500).size(100.0, 20.0)];
            kids.extend((0..n).map(line));
            let mut list = col(kids).size(100.0, 100.0);
            if keyed {
                list = list.key(Key::of("list"), Motion::Slide);
            }
            let list = if scroll { list.scroll() } else { list };
            win.set(vec![at_origin(col([list]), 100.0, 100.0)]);
            let st = win.inner.state.borrow();
            let order = st.frames[0].view.order(scroll.then_some(Key::of("list")));
            order.into_iter().flatten().filter(|k| *k != Key::of("list")).collect::<Vec<_>>()
        };
        let lines = |n: usize| (0..n).map(|i| Key::at("line", i)).collect::<Vec<_>>();
        let ends_with = |got: Vec<Key>, n: usize| assert_eq!(got[got.len() - n..], lines(n));
        // Cùng khoá: dữ liệu tới làm trang dài ra nên bắt đầu cuộn, rồi ngắn lại.
        ends_with(show(2, false, true, "a"), 2);
        ends_with(show(8, true, true, "a"), 8);
        ends_with(show(3, false, true, "a"), 3);
        // Nút cuộn chỉ có khi dài.
        ends_with(show(3, false, false, "a"), 3);
        ends_with(show(8, true, true, "a"), 8);
        ends_with(show(2, false, false, "a"), 2);
        // Tiêu đề vẽ lại vẫn nằm dưới các dòng, và dòng thêm sau đó vẫn đứng cuối.
        show(7, true, true, "a");
        show(7, true, true, "b");
        show(8, true, true, "c");
        let st = win.inner.state.borrow();
        let order = st.frames[0].view.order(Some(Key::of("list")));
        assert_eq!(order[0], None);
        assert_eq!(order[1..], lines(8).into_iter().map(Some).collect::<Vec<_>>());
    }

    #[test]
    #[ignore = "CPU benchmark for synthetic pointer moves"]
    fn hover_change_cycles() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the benchmark thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneHoverCost"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(-32000, -32000, 1.0);
        let button = || Node::new(Kind::Space).size(200.0, 32.0).hover(WHITE).button("row", ());
        let rows = crate::node::col([button(), button()]);
        win.inner.apply_frames(vec![at_origin(rows, 200.0, 64.0)], false);
        let (x, y) = {
            let mut st = win.inner.state.borrow_mut();
            // Chỉ gọi hàm xử lý toạ độ giả, không đăng ký theo dõi chuột thật.
            st.tracking_mouse = true;
            (st.origin.0 + 10 - st.hwnd_rect.left, st.origin.1 + 10 - st.hwnd_rect.top)
        };
        use windows::Win32::System::{Threading::GetCurrentThread, WindowsProgramming::QueryThreadCycleTime};
        let cycles = || {
            let mut n = 0;
            // SAFETY: read this thread's own counter.
            unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n).unwrap() };
            n
        };
        for step in [32, 0] {
            let mut samples = [0; 9];
            for sample in &mut samples {
                let start = cycles();
                for i in 0..1000 {
                    let _ = win.inner.handle_mouse_move(x, y + (i % 2) * step);
                }
                *sample = (cycles() - start) / 1000;
            }
            samples.sort();
            eprintln!("step {step}: {samples:?}");
        }
    }

    #[test]
    fn hover_sweep_scroll_and_hide_release_both_plates() {
        let ui = Ui::new().unwrap();
        ui.reduced_motion(false);
        let win: Win<usize> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(-32000, -32000, 1.0);
        let key = Key::of("rows");
        let rows = crate::node::col((0..20).map(|i| {
            row([]).size(200., 32.).hover(WHITE).button("row", i)
        }).collect::<Vec<_>>()).max_h(320.).scroll().key(key, Motion::Jump);
        win.inner.apply_frames(vec![at_origin(rows, 200., 320.)], false);
        let (x, y) = {
            let mut st = win.inner.state.borrow_mut();
            assert!(st.hover_overlay.is_none());
            st.tracking_mouse = true;
            (st.origin.0 + 10 - st.hwnd_rect.left, st.origin.1 + 10 - st.hwnd_rect.top)
        };
        for i in 0..10 {
            let _ = win.inner.handle_mouse_move(x, y + 32 * i);
            let st = win.inner.state.borrow();
            let h = st.hover_overlay.as_ref().unwrap();
            assert_eq!(h.at, i as usize % 2);
            assert_eq!(h.drawn.unwrap().0.y, (32 * i) as f32);
            assert_eq!(h.trailing, i > 0);
        }
        ui.reduced_motion(true);
        let _ = win.inner.handle_mouse_move(x, y);
        {
            let mut st = win.inner.state.borrow_mut();
            let h = st.hover_overlay.as_mut().unwrap();
            h.press(0.96);
            assert_eq!(h.plates[h.at].visual.Scale().unwrap().x, 0.96);
            assert!(h.instant && !h.trailing);
            win.inner.scroll(&mut st, 0, key, 32., false);
            let h = st.hover_overlay.as_ref().unwrap();
            assert!(!h.visible && !h.trailing && !h.pressed && h.drawn.is_none());
            st.visible = true;
        }
        win.visible(false);
        assert!(win.inner.state.borrow().hover_overlay.is_none());
    }

    #[test]
    fn delayed_tip_tracks_the_visible_slot_before_and_after_the_timer() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the test thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("Pilunedelayed_ti"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(-32000, -32000, 1.25);
        win.bar_edge(Edge::Bottom);
        let show = |inset: f32, name: &str| {
            let mut item = Node::new(Kind::Space).size(40., 65.).button(name, ()).tip(name);
            item.feedback_inset = [inset, 0.];
            let mut frame = at_origin(item, 40., 65.);
            frame.rect.x = 100.;
            frame.rect.y = 200.;
            win.inner.apply_frames(vec![frame], false);
        };
        show(23., "Pinned");
        let (x, y) = {
            let mut st = win.inner.state.borrow_mut();
            st.tracking_mouse = true;
            (st.origin.0 + 150 - st.hwnd_rect.left, st.origin.1 + 300 - st.hwnd_rect.top)
        };
        let _ = win.inner.handle_mouse_move(x, y);
        assert!(win.inner.state.borrow().tip_pending.is_some());
        show(20., "Pinned");
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_TIP), LPARAM(0));
        let bottom = || {
            let st = win.inner.state.borrow();
            let rect = st.tip_overlay.as_ref().unwrap().rect;
            rect.y + rect.h
        };
        assert_eq!(bottom(), 212.);
        show(16., "Pinned");
        assert_eq!(bottom(), 208.);
        show(16., "Different");
        assert_eq!(win.inner.state.borrow().tip_overlay.as_ref().unwrap().label, "Different");
        win.inner.handle_mouse_leave();
        assert!(win.inner.state.borrow().tip_overlay.is_none());
    }

    #[test]
    fn hover_rebinds_when_a_frame_switches_pointer_follow_at_the_same_width() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Only this test thread uses the private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneHoverBinding"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(-32000, -32000, 1.25);
        let bind = |follow| {
            let item = row([]).size(120., 40.);
            let item = if follow { item.follow(|_| ()) } else { item };
            win.inner.apply_frames(vec![at_origin(item, 120., 40.)], false);
            let mut st = win.inner.state.borrow_mut();
            let id = st.frames[0].id;
            win.inner.hover_overlay(&mut st, id).unwrap().follow.as_ref().unwrap().2
        };
        let centered = bind(false);
        let tracking = bind(true);
        assert_eq!(centered, Some(150.));
        assert_eq!(tracking, None);
        assert_eq!(centered, bind(false));
    }

    #[test]
    fn small_dock_movements_keep_the_hover_and_frame_together() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the test thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("Pilunesmall_dock"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        let scale = 1.25;
        win.origin(-32000, -32000, scale);
        let move_frame = |x: f32| {
            let item = Node::new(Kind::Space).size(28., 28.).hover(WHITE).button("Wi-Fi", ());
            let mut frame = at_origin(item, 28., 28.);
            frame.rect.x = x;
            win.inner.apply_frames(vec![frame], false);
        };
        move_frame(26.);
        let (x, y) = {
            let mut st = win.inner.state.borrow_mut();
            st.tracking_mouse = true;
            (st.origin.0 + 46 - st.hwnd_rect.left, st.origin.1 + 17 - st.hwnd_rect.top)
        };
        let _ = win.inner.handle_mouse_move(x, y);
        // Accumulated movement exceeds seven physical pixels even though
        // every individual update is smaller than half a logical pixel.
        for i in 1..=16 {
            move_frame(26. - i as f32 * 0.375);
        }
        let st = win.inner.state.borrow();
        let frame = &st.frames[0];
        let hover = st.hover_overlay.as_ref().unwrap();
        assert!(hover.visible);
        assert_eq!(frame.pos_track.target.x, (frame.frame.rect.x * scale).round());
        assert_eq!(frame.pos_track.target.x, (hover.drawn.unwrap().0.x * scale).round());
        let (source, dest, _) = hover.follow.as_ref().expect("compositor follow binding");
        assert_eq!(*source, frame.shell_outer);
        assert_eq!(*dest, frame.pos_track.target);
    }

    #[test]
    fn row_hover_moves_immediately_without_another_frame() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(-32000, -32000, 1.0);
        let button = || Node::new(Kind::Space).size(200.0, 32.0).hover(WHITE).button("row", ());
        let rows = crate::node::col([button(), button()]);
        win.inner.apply_frames(vec![at_origin(rows, 200.0, 64.0)], false);
        let (x, y) = {
            let mut st = win.inner.state.borrow_mut();
            // Chỉ gọi hàm xử lý toạ độ giả, không đăng ký theo dõi chuột thật.
            st.tracking_mouse = true;
            (st.origin.0 + 10 - st.hwnd_rect.left, st.origin.1 + 10 - st.hwnd_rect.top)
        };
        for offset in [0, 32, 0] {
            let _ = win.inner.handle_mouse_move(x, y + offset);
            let st = win.inner.state.borrow();
            let overlay = st.hover_overlay.as_ref().unwrap();
            assert!(overlay.visible);
            assert_eq!(overlay.drawn.unwrap().0.y, offset as f32);
            // The other plate stays where it was and fades out there.
            let y = |plate: &HoverPlate| plate.visual.Offset().unwrap().y;
            assert_eq!(y(&overlay.plates[overlay.at]), offset as f32);
            if offset != 0 {
                assert_eq!(y(&overlay.plates[1 - overlay.at]), 0.0);
            }
        }
    }

    #[test]
    fn the_hover_glow_follows_the_button_that_changes_under_a_still_pointer() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, true, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let show = |w: f32, hover: bool| {
            let mut b = Node::new(Kind::Space).size(w, 28.0).radius(8.0);
            if hover {
                b = b.hover(Color::rgb(0xffffff));
            }
            win.inner.apply_frames(vec![at_origin(row([b.button("nút", ())]), 200.0, 40.0)], false);
        };
        let glow = || {
            let st = win.inner.state.borrow();
            let ho = st.hover_overlay.as_ref().unwrap();
            ho.visible.then(|| ho.drawn.unwrap().0.w)
        };
        show(28.0, true);
        let (x, y) = {
            let st = win.inner.state.borrow();
            (10 - st.hwnd_rect.left, 10 - st.hwnd_rect.top)
        };
        let _ = win.inner.handle_mouse_move(x, y);
        assert_eq!(glow(), Some(28.0));
        let plate = || win.inner.state.borrow().hover_overlay.as_ref().unwrap().at;
        let lit = plate();
        show(52.0, true);
        assert_eq!(glow(), Some(52.0));
        assert_eq!(plate(), lit, "the same button does not fade");
        show(52.0, false);
        assert_eq!(glow(), None);
    }

    #[test]
    fn far_rows_are_painted_only_when_scrolled_near() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        // 100 dòng cao 20 trong khung cao 100: thấy 5, vẽ thêm một khung mỗi phía.
        let show = |i: usize, turn: u32, word: &str| {
            let line = |i| text(format!("{word} {i}"), 12.0, 500).size(100.0, 20.0).key(Key::at("line", i), Motion::Slide);
            let list = col((0..100).map(line).collect::<Vec<_>>()).size(100.0, 100.0);
            let list = list.key(Key::of("list"), Motion::Slide).scroll().reveal(Key::at("line", i), turn, true);
            win.set(vec![at_origin(col([list]), 100.0, 100.0)]);
            win.inner.state.borrow().frames[0].view.painted()
        };
        assert_eq!(show(0, 1, "dòng"), 10);
        // Đổi chữ của mọi dòng cũng chỉ vẽ lại những dòng ở gần.
        assert_eq!(show(0, 1, "hàng"), 10);
        assert_eq!(show(50, 2, "hàng"), 15);
        win.inner.handle_wheel(50, 50, -120);
        assert_eq!(win.inner.state.borrow().frames[0].view.painted(), 15);
        assert_eq!(show(99, 3, "hàng"), 10);
    }

    #[test]
    fn end_buttons_share_the_rounded_frame_clip() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        use windows::UI::Composition::CompositionGeometricClip;
        // SAFETY: Only this test thread attaches to the new desktop.
        unsafe {
            let desk = CreateDesktopW(w!("PiluneEndButtons"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let mut clipped = vec![];
        for vertical in [false, true] {
            let (w, h) = if vertical { (36., 108.) } else { (108., 36.) };
            let buttons = ["f-chevron-down", "f-speaker-2", "f-wifi-1"].map(|name|
                row([icon(name, 14.)]).size(36., 36.).center().hover(WHITE.alpha(0.14)).button(name, ()));
            let content = if vertical { col(buttons) } else { row(buttons) };
            win.set(vec![Frame { radius: [18.; 4], ..at_origin(content, w, h) }]);
            for at in [18, 90] {
                let (x, y) = if vertical { (18, at) } else { (at, 18) };
                win.inner.handle_mouse_move(x, y);
                let st = win.inner.state.borrow();
                let overlay = st.hover_overlay.as_ref().unwrap();
                let clip = overlay.root.Clip().and_then(|c| c.cast::<CompositionGeometricClip>());
                clipped.push(clip.is_ok_and(|c| c.Geometry().unwrap() == st.frames[0].clip_geom.cast().unwrap()));
            }
        }
        assert_eq!(clipped, [true; 4]);
    }

    #[test]
    fn the_hover_light_takes_the_corners_of_what_it_covers() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Attach only the test thread to a private desktop.
        unsafe {
            let desk = CreateDesktopW(w!("Pilunethe_hover_"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        use pilune_core::color::WHITE;
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let button = |w: f32, r: f32| Node::new(Kind::Space).size(w, 30.0).radius(r).hover(WHITE.alpha(0.1)).on(Gesture::Click, ());
        let corner = |frame: [f32; 4], content: Node<()>| {
            win.set(vec![]);
            win.set(vec![Frame { radius: frame, ..at_origin(content, 100.0, 30.0) }]);
            win.inner.handle_mouse_move(50, 15);
            win.inner.handle_mouse_move(20, 15);
            win.inner.state.borrow().hover_overlay.as_ref().and_then(|o| o.drawn).unwrap().2
        };
        assert_eq!(corner([15.0; 4], button(100.0, 0.0)), 15.0, "a bar item, whose corners moved to its frame");
        assert_eq!(corner([15.0; 4], row([button(60.0, 0.0)])), HOVER_RADIUS);
        assert_eq!(corner([15.0; 4], row([button(60.0, 5.0)])), 5.0);
        assert_eq!(corner([0.0; 4], button(100.0, 0.0)), 0.0, "a strip along the screen edge");
    }

    #[test]
    fn a_frame_added_later_takes_its_place_in_the_stack() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let frame = |name: &str| Frame { id: Key::of(name), ..at_origin(text(name, 12.0, 500), 50.0, 20.0) };
        let show = |names: &[&str]| {
            win.set(names.iter().map(|n| frame(n)).collect());
            let st = win.inner.state.borrow();
            let roots: Vec<Visual> = win.inner.host_root.Children().unwrap().into_iter().collect();
            let mine = |v: &Visual| st.frames.iter().position(|f| f.root.cast::<Visual>().unwrap() == *v);
            roots.iter().filter_map(mine).collect::<Vec<_>>()
        };
        assert_eq!(show(&["a", "b"]), [0, 1]);
        assert_eq!(show(&["nền", "a", "b"]), [0, 1, 2], "nền thêm sau vẫn nằm dưới cùng");
        assert_eq!(show(&["nền", "x", "y", "a", "c", "b"]), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn what_is_below_the_fold_is_painted_even_when_rows_are_not_layers() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let list = Key::of("list");
        let show = |word: &str, rows: usize| {
            let line = |i| text(format!("{word} {i}"), 12.0, 500).size(100.0, 20.0);
            let page = col((0..rows).map(line).collect::<Vec<_>>()).size(100.0, 100.0).key(list, Motion::Slide).scroll();
            win.set(vec![at_origin(col([page]), 100.0, 100.0)]);
            win.inner.state.borrow().frames[0].view.surface_height(list).unwrap()
        };
        let pad = 2;
        assert_eq!(show("dòng", 20), 400 + pad);
        assert_eq!(show("hàng", 20), 400 + pad, "vẽ lại vẫn đủ");
        assert_eq!(show("hàng", 30), 600 + pad, "thêm dòng thì cao thêm");
        assert_eq!(show("hàng", 3), 100 + pad, "vừa khung thì không cao hơn khung");

        let line = |i| text(format!("hàng {i}"), 12.0, 500).size(100.0, 20.0).key(Key::at("line", i), Motion::Slide);
        let head = text("tiêu đề", 12.0, 500).size(100.0, 20.0);
        let rows = col((0..500).map(line).collect::<Vec<_>>());
        let page = col([head, rows]).size(100.0, 100.0).key(list, Motion::Slide).scroll();
        win.set(vec![at_origin(col([page]), 100.0, 100.0)]);
        let tall = win.inner.state.borrow().frames[0].view.surface_height(list).unwrap();
        assert_eq!(tall, 100 + pad, "dòng là lớp riêng thì không làm mặt chung cao thêm");
    }

    #[test]
    fn window_slots_are_registered_once_and_released() {
        let ui = Ui::new().unwrap();
        // Nguồn là một cửa sổ khác của chính test.
        let source: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        source.origin(0, 0, 1.0);
        source.set(vec![at_origin(text("nguồn", 14.0, 500), 160.0, 90.0)]);
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let shot = |id: isize, on: bool| {
            Node::new(Kind::Window(id)).size(80.0, 50.0).radius(12.0).opacity(if on { 1.0 } else { 0.5 })
        };
        let id = source.hwnd().0 as isize;
        // Mã thứ hai không phải cửa sổ nào cả: bỏ qua, không lỗi.
        let show = |on| win.set(vec![at_origin(row([shot(id, on), shot(1, on)]), 160.0, 50.0)]);
        let ids = || win.inner.state.borrow().thumbs.ids();
        show(true);
        assert!(ids().is_empty(), "đang ẩn thì chưa đăng ký");
        source.visible(true);
        win.visible(true);
        let first = ids();
        assert_eq!(first.len(), 1);
        show(false);
        assert_eq!(ids(), first);
        while win.inner.state.borrow_mut().thumbs.step() {}
        assert_eq!(win.inner.state.borrow().thumbs.opacity(), Some(128));
        win.set(vec![at_origin(text("không còn ảnh", 14.0, 500), 160.0, 50.0)]);
        assert!(ids().is_empty());
        show(true);
        assert_eq!(ids().len(), 1);
        win.visible(false);
        assert!(ids().is_empty());
        source.visible(false);
    }

    #[test]
    fn quick_updates_are_never_dropped() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        for i in 0..5 {
            let content = text(format!("lần {i}"), 14.0, 500);
            win.set(vec![Frame {
                id: Key::of("card"),
                rect: RectF { x: 0.0, y: 0.0, w: 100.0, h: 20.0 },
                radius: [0.0; 4],
                fill: Fill::Color(BLACK),
                shadow: Shadow::None,
                background_opacity: 1.,
                opacity: 1.0,
                from: None,
                into: None,
                content: content.clone(),
                enter: None,
                leave: None,
            }]);
            assert_eq!(win.inner.state.borrow().frames[0].frame.content, content);
        }
    }

    #[test]
    fn dock_sweep_tracks_subpixel_steps_in_both_directions() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.5);
        for i in (0..=40).chain((0..40).rev()) {
            let spread = i as f32 * 0.25;
            let w = 200. + spread;
            let mut frame = at_origin(row([]).size(w, 54.).follow(|_| ()), w, 54.);
            frame.content.pointer_x = Some((i, 0));
            frame.rect.x = 100. - spread;
            win.set(vec![frame]);
            let state = win.inner.state.borrow();
            let live = &state.frames[0];
            assert_eq!(live.pos_track.target.x, ((100. - spread) * 1.5).round());
            assert_eq!(live.size_track.target.x, (w * 1.5).round());
        }
        win.set(vec![at_origin(row([]).size(200., 54.).follow(|_| ()), 200., 54.)]);
        let idle = Instant::now() + Duration::from_secs(10);
        let state = win.inner.state.borrow();
        assert!(state.exiting_frames.is_empty());
        assert!(state.frames.iter().all(|f| f.is_settled(idle) && f.next_deadline(idle).is_none()));
        win.inner.arm_settle_timer(&state, idle);
        // SAFETY: The private test window owns this timer. It should already be gone.
        assert!(unsafe { KillTimer(Some(win.hwnd()), TIMER_SETTLE) }.is_err());
    }

    /// Icon trên Dock: chuột đi tới đâu cũng báo, rời ra báo một lần, và phóng to không vẽ lại gì.
    #[test]
    fn dock_follows_the_pointer_and_zooms_without_repainting() {
        #[derive(Clone, Debug, PartialEq)]
        enum Act {
            Click,
            At(Option<i32>),
        }
        let ui = Ui::new().unwrap();
        let win: Win<Act> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let icon = Key::of("icon");
        let dock = |by: f32| Frame {
            id: Key::of("dock"),
            rect: RectF { x: 10.0, y: 0.0, w: 80.0, h: 54.0 },
            radius: [0.0; 4],
            fill: Fill::Color(BLACK.alpha(0.0)),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: row([row([Node::new(Kind::Space).size(31.0, 34.0).bg(OK).key(icon, Motion::Slide).zoom(by, 3.0)])
                .size(40.0, 34.0)
                .button("App", Act::Click)])
            .align(crate::node::Align::Start)
            .follow(|x| Act::At(x.map(|x| x as i32))),
            enter: None,
            leave: None,
        };
        win.set(vec![dock(1.0)]);
        assert_eq!(win.inner.handle_mouse_move(20, 10), vec![Input::Do(Act::At(Some(20)))]);
        assert_eq!(win.inner.handle_mouse_move(30, 10), vec![Input::Do(Act::At(Some(30)))]);
        assert_eq!(win.inner.handle_mouse_move(80, 10), vec![Input::Do(Act::At(None))], "ra khỏi nút");
        assert_eq!(win.inner.handle_mouse_move(82, 10), vec![]);
        win.inner.handle_mouse_move(20, 10);
        assert_eq!(win.inner.handle_mouse_leave(), vec![Input::Do(Act::At(None))]);

        let zoom = || win.inner.state.borrow().frames[0].view.layer_zoom(icon).unwrap();
        let before = zoom();
        win.set(vec![dock(1.6)]);
        assert_eq!((before.0, zoom().0), (1.0, 1.6));
        assert_eq!(before.1, zoom().1, "phóng to mà phải vẽ lại");
        // Nhấn xuống thì icon trong ô lún theo, không mất cỡ đang phóng.
        win.inner.handle_lbutton_down(20, 10);
        assert!((zoom().0 - 1.6 * 0.96).abs() < 1e-3);
    }

    /// Icon đón cửa sổ phồng lên rồi về đúng cỡ, icon của app đang mở nhảy lên rồi về đúng chỗ, không vẽ lại gì.
    #[test]
    fn a_kicked_icon_moves_and_comes_back_without_repainting() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let icon = Key::of("icon");
        win.set(vec![Frame {
            id: Key::of("dock"),
            rect: RectF { x: 10.0, y: 0.0, w: 80.0, h: 54.0 },
            radius: [0.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: row([Node::new(Kind::Space).size(31.0, 34.0).bg(OK).key(icon, Motion::Slide).zoom(1.2, 3.0)]),
            enter: None,
            leave: None,
        }]);
        let paper = || win.inner.state.borrow().frames[0].view.layer_zoom(icon).unwrap();
        let up = |now| win.inner.state.borrow().frames[0].view.layer_velocity(icon, now).unwrap().y;
        let before = paper();
        win.kick(icon, Kick::Swell);
        win.kick(icon, Kick::Hop { down: false });
        assert!(up(Instant::now()) < -50.0, "thanh ở dưới thì nhảy lên");
        assert_eq!(paper(), before, "cỡ đích và hình vẽ giữ nguyên");
        let settled = |ms| win.inner.state.borrow().frames[0].view.layer_settled(icon, Instant::now() + Duration::from_millis(ms));
        assert_eq!((settled(0), settled(1_500)), (Some(false), Some(true)));
        win.kick(Key::of("không có"), Kick::Swell);
    }

    #[test]
    fn a_popup_header_drags_without_taking_clicks_from_its_button() {
        let ui = Ui::new().unwrap();
        let win = Win::new(&ui, true, |_: Input<()>| {}).unwrap();
        win.drag_header(40.0, |_| {});
        win.origin(-500, 300, 1.5);
        let header = crate::node::row([
            Node::new(Kind::Space).grow(),
            Node::new(Kind::Space).size(28.0, 28.0).button("Unpin", ()),
        ]).w(Len::Px(200.0)).h(Len::Px(40.0));
        win.set(vec![Frame {
            id: Key::of("draggable"),
            rect: RectF { x: 0.0, y: 0.0, w: 200.0, h: 100.0 },
            radius: [0.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.0,
            opacity: 1.0,
            from: None,
            into: None,
            content: header,
            enter: None,
            leave: None,
        }]);
        let hit = |x: i32, y: i32| {
            let point = LPARAM(((y << 16) | (x & 0xffff)) as isize);
            win.inner.on_msg(win.hwnd(), WM_NCHITTEST, WPARAM(0), point).map(|r| r.0)
        };
        assert_eq!(hit(-470, 330), Some(HTCAPTION as isize));
        assert_eq!(hit(-218, 330), None);
        assert_eq!(hit(-470, 390), None);
    }

    /// Thẻ mở ngay dưới thanh: bóng của thẻ phủ lên thanh nhưng chuột ở đó vẫn là của thanh.
    #[test]
    fn shadow_over_the_bar_lets_the_pointer_through() {
        let ui = Ui::new().unwrap();
        let frame = |y: f32| Frame {
            id: Key::of("f"),
            rect: RectF { x: 100.0, y, w: 200.0, h: 34.0 },
            radius: [0.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Large,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: Node::<()>::new(Kind::Space).size(200.0, 34.0),
            enter: None,
            leave: None,
        };
        let make = |y: f32| {
            let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
            win.origin(0, 0, 1.0);
            win.set(vec![frame(y)]);
            win.inner.state.borrow_mut().visible = true;
            win
        };
        let (_bar, card) = (make(10.0), make(52.0));
        let at = |x: i32, y: i32| {
            let point = LPARAM(((y << 16) | (x & 0xffff)) as isize);
            card.inner.on_msg(card.hwnd(), WM_NCHITTEST, WPARAM(0), point).map(|r| r.0 as i32)
        };
        assert_eq!(at(150, 20), Some(HTTRANSPARENT), "trên thanh");
        assert_eq!(at(150, 60), None, "trên thẻ");
        assert_eq!(at(150, 48), None, "khe giữa hai bên không thuộc về ai");
    }

    /// Windows dời cửa sổ và dời hình trong cửa sổ ở hai lúc khác nhau, nên dời góc là cả thẻ nhảy lệch một khung hình.
    #[test]
    fn gaps_reach_another_thread() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        use windows::Win32::UI::WindowsAndMessaging::{WindowFromPoint, WS_VISIBLE};
        // SAFETY: Both threads use the same private desktop, never the input desktop.
        let desk = unsafe {
            let d = CreateDesktopW(w!("PiluneRegionTest"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(d).unwrap();
            d.0 as usize
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let (stop, until) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            // SAFETY: Private desktop stays open until both threads finish.
            unsafe {
                SetThreadDesktop(windows::Win32::System::StationsAndDesktops::HDESK(desk as _)).unwrap();
                let app = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP | WS_VISIBLE,
                    0, 0, 800, 600, None, None, None, None).unwrap();
                tx.send(app.0 as usize).unwrap();
                let _ = until.recv();
                DestroyWindow(app).unwrap();
            }
        });
        let app = HWND(rx.recv().unwrap() as _);
        let ui = Ui::new().unwrap();
        ui.reduced_motion(true);
        let actions = Rc::new(RefCell::new(Vec::new()));
        let seen = actions.clone();
        let win: Win<()> = Win::new(&ui, false, move |input| seen.borrow_mut().push(input)).unwrap();
        win.origin(0, 0, 1.);
        let island = |name: &str, x| Frame {
            id: Key::of(name), rect: RectF { x, y: 24., w: 64., h: 32. },
            shadow: Shadow::Small, ..at_origin(row([]), 64., 32.)
        };
        win.set(vec![island("left", 20.), island("right", 240.)]);
        win.visible(true);
        let before = win.inner.state.borrow().region_calls;
        for _ in 0..120 {
            win.set(vec![island("left", 20.), island("right", 240.)]);
        }
        eprintln!("SetWindowRgn: initial {before}, 120 repeats {}", win.inner.state.borrow().region_calls - before);
        // SAFETY: Only queries windows on this thread's desktop.
        let at = |x, y| unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x, y }) };
        assert_eq!(at(40, 40), win.hwnd());
        assert_eq!(at(150, 40), app);
        assert_eq!(at(40, 65), app);
        assert_eq!(win.inner.state.borrow().region_calls, before);
        ui.reduced_motion(false);
        for i in 0..120 {
            let mut left = island("left", 20.);
            left.opacity = 0.5 + i as f32 / 240.;
            win.set(vec![left, island("right", 240.)]);
        }
        assert_eq!(win.inner.state.borrow().region_calls, before);
        // A moving piece inside the same outer bounds must invalidate the
        // region. Closing it must not leave a stale hit target.
        for name in ["panel", "card", "menu", "toast"] {
            for reduced in [true, false] {
                ui.reduced_motion(reduced);
                win.set(vec![island("left", 20.), island(name, 110.), island("right", 240.)]);
                assert_eq!(at(150, 40), win.hwnd());
                win.set(vec![island("left", 20.), island("right", 240.)]);
                if !reduced {
                    if name == "card" {
                        std::thread::sleep(Duration::from_millis(900));
                        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_SETTLE), LPARAM(0));
                    } else {
                        win.visible(false);
                        win.visible(true);
                    }
                }
                assert_eq!(at(150, 40), app, "{name} {reduced}");
            }
        }
        ui.reduced_motion(true);
        let mut anchor = island("left", 20.);
        anchor.content = row([]).size(64., 32.).tip("Details");
        win.set(vec![anchor]);
        win.inner.handle_mouse_move(40, 40);
        win.inner.on_msg(win.hwnd(), WM_TIMER, WPARAM(TIMER_TIP), LPARAM(0));
        let tip = win.inner.state.borrow().tip_overlay.as_ref().unwrap().rect;
        let x = (tip.x + tip.w / 2.) as i32;
        let y = (tip.y + tip.h / 2.) as i32;
        assert_eq!(at(x, y), win.hwnd());
        win.inner.handle_mouse_leave();
        assert_eq!(at(x, y), app);
        win.desktop_strip(["space", "edge", "corner"].map(Key::of)).unwrap();
        let mut blank = island("space", 0.);
        blank.rect = RectF { x: 0., y: 0., w: 340., h: 56. };
        blank.content = row([]).size(340., 56.).on(Gesture::Right, ());
        win.set(vec![blank, island("left", 20.), island("right", 240.)]);
        assert_eq!(at(150, 40), app);
        drop(stop);
        other.join().unwrap();
        let strip = at(150, 40);
        assert_ne!(strip, win.hwnd());
        assert!(!strip.is_invalid());
        // SAFETY: A private test window, no real pointer messages are injected.
        unsafe { SendMessageW(strip, WM_RBUTTONUP, None, Some(LPARAM(150 | (40 << 16)))); }
        assert_eq!(win.pointer_on(Key::of("space")).unwrap().x, 150.);
        assert!(actions.borrow().contains(&Input::Do(())));
        win.visible(false);
        assert_ne!(at(150, 40), strip);
    }

    /// A long way to travel outlasts the settle time of the spring. The timer must keep going, or the old size
    /// keeps swallowing the mouse.
    #[test]
    fn a_large_panel_that_shrinks_gives_the_mouse_back() {
        use windows::Win32::Graphics::Gdi::GetWindowRgnBox;
        use windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
        let ui = Ui::new().unwrap();
        ui.reduced_motion(true);
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.);
        let pill = |w: f32, h: f32| Frame {
            id: Key::of("pill"), rect: RectF { x: 960. - w / 2., y: 8., w, h }, ..at_origin(row([]), w, h)
        };
        win.set(vec![pill(1900., 900.)]);
        win.visible(true);
        ui.reduced_motion(false);
        win.set(vec![pill(200., 34.)]);
        let end = Instant::now() + Duration::from_millis(2600);
        while Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: Only drains messages of windows on this thread.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: `msg` was filled by PeekMessageW above.
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut left = RECT::default();
        // SAFETY: The window belongs to this thread and `left` is writable.
        unsafe { GetWindowRgnBox(win.hwnd(), &mut left) };
        assert!(left.right - left.left < 400 && left.bottom - left.top < 200, "still covers {left:?}");
    }

    #[test]
    fn window_corner_stays_put_and_clicks_pass_around_the_card() {
        use windows::Win32::Graphics::Gdi::GetWindowRgnBox;
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(100, 50, 1.0);
        let card = |x: f32, label: &str| Frame {
            id: Key::of("card"),
            rect: RectF { x, y: 52.0, w: 200.0, h: 120.0 },
            radius: [20.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::Large,
            background_opacity: 1.,
            opacity: 1.0,
            from: Some(RectF { x: x + 50.0, y: 10.0, w: 100.0, h: 34.0 }),
            into: Some(RectF { x: x + 50.0, y: 10.0, w: 100.0, h: 34.0 }),
            content: text(label, 14.0, 600).color(WHITE).key(Key::of("number"), Motion::Roll),
            enter: None,
            leave: None,
        };
        let corner = || {
            let mut r = RECT::default();
            // SAFETY: Cửa sổ còn sống, `r` là vùng ghi hợp lệ.
            unsafe { GetWindowRect(win.hwnd(), &mut r).unwrap() };
            (r.left, r.top)
        };
        for (x, label) in [(300.0, "37%"), (300.0, "38%"), (80.0, "39%"), (500.0, "40%")] {
            win.set(vec![card(x, label)]);
            assert_eq!(corner(), (100, 50), "{label}: vừa đổi");
            std::thread::sleep(Duration::from_millis(900));
            assert!(win.settled());
            assert_eq!(corner(), (100, 50), "{label}: đã đứng yên");
        }
        // Chỉ thẻ và bóng của nó nhận chuột, chỗ khác vẫn bấm được vào app bên dưới.
        let mut area = RECT::default();
        // SAFETY: Cửa sổ còn sống, `area` là vùng ghi hợp lệ.
        unsafe { GetWindowRgnBox(win.hwnd(), &mut area) };
        let m = Shadow::Large.margin();
        assert_eq!((area.left, area.top), ((500.0 - m[0]) as i32, (52.0 - m[1]).max(0.0) as i32));
    }

    /// Số liệu mới tới thì thứ đang xem đứng yên: không trượt lại từ mép, không tối đi rồi sáng lại.
    #[test]
    fn fresh_content_neither_slides_nor_dims() {
        let ui = Ui::new().unwrap();
        for motion in [Motion::Slide, Motion::PageForward, Motion::PageBack, Motion::Jump] {
            let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
            win.origin(0, 0, 1.0);
            let page = Key::of("page");
            let mk = |label: &str| Frame {
                id: Key::of("card"),
                rect: RectF { x: 0.0, y: 0.0, w: 200.0, h: 40.0 },
                radius: [0.0; 4],
                fill: Fill::Color(BLACK),
                shadow: Shadow::None,
                background_opacity: 1.,
                opacity: 1.0,
                from: None,
                into: None,
                content: col([text(label, 14.0, 600).color(WHITE)]).size(200.0, 40.0).key(page, motion),
                enter: None,
                leave: None,
            };
            let settled = || win.inner.state.borrow().frames[0].view.layer_settled(page, Instant::now()).unwrap();
            win.set(vec![mk("37%")]);
            std::thread::sleep(Duration::from_millis(700));
            assert!(settled(), "{motion:?}: trang phải đứng yên trước khi thử");
            win.set(vec![mk("38%")]);
            assert!(settled(), "{motion:?}: đổi số liệu mà cả trang lại chuyển động");
        }
    }

    #[test]
    fn layer_repaint_mid_flight_preserves_momentum() {
        let ui = Ui::new().unwrap();
        let win: Win<()> = Win::new(&ui, false, |_| {}).unwrap();
        win.origin(0, 0, 1.0);
        let fid = Key::of("bar");
        let lk = Key::of("badge");

        let mk = |left_pad: f32, label: &str| Frame {
            id: fid,
            rect: RectF { x: 0.0, y: 0.0, w: 300.0, h: 40.0 },
            radius: [12.0; 4],
            fill: Fill::Color(BLACK),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: row([
                Node::new(Kind::Space).size(left_pad, 20.0),
                text(label, 14.0, 600).color(WHITE).key(lk, Motion::Slide),
            ])
            .size(300.0, 40.0),
            enter: None,
            leave: None,
        };

        win.set(vec![mk(10.0, "A")]);
        // Bắt đầu trượt sang phải 160 px.
        win.set(vec![mk(170.0, "A")]);
        std::thread::sleep(Duration::from_millis(40));
        let v_before = win
            .inner
            .state
            .borrow()
            .frames[0]
            .view
            .layer_velocity(lk, Instant::now())
            .unwrap();
        assert!(v_before.x > 100.0, "lớp phải đang có đà trượt sang phải: {}", v_before.x);

        // Đổi nội dung lớp khi lớp đang trượt ở cùng đích 170 px -> KHÔNG làm mất đà.
        win.set(vec![mk(170.0, "B")]);
        let v_after = win
            .inner
            .state
            .borrow()
            .frames[0]
            .view
            .layer_velocity(lk, Instant::now())
            .unwrap();
        assert!(v_after.x > 100.0, "đổi nội dung không được đặt vận tốc về 0: {}", v_after.x);
    }

    #[test]
    fn app_drop_never_offers_move_or_binds_a_directory() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;
        assert_eq!(open_effect(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        assert_eq!(open_effect(DROPEFFECT_MOVE | DROPEFFECT_LINK | DROPEFFECT_COPY), DROPEFFECT_LINK | DROPEFFECT_COPY);
        assert_eq!(app_parsing_name(r"C:\Data"), None);
        assert_eq!(app_parsing_name(r"C:\Data\file.txt"), None);
        assert_eq!(app_parsing_name(r"C:\Tools\App.exe").as_deref(), Some(r"C:\Tools\App.exe"));
        assert_eq!(app_parsing_name(r"C:\Tools\Editor.lnk").as_deref(), Some(r"C:\Tools\Editor.lnk"));
        assert_eq!(app_parsing_name("Package!App").as_deref(), Some(r"shell:AppsFolder\Package!App"));
    }

    #[test]
    fn app_drag_releases_data_after_reentrant_window_teardown() {
        let hwnd = -234;
        let hook: DragHook = Rc::new(move |_| {
            // Simulate window teardown during a reentrant Shell callback.
            DRAG_HOOKS.with_borrow_mut(|m| m.remove(&hwnd));
            None
        });
        DRAG_HOOKS.with_borrow_mut(|m| m.insert(hwnd, hook));
        let target: IDropTarget = FileDropTarget {
            hwnd, dragging_out: Arc::default(), accepted: AtomicBool::new(false),
        }.into();
        let data = hdrop_data_object(&["C:\\file.txt".into()]);
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: Synthetic data, no window or external drop target.
        unsafe { target.DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut effect) }.unwrap();
        let leaked = APP_DRAGS.with_borrow_mut(|m| m.remove(&hwnd));
        assert!(leaked.is_none());
    }

    #[test]
    fn pinned_folder_drop_only_accepts_copy_or_link_on_cluster_space() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        DROP_HOOKS.with_borrow_mut(|m| m.insert(-2, Rc::new(move |ev| log.borrow_mut().push(ev))));
        DRAG_HOOKS.with_borrow_mut(|m| m.insert(-2, Rc::new(|_| Some(DropSite::PinFolder))));
        let target: IDropTarget = FileDropTarget {
            hwnd: -2, dragging_out: Arc::default(), accepted: AtomicBool::new(false),
        }.into();
        let paths = vec![r"C:\Projects".to_string()];
        let data = hdrop_data_object(&paths);
        let mut effect = DROPEFFECT_MOVE;
        // SAFETY: This synthetic target has no window or external Shell destination.
        unsafe {
            target.DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_NONE);
            effect = DROPEFFECT_MOVE | DROPEFFECT_LINK;
            target.Drop(&data, MK_LBUTTON, POINTL::default(), &mut effect).unwrap();
        }
        assert_eq!(effect, DROPEFFECT_LINK);
        assert_eq!(*events.borrow(), [FileDrop::Drop(paths)]);
        DROP_HOOKS.with_borrow_mut(|m| m.remove(&-2));
        DRAG_HOOKS.with_borrow_mut(|m| m.remove(&-2));
    }

    #[test]
    fn app_drop_forwards_files_only_to_the_hovered_target() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        DROP_HOOKS.with_borrow_mut(|m| m.insert(-1, Rc::new(move |ev| log.borrow_mut().push(ev))));
        let paths = vec![r"C:\file one.txt".into(), r"C:\file two.txt".into()];
        let pt = POINTL { x: 1, y: 1 };
        let mut drag = AppDrag {
            data: Some(hdrop_data_object(&paths)),
            hook: Rc::new(|_| Some(DropSite::App("editor".into()))),
            id: Some(DropSite::App("editor".into())),
            target: Some(FileDropTarget {
                hwnd: -1, dragging_out: Arc::default(),
                accepted: AtomicBool::new(true),
            }.into()),
        };
        let mut effect = DROPEFFECT_MOVE;
        drag.update(MK_LBUTTON, pt, &mut effect, false);
        assert_eq!(effect, DROPEFFECT_NONE);
        effect = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        drag.update(MK_LBUTTON, pt, &mut effect, true);
        assert_eq!(effect, DROPEFFECT_COPY);
        assert_eq!(*events.borrow(), [FileDrop::Drop(paths)]);
        assert!(drag.target.is_none());
        DROP_HOOKS.with_borrow_mut(|m| m.remove(&-1));
    }

    #[test]
    fn file_drop_target_enter_over_leave_and_drop_hdrop() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;

        let ui = Ui::new().unwrap();
        let events: Rc<RefCell<Vec<Input<()>>>> = Rc::new(RefCell::new(Vec::new()));
        let buf = events.clone();
        let win: Win<()> = Win::new(&ui, false, move |inp| buf.borrow_mut().push(inp)).unwrap();

        let target = win.accept_files().expect("RegisterDragDrop phải thành công");
        let paths = vec![
            r"C:\thu-muc\báo cáo.pdf".to_string(),
            r"D:\ảnh\hình mẫu.png".to_string(),
        ];
        let obj = hdrop_data_object(&paths);
        let pt = POINTL { x: 10, y: 10 };

        // DragEnter với CF_HDROP: nhận COPY (không nhận MOVE) và báo FileDrop::Enter.
        let mut eff = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        // SAFETY: Gọi trực tiếp hàm COM trên `IDropTarget` của cửa sổ thử.
        unsafe { target.DragEnter(&obj, MK_LBUTTON, pt, &mut eff) }.unwrap();
        assert_eq!(eff, DROPEFFECT_COPY);
        assert_eq!(*events.borrow(), vec![Input::FileDrop(FileDrop::Enter)]);

        // DragOver giữ nguyên COPY.
        let mut eff2 = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        // SAFETY: Gọi trực tiếp `DragOver`.
        unsafe { target.DragOver(MK_LBUTTON, pt, &mut eff2) }.unwrap();
        assert_eq!(eff2, DROPEFFECT_COPY);

        // DragLeave báo FileDrop::Leave.
        // SAFETY: Gọi trực tiếp `DragLeave`.
        unsafe { target.DragLeave() }.unwrap();
        assert_eq!(
            *events.borrow(),
            vec![Input::FileDrop(FileDrop::Enter), Input::FileDrop(FileDrop::Leave)]
        );
        events.borrow_mut().clear();

        // DragEnter rồi Drop: nhận đúng danh sách đường dẫn Unicode.
        let mut eff3 = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        // SAFETY: Gọi trực tiếp `DragEnter` và `Drop`.
        unsafe {
            target.DragEnter(&obj, MK_LBUTTON, pt, &mut eff3).unwrap();
            let mut drop_eff = DROPEFFECT_COPY | DROPEFFECT_MOVE;
            target.Drop(&obj, MK_LBUTTON, pt, &mut drop_eff).unwrap();
            assert_eq!(drop_eff, DROPEFFECT_COPY);
        }
        assert_eq!(
            *events.borrow(),
            vec![Input::FileDrop(FileDrop::Enter), Input::FileDrop(FileDrop::Drop(paths.clone()))]
        );
        events.borrow_mut().clear();

        // Khi đang kéo từ chính cửa sổ này ra ngoài -> từ chối thả ngược lại vào chính mình.
        win.inner.dragging_out.store(true, Ordering::Release);
        let mut eff_self = DROPEFFECT_COPY;
        // SAFETY: Gọi trực tiếp `DragEnter` trong trạng thái tự kéo ra.
        unsafe { target.DragEnter(&obj, MK_LBUTTON, pt, &mut eff_self) }.unwrap();
        assert_eq!(eff_self, DROPEFFECT_NONE);
        assert!(events.borrow().is_empty());
        win.inner.dragging_out.store(false, Ordering::Release);
    }

    #[test]
    fn shelf_group_hdrop_preserves_unicode_and_order() {
        ensure_ole().unwrap();
        let paths = vec![r"C:\Tài liệu\ảnh.png".to_owned(), r"D:\test file.txt".to_owned()];
        assert_eq!(read_hdrop(&hdrop_data_object(&paths)).unwrap(), paths);
    }

    #[test]
    fn file_drag_out_data_object_and_drop_source_copy_link_only() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;

        assert_eq!(DRAG_OUT_EFFECTS, DROPEFFECT_COPY | DROPEFFECT_LINK);
        assert_eq!(DRAG_OUT_EFFECTS.0 & DROPEFFECT_MOVE.0, 0);

        let tmp = std::env::temp_dir().join(format!("pilune-drag-{}.txt", std::process::id()));
        std::fs::write(&tmp, b"ke file").unwrap();
        let path = tmp.to_string_lossy().into_owned();

        ensure_ole().unwrap();
        let obj = file_data_object(&path);
        assert!(has_hdrop(&obj), "IDataObject kéo ra phải có CF_HDROP");
        let got = read_hdrop(&obj).expect("phải đọc lại được đường dẫn từ CF_HDROP");
        assert_eq!(got.len(), 1);
        // Shell có thể trả tên dài trong CF_HDROP dù đầu vào dùng tên ngắn 8.3.
        assert_eq!(std::fs::canonicalize(&got[0]).unwrap(), tmp.canonicalize().unwrap());

        let src: IDropSource = FileDropSource.into();
        // SAFETY: Gọi trực tiếp hàm COM của `IDropSource`.
        unsafe {
            assert_eq!(src.QueryContinueDrag(true, MK_LBUTTON), DRAGDROP_S_CANCEL);
            assert_eq!(src.QueryContinueDrag(false, MK_LBUTTON | MK_RBUTTON), DRAGDROP_S_CANCEL);
            assert_eq!(src.QueryContinueDrag(false, MODIFIERKEYS_FLAGS(0)), DRAGDROP_S_DROP);
            assert_eq!(src.QueryContinueDrag(false, MK_LBUTTON), S_OK);
            assert_eq!(src.GiveFeedback(DROPEFFECT_COPY), DRAGDROP_S_USEDEFAULTCURSORS);
        }

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn tint_retargets_translucent_and_solid_brush_colors_in_place() {
        let ui = Ui::new().unwrap();
        for (a, b) in [(Fill::Color(BLACK), Fill::Color(WHITE)), (
            Fill::Glass(Box::new(Fill::Down(vec![(0., BLACK), (32., WHITE)]))),
            Fill::Glass(Box::new(Fill::Down(vec![(0., WHITE), (32., BLACK)]))),
        )] {
            let (brush, _) = build_fill_brush(&ui, &a, 1.).unwrap();
            assert!(retint(ui.compositor(), &brush, &a, &b).unwrap());
            assert!(retint(ui.compositor(), &brush, &b, &a).unwrap());
        }
    }

    #[test]
    fn glass_blur_brush_builds_and_attaches_to_rounded_frame() {
        let ui = Ui::new().expect("Ui::new phải thành công");
        check_glass_frame(&ui);
    }

    #[test]
    fn liquid_glass_effects_attach_to_a_hidden_window() {
        let ui = Ui::new().unwrap();
        if ui.build < 22000 { return; }
        ui.set_liquid(true);
        let win = Win::<()>::new(&ui, false, |_| {}).unwrap();
        win.origin(-26000, -26000, 1.);
        let mut frame = Frame {
            id: Key::of("liquid-probe"),
            rect: RectF { x: 0., y: 0., w: 220., h: 48. },
            radius: [24.; 4],
            fill: Fill::Glass(Box::new(Fill::Color(BLACK.alpha(0.6)))),
            shadow: Shadow::Small,
            background_opacity: 1.,
            opacity: 1.,
            from: None,
            into: None,
            content: text("Sample", 14., 600),
            enter: None,
            leave: None,
        };
        for radius in [[24.; 4], [0.; 4], [0., 0., 16., 16.]] {
            frame.radius = radius;
            frame.rect.w += 100.;
            win.set(vec![frame.clone()]);
            assert!(!win.is_visible());
            let st = win.inner.state.borrow();
            assert!(st.frames[0].glass_visual.is_some());
            assert_eq!(st.frames[0].bg_visual.Children().unwrap().Count().unwrap(), 1);
        }
        let slot = ui.glass.borrow();
        let brush = slot.as_ref().unwrap();
        eprintln!("Affine backdrop brush accepted: {}", brush.rim.is_some());
        assert!(optical_brush(ui.compositor(), &brush.backdrop, 4., false).is_ok());
        drop(slot);
        ui.set_liquid(false);
        win.set(vec![frame]);
        assert_eq!(win.inner.state.borrow().frames[0].bg_visual.Children().unwrap().Count().unwrap(), 0);
    }

    #[test]
    fn windows_10_glass_frame_uses_solid_fill_without_host_backdrop() {
        let ui = Ui::new_for_build(19045).unwrap();
        assert_eq!(ui.glass_block(), Some(GlassBlock::Unsupported));
        check_glass_frame(&ui);
    }

    fn check_glass_frame(ui: &Rc<Ui>) {
        let win = Win::<()>::new(ui, false, |_| {}).expect("Win::new phải thành công");
        win.origin(0, 0, 1.0);
        let glass_frame = Frame {
            id: Key::of("glass-test"),
            rect: RectF { x: 20.0, y: 20.0, w: 220.0, h: 48.0 },
            radius: [24.0; 4],
            fill: Fill::Glass(Box::new(Fill::Color(Color::rgb(0x101010).alpha(0.62)))),
            shadow: Shadow::Small,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: text("Kính mờ", 14.0, 600),
            enter: None,
            leave: None,
        };
        win.set(vec![glass_frame.clone()]);
        if ui.build < 22_000 {
            assert!(ui.glass_brush().is_none());
            assert!(!ui.glass_failed());
            assert!(!win.inner.host_backdrop.get());
            assert!(win.inner.state.borrow().frames[0].glass_visual.is_none());
            return;
        }
        assert!(win.inner.host_backdrop.get());
        assert!(win.inner.state.borrow().frames[0].glass_visual.is_some());
        // Kiểm tra trực tiếp DwmSetWindowAttribute(DWMWA_USE_HOSTBACKDROPBRUSH) trả S_OK trên WS_POPUP.
        let val = BOOL(1);
        // SAFETY: `win.hwnd()` là cửa sổ sống của bài test, `val` là BOOL 4 byte.
        let dwm_res = unsafe {
            DwmSetWindowAttribute(
                win.hwnd(),
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&raw const val).cast(),
                size_of::<BOOL>() as u32,
            )
        };
        assert!(dwm_res.is_ok(), "DWMWA_USE_HOSTBACKDROPBRUSH phải trả S_OK: {dwm_res:?}");

        // Kiểm tra thêm GlassEffect hoạt động cả với `CreateBackdropBrush` (trong cây visual).
        let src_param = CompositionEffectSourceParameter::Create(h!("source")).unwrap();
        let src_iface: IGraphicsEffectSource = src_param.cast().unwrap();
        let effect: IGraphicsEffect = GlassEffect {
            effect_id: CLSID_D2D1GaussianBlur,
            name: Mutex::new(HSTRING::from("PiluneGlassBlurTest")),
            blur_amount: GLASS_BLUR_AMOUNT,
            second: None, source: AgileReference::new(&src_iface).unwrap(),
        }
        .into();
        let factory = ui.compositor().CreateEffectFactory(&effect).unwrap();
        let in_tree_brush = factory.CreateBrush().unwrap();
        let backdrop = ui.compositor().CreateBackdropBrush().unwrap();
        in_tree_brush.SetSourceParameter(h!("source"), &backdrop).unwrap();
        let _ = in_tree_brush.Close();
        let _ = backdrop.Close();

        // Tắt kính: gỡ `glass_visual` và tắt `DWMWA_USE_HOSTBACKDROPBRUSH`.
        win.set(vec![Frame { fill: Fill::Color(Color::rgb(0x101010)), ..glass_frame }]);
        assert!(!win.inner.host_backdrop.get());
        assert!(win.inner.state.borrow().frames[0].glass_visual.is_none());
        ui.release_glass();
        assert!(ui.glass.borrow().is_none());
    }

    #[test]
    #[ignore = "xác minh trực quan GlassEffect trên nền sáng/tối bằng CreateBackdropBrush"]
    fn verify_gaussian_blur_interop_visual() {
        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
        };
        use windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};

        let ui = Ui::new().unwrap();
        let win = Win::<()>::new(&ui, false, |_| {}).unwrap();
        win.origin(80, 80, 1.0);
        // Khung lớn với dải sọc sáng bên trái và tối bên phải làm nền thử bên dưới.
        let mut kids = Vec::new();
        for i in 0..12 {
            let c = if i < 6 {
                match i % 3 {
                    0 => Color::rgb(0xffffff),
                    1 => Color::rgb(0x60b8ff),
                    _ => Color::rgb(0xff98c0),
                }
            } else {
                match i % 3 {
                    0 => Color::rgb(0x181c28),
                    1 => Color::rgb(0x285888),
                    _ => Color::rgb(0x783858),
                }
            };
            kids.push(Node::new(Kind::Space).size(40.0, 260.0).bg(c));
        }
        let bg_frame = Frame {
            id: Key::of("bg-stripes"),
            rect: RectF { x: 0.0, y: 0.0, w: 480.0, h: 260.0 },
            radius: [0.0; 4],
            fill: Fill::Color(Color::rgb(0x202020)),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.0,
            from: None,
            into: None,
            content: crate::node::row(kids).size(480.0, 260.0),
            enter: None,
            leave: None,
        };
        win.set(vec![bg_frame]);

        // Gắn trực tiếp lớp kính dùng đúng `GlassEffect` + `CreateBackdropBrush` + bo góc lên trên.
        let comp = ui.compositor();
        let src_param = CompositionEffectSourceParameter::Create(h!("source")).unwrap();
        let src_iface: IGraphicsEffectSource = src_param.cast().unwrap();
        let effect: IGraphicsEffect = GlassEffect {
            effect_id: CLSID_D2D1GaussianBlur,
            name: Mutex::new(HSTRING::from("PiluneGlassBlur")),
            blur_amount: GLASS_BLUR_AMOUNT,
            second: None, source: AgileReference::new(&src_iface).unwrap(),
        }
        .into();
        let factory = comp.CreateEffectFactory(&effect).unwrap();
        let effect_brush = factory.CreateBrush().unwrap();
        let backdrop = comp.CreateBackdropBrush().unwrap();
        effect_brush.SetSourceParameter(h!("source"), &backdrop).unwrap();

        let card = comp.CreateContainerVisual().unwrap();
        card.SetOffset(Vector3 { x: 40.0, y: 40.0, z: 0.0 }).unwrap();
        card.SetSize(Vector2 { x: 400.0, y: 180.0 }).unwrap();
        let geom = comp.CreateRoundedRectangleGeometry().unwrap();
        geom.SetSize(Vector2 { x: 400.0, y: 180.0 }).unwrap();
        geom.SetCornerRadius(Vector2 { x: 24.0, y: 24.0 }).unwrap();
        let clip = comp.CreateGeometricClipWithGeometry(&geom).unwrap();
        card.SetClip(&clip).unwrap();

        let blur_vis = comp.CreateSpriteVisual().unwrap();
        blur_vis.SetSize(Vector2 { x: 400.0, y: 180.0 }).unwrap();
        blur_vis.SetBrush(&effect_brush).unwrap();
        card.Children().unwrap().InsertAtBottom(&blur_vis).unwrap();

        let tint_vis = comp.CreateSpriteVisual().unwrap();
        tint_vis.SetSize(Vector2 { x: 400.0, y: 180.0 }).unwrap();
        let tint_brush = comp.CreateColorBrushWithColor(to_ui_color(Color::rgb(0x141820).alpha(0.62))).unwrap();
        tint_vis.SetBrush(&tint_brush).unwrap();
        card.Children().unwrap().InsertAtTop(&tint_vis).unwrap();

        win.inner.host_root.Children().unwrap().InsertAtTop(&card).unwrap();
        win.visible(true);

        let end = Instant::now() + Duration::from_millis(450);
        let mut msg = MSG::default();
        while Instant::now() < end {
            // SAFETY: Bơm hàng đợi tin để Composition dựng khung.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }

        // SAFETY: Chụp đúng vùng 480x260 của cửa sổ thử này.
        let px = unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, 480, 260);
            let old = SelectObject(mem, bmp.into());
            let _ = BitBlt(mem, 0, 0, 480, 260, Some(screen), 80, 80, SRCCOPY);
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 480,
                    biHeight: -260,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; 480 * 260 * 4];
            GetDIBits(mem, bmp, 0, 260, Some(px.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
            for p in px.as_chunks_mut::<4>().0 {
                p[3] = 255;
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            px
        };
        if let Ok(dir) = std::env::var("PILUNE_OUT") {
            let out = std::path::Path::new(&dir);
            let _ = std::fs::create_dir_all(out);
            crate::sample::save_png(
                &pilune_core::data::Bitmap { w: 480, h: 260, px: px.clone() },
                &out.join("glass-in-tree-blur.png"),
            )
            .unwrap();
        }
        // So sánh điểm ảnh trên vùng kính bên trái (trên sọc sáng) và bên phải (trên sọc tối).
        let at = |x: usize, y: usize| {
            let i = (y * 480 + x) * 4;
            (px[i + 2], px[i + 1], px[i])
        };
        let left_glass = at(140, 130);
        let right_glass = at(340, 130);
        println!("BLUR_CHECK left_glass={left_glass:?} right_glass={right_glass:?}");
        win.visible(false);
        assert!(
            left_glass.0 > right_glass.0 + 30,
            "Kính mờ phải sáng hơn hẳn trên nền sáng: left={left_glass:?} right={right_glass:?}"
        );
    }
}

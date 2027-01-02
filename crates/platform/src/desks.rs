//! Pilune's own workspaces on the real desktop. [`pilune_core::desks`] decides, this hides, shows and moves the windows.
//!
//! One thread does it all: it hears about windows from Windows, takes commands and shows everything again when it ends.
//! It rests while GlazeWM runs, so the two never hide the same window.

pub mod stage;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use pilune_core::color::Color;
use pilune_core::config::CursorJump;
use pilune_core::data::{Rect, WindowId, Workspace, WorkspaceRest};
use pilune_core::desks::{AppRules, Area, Desks, Fate, Place, Rules, Seen, Then, Tile};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, GetCurrentThreadId, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
    EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, EnumWindows, GA_ROOTOWNER, GUI_INMOVESIZE, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GWL_STYLE,
    GetAncestor, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
    HWND_TOP, IsIconic, IsWindow, IsWindowVisible, KillTimer, MSG, OBJID_WINDOW, PM_NOREMOVE, PeekMessageW, PostMessageW,
    PostThreadMessageW, SW_MAXIMIZE, SetCursorPos, WindowFromPoint, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer,
    SetWindowPos, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_TIMER, WS_EX_APPWINDOW, WS_THICKFRAME,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::outline::{Around, Outline};
use crate::screens::Screen;
use crate::{apps, arrange, cloak, ignore, raise, screens};

/// Held while Pilune's workspaces are on. The keyboard hook asks for it, also from the helper with administrator rights.
const ACTIVE: PCWSTR = w!("Local\\Pilune.Workspaces");
/// Held while the user has paused tiling and its keys.
const PAUSED: PCWSTR = w!("Local\\Pilune.Workspaces.Paused");
/// Held while keys without Alt resize the window.
const RESIZING: PCWSTR = w!("Local\\Pilune.Workspaces.Resizing");
/// GlazeWM holds this from its first moment, long before it answers on its socket.
const GLAZE: PCWSTR = w!("Global\\325d0ed7-7f60-4925-8d1b-aa287b26b218");
const TICK_MS: u32 = 500;
const HOVER_MS: u32 = 80;
/// Events come in bursts.
const SETTLE_MS: u32 = 40;
/// GlazeWM may only be restarting.
const GLAZE_GONE: Duration = Duration::from_secs(10);
/// After a window closes, Windows picks the next one itself, even from another workspace.
const CLOSED: Duration = Duration::from_millis(150);
/// A window hidden right after it was shown may still take the keyboard this much later.
const QUICK: Duration = Duration::from_millis(500);
/// A window that keeps coming back is left on screen.
const STRIKES: u8 = 3;
/// For this long after a switch the window just left may still have the keyboard.
const LEFT_MS: u32 = 300;
/// An app gets this long to take the place it was given.
const SETTLED: Duration = Duration::from_millis(150);
/// A window that will not take its place is asked this often, then left as it is for a while.
const TRIES: u8 = 4;
/// How long an app may take to tell its smallest size.
const LEAST_MS: u32 = 40;
const REST: Duration = Duration::from_secs(10);
/// The mouse has to pull a tile this far to take it out.
const PULL: i32 = 10;
const WM_WAKE: u32 = WM_APP + 1;

/// The workspaces, or why Pilune's own are off.
pub type Now = Result<Vec<Workspace>, WorkspaceRest>;

/// What the user can change while the workspaces run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// Only the primary display has workspaces.
    pub primary_only: bool,
    /// The display each empty workspace opens on.
    pub bound: [Option<usize>; pilune_core::desks::COUNT],
    /// Picking the workspace in use goes back to the one before.
    pub toggle: bool,
    /// `None` leaves windows where they are.
    pub rules: Option<Rules>,
    /// Optional overlay around the active window.
    pub border: Option<Color>,
    /// How thick the frame of the window in use is, in pixels at 100%. Windows itself draws one pixel.
    pub border_width: u16,
    pub jump: CursorJump,
    /// The window under the mouse gets the keyboard.
    pub follow: bool,
    pub apps: AppRules,
}

enum Cmd {
    Watch(Vec<(usize, Rect, bool)>, bool),
    Tile(Tile),
    Options(Box<Options>),
    Focus(usize),
    Send(usize),
    Back,
    Reveal(WindowId),
}

/// What the file holds: enough to show every window again and to put it back in its workspace.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Journal {
    desks: Desks,
    /// Hints for restarting the layout. The lifetime HWND property drives recovery.
    hidden: Vec<(WindowId, u32, u64)>,
}

impl Journal {
    /// `None` without a file. An error means that there is one, with windows in it that must not be forgotten.
    fn read(path: &Path) -> std::io::Result<Option<Self>> {
        let mut tries = 0;
        loop {
            match fs::read(path) {
                Ok(bytes) => {
                    let journal = serde_json::from_slice(&bytes);
                    if journal.is_err() {
                        // Nothing in it can be used, but it may help to find out what happened.
                        let _ = fs::rename(path, path.with_extension("broken"));
                    }
                    return Ok(journal.ok());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                // A virus scanner or a backup can hold it for a moment.
                Err(_) if tries < 10 => {
                    tries += 1;
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn write(&self, path: &Path) -> std::io::Result<()> {
        // Written next to it first, so a crash never leaves half a file.
        let new = path.with_extension("new");
        fs::write(&new, serde_json::to_vec(self)?)?;
        fs::rename(new, path)
    }
}

pub fn journal_path(local: &Path) -> PathBuf {
    local.join("workspaces.json")
}

// Raised before queuing manual work so a location event cannot retile it.
static MANUAL: AtomicBool = AtomicBool::new(false);

pub fn manual_layout() {
    MANUAL.store(true, Ordering::Release);
}

/// The engine that hides windows now, for [`leave`].
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

struct Live {
    thread_id: u32,
    quit: Arc<AtomicBool>,
    /// Ends when the engine has ended.
    done: Receiver<()>,
}

impl Live {
    fn leave(self, limit: Duration) {
        self.quit.store(true, Ordering::SeqCst);
        wake(self.thread_id);
        let _ = self.done.recv_timeout(limit);
    }
}

/// Show every window again because this process ends without dropping its [`Engine`]. Waits up to `limit`.
pub fn leave(limit: Duration) {
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(live) = live {
        live.leave(limit);
    }
}

/// Windows that a page of the pill holds now. The workspaces leave them alone.
static IN_PILL: Mutex<Vec<WindowId>> = Mutex::new(vec![]);

/// Tell the workspaces which windows a page of the pill holds. One that is released joins them again.
pub(crate) fn in_pill(ids: Vec<WindowId>) {
    *IN_PILL.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    if let Some(live) = LIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        wake(live.thread_id);
    }
}

pub(crate) fn in_drawer(id: WindowId) -> bool {
    let main = root(id);
    IN_PILL.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&w| w == id || root(w) == main)
}

fn wake(thread_id: u32) {
    // SAFETY: Posts a number to our own thread. If it has ended, Windows refuses.
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_WAKE, WPARAM(0), LPARAM(0));
    }
}

pub(crate) fn mutex_exists(name: PCWSTR) -> bool {
    // SAFETY: The name is a constant that ends in NUL, and the handle is closed at once.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            // It exists, but belongs to an app with administrator rights.
            Err(e) => e.code() == windows::Win32::Foundation::E_ACCESSDENIED,
        }
    }
}

/// Pilune's workspaces are on now.
pub fn active() -> bool {
    mutex_exists(ACTIVE)
}

pub fn paused() -> bool {
    mutex_exists(PAUSED)
}

pub fn resizing() -> bool {
    mutex_exists(RESIZING)
}

pub(crate) fn glaze_runs() -> bool {
    mutex_exists(GLAZE)
}

/// A name other processes of Pilune can look for.
pub(crate) struct Active(HANDLE);

impl Active {
    pub(crate) fn hold(name: PCWSTR) -> Option<Self> {
        // SAFETY: The name is a constant that ends in NUL. `Drop` closes the handle.
        unsafe { CreateMutexW(None, false, name) }.ok().map(Self)
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        // SAFETY: The handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct Engine {
    tx: Option<Sender<Cmd>>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// `emit` gets the workspaces, or why there are none.
    pub fn start(
        journal: PathBuf,
        options: Options,
        log: impl Fn(&str) + Send + 'static,
        stage: Option<stage::Output>,
        emit: impl Fn(Now) + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut owner = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if owner.is_some() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        crate::taskbar::begin_workspaces()?;
        let (tx, rx) = mpsc::channel();
        let (ready, id) = mpsc::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let (running, done) = mpsc::channel::<()>();
        let asked = quit.clone();
        let thread = thread::Builder::new().name("workspaces".into()).spawn(move || {
            let _running = running;
            screens::ensure_dpi_aware();
            let mut msg = MSG::default();
            // SAFETY: Makes this thread's message queue, so nothing posted from now on is lost.
            unsafe {
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let _ = ready.send(GetCurrentThreadId());
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut state = State::new(journal, options, Box::new(log), Box::new(emit));
                if let Some(send) = stage {
                    state.stage = Some(Box::new(stage::Stage::new(send)));
                    state.places.get_or_insert_with(Hooks::places);
                }
                state.run(&rx, &asked);
            }));
            if result.is_err() {
                crate::recovery::release();
            }
            cloak::disconnect();
            crate::taskbar::end_workspaces();
        })?;
        let thread_id = id.recv().map_err(|_| std::io::ErrorKind::BrokenPipe)?;
        *owner = Some(Live { thread_id, quit, done });
        Ok(Self { tx: Some(tx), thread_id, thread: Some(thread) })
    }

    fn tell(&self, cmd: Cmd) {
        if self.tx.as_ref().is_some_and(|tx| tx.send(cmd).is_ok()) {
            wake(self.thread_id);
        }
    }

    pub fn watch_stage(&self, edges: Vec<(usize, Rect, bool)>, desktop: bool) {
        self.tell(Cmd::Watch(edges, desktop));
    }

    pub fn focus(&self, desk: usize) {
        self.tell(Cmd::Focus(desk));
    }

    /// Move the window in use to this workspace.
    pub fn send(&self, desk: usize) {
        self.tell(Cmd::Send(desk));
    }

    pub fn back(&self) {
        self.tell(Cmd::Back);
    }

    pub fn tile(&self, what: Tile) {
        self.tell(Cmd::Tile(what));
    }

    pub fn options(&self, options: Options) {
        self.tell(Cmd::Options(options.into()));
    }

    /// Go to the workspace of a hidden window and bring it up. `false` when Pilune does not hide this window.
    pub fn reveal(&self, id: WindowId) -> bool {
        let ours = crate::recovery::wanted(id);
        if ours {
            self.tell(Cmd::Reveal(id));
        }
        ours
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.tx = None;
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(engine) = live.as_ref().filter(|e| e.thread_id == self.thread_id) {
            engine.quit.store(true, Ordering::Release);
            wake(self.thread_id);
            if matches!(engine.done.recv_timeout(Duration::from_millis(250)), Err(mpsc::RecvTimeoutError::Timeout)) {
                // Keep ownership reserved until restart. Never join an unresponsive COM caller on the UI thread.
                crate::recovery::emergency();
                return;
            }
            live.take();
            if let Some(t) = self.thread.take() { let _ = t.join(); }
        }
    }
}

thread_local! {
    /// Events since the last look. Windows calls back on the thread that set the hook.
    static EVENTS: RefCell<Vec<(u32, WindowId, u32)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, time: u32) {
    if object == OBJID_WINDOW.0 && child == CHILDID_SELF as i32 && !h.is_invalid() {
        let first = EVENTS.with_borrow_mut(|e| {
            // A moving window sends many of these.
            if event == EVENT_OBJECT_LOCATIONCHANGE && e.last().is_some_and(|l| (l.0, l.1) == (event, h.0 as WindowId)) {
                return false;
            }
            e.push((event, h.0 as WindowId, time));
            e.len() == 1
        });
        if first {
            // Windows calls this from inside `GetMessageW`, which then goes on waiting.
            // SAFETY: Posts a number to this very thread.
            unsafe {
                let _ = PostThreadMessageW(GetCurrentThreadId(), WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

struct Hooks(Vec<HWINEVENTHOOK>);

impl Hooks {
    fn install() -> Self {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        Self::on(&ranges)
    }

    /// Where windows are matters only for tiles, and there are many of these events.
    fn places() -> Self {
        Self::on(&[(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE)])
    }

    fn on(ranges: &[(u32, u32)]) -> Self {
        // SAFETY: The callback is static and runs in this thread's message loop, nothing is loaded into other apps.
        Self(ranges.iter().map(|&(a, b)| unsafe { SetWinEventHook(a, b, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT) }).collect())
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            // SAFETY: Set on this thread and removed once.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
    }
}

fn hwnd(id: WindowId) -> HWND {
    HWND(id as *mut c_void)
}

fn owner(id: WindowId) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: Only reads. A closed window gives 0.
    unsafe { GetWindowThreadProcessId(hwnd(id), Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// The main window a dialog belongs to, or the window itself.
fn root(id: WindowId) -> WindowId {
    // SAFETY: Only reads. A closed window gives an empty handle.
    let r = unsafe { GetAncestor(hwnd(id), GA_ROOTOWNER) };
    if r.is_invalid() { id } else { r.0 as WindowId }
}

fn foreground() -> WindowId {
    // SAFETY: Only reads.
    unsafe { GetForegroundWindow() }.0 as WindowId
}

/// Each main window with all visible windows that belong to it, itself included.
fn families() -> HashMap<WindowId, Vec<WindowId>> {
    unsafe extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        // SAFETY: Points to the map below for the length of the call.
        let all = unsafe { &mut *(all.0 as *mut HashMap<WindowId, Vec<WindowId>>) };
        // SAFETY: Only reads.
        if unsafe { IsWindowVisible(h) }.as_bool() {
            let id = h.0 as WindowId;
            all.entry(root(id)).or_default().push(id);
        }
        BOOL(1)
    }
    let mut all = HashMap::new();
    // SAFETY: `EnumWindows` ends before `all` goes away.
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM((&raw mut all) as isize));
    }
    all
}

/// The window to measure and move. Some apps own their main window with one nobody sees.
fn face(id: WindowId, seen: HWND) -> HWND {
    // SAFETY: Only reads.
    if unsafe { IsWindowVisible(hwnd(id)) }.as_bool() { hwnd(id) } else { seen }
}

/// The mouse or the keyboard is moving this window now.
fn in_hand(id: WindowId) -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: Only reads. `info` has the size it says.
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd(id), None);
        thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok() && info.flags.contains(GUI_INMOVESIZE)
    }
}

fn near(a: Rect, b: Rect) -> bool {
    // Windows rounds the edge it draws.
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() <= 1)
}

type Emit = Box<dyn Fn(Now)>;

/// A window was told to go somewhere.
struct Told {
    place: Place,
    tries: u8,
    at: Instant,
}

struct Drag {
    id: WindowId,
    from: Rect,
    zoomed: bool,
    /// Out of its tile.
    lifted: bool,
}

struct State {
    path: PathBuf,
    log: Box<dyn Fn(&str)>,
    emit: Emit,
    stage: Option<Box<stage::Stage>>,
    desks: Desks,
    options: Options,
    screens: Vec<Screen>,
    /// The window to move for each main window, when that is another one.
    faces: HashMap<WindowId, HWND>,
    /// Looked up once for each window.
    fates: HashMap<(WindowId, u32), Fate>,
    told: HashMap<WindowId, Told>,
    /// On their way to filling a display without workspaces.
    fill: HashSet<WindowId>,
    /// Windows a page of the pill holds, as of the last look.
    saved: RefCell<Vec<(WindowId, u32, u64)>>,
    requested: HashSet<(WindowId, usize)>,
    in_pill: Vec<WindowId>,
    /// Timer and last place of the mouse, while the keyboard follows it.
    hover: usize,
    mouse: (POINT, WindowId),
    /// The window the mouse was moved to, until the keyboard went there.
    moved_to: Option<WindowId>,
    outline: Outline,
    drag: Option<Drag>,
    /// A window the mouse just brought in from outside the workspaces, with the pointer and if it is maximized.
    landing: Option<(WindowId, (i32, i32), bool)>,
    /// The last window in use that was seen on the primary display without a workspace.
    entered: Option<WindowId>,
    /// Came to the front with the time of that, but had no keyboard yet.
    late: Option<(WindowId, u32)>,
    /// The display each window was on when it told its smallest size, and that size.
    leasts: HashMap<WindowId, (usize, (i32, i32))>,
    paused: Option<Active>,
    /// The window being resized with the keys.
    resizing: Option<(WindowId, Active)>,
    /// While tiling is on.
    places: Option<Hooks>,
    /// `None` while GlazeWM runs or hiding does not work.
    active: Option<Active>,
    broken: bool,
    glaze_seen: Option<Instant>,
    began: Instant,
    closed: Option<Instant>,
    /// Time of the last switch in Windows' own milliseconds. An older event is about the workspace before it.
    switched: u32,
    strikes: HashMap<WindowId, u8>,
    /// Hidden right after they were shown, see [`QUICK`].
    quick: HashMap<WindowId, Instant>,
    #[cfg(test)]
    only: Vec<WindowId>,
    last: Option<Now>,
    settle: usize,
    /// The file is there but cannot be read. It may list hidden windows, so it is left as it is.
    unread: bool,
}

impl State {
    fn new(path: PathBuf, options: Options, log: Box<dyn Fn(&str)>, emit: Emit) -> Self {
        // Left over from a crash that nothing cleaned up.
        crate::recovery::scan();
        let (journal, unread) = match Journal::read(&path) {
            Ok(journal) => (journal.unwrap_or_default(), false),
            Err(_) => (Journal::default(), true),
        };
        let mut desks = journal.desks.checked();
        desks.retain_windows(|id, pid| journal.hidden.iter().any(|&(h, p, start)| h == id && p == pid
            && crate::recovery::marked(id) && crate::drawer::window_pid_start(id) == Some((pid, start))));
        desks.rules(options.rules);
        desks.bind(options.bound);
        Self {
            path,
            log,
            emit,
            stage: None,
            desks,
            screens: vec![],
            faces: HashMap::new(),
            fates: HashMap::new(),
            told: HashMap::new(),
            fill: HashSet::new(),
            saved: RefCell::new(Vec::new()),
            requested: HashSet::new(),
            in_pill: vec![],
            hover: 0,
            mouse: Default::default(),
            moved_to: None,
            outline: Outline::default(),
            drag: None,
            landing: None,
            entered: None,
            late: None,
            leasts: HashMap::new(),
            paused: None,
            resizing: None,
            places: options.rules.map(|_| Hooks::places()),
            options,
            active: None,
            broken: false,
            glaze_seen: None,
            began: Instant::now(),
            closed: None,
            switched: 0,
            strikes: HashMap::new(),
            quick: HashMap::new(),
            #[cfg(test)]
            only: vec![],
            last: None,
            settle: 0,
            unread,
        }
    }

    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    /// Until the sender is gone or `quit` is set.
    fn run(mut self, rx: &Receiver<Cmd>, quit: &AtomicBool) {
        let _com = crate::icons::ComGuard::init();
        MANUAL.store(false, Ordering::Release);
        let _hooks = Hooks::install();
        // SAFETY: Thread timers without a window, removed below.
        let tick = unsafe { SetTimer(None, 0, TICK_MS, None) };
        if self.unread {
            self.give_up("cannot read the workspace file");
        }
        self.check_glaze();
        self.watch_mouse();
        let mut msg = MSG::default();
        // SAFETY: The loop of this thread's own queue.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message == WM_TIMER && msg.wParam.0 == tick {
                self.tick();
            } else {
                self.message(&msg);
            }
            loop {
                match rx.try_recv() {
                    Ok(cmd) if !quit.load(Ordering::SeqCst) => self.command(cmd),
                    Err(mpsc::TryRecvError::Empty) if !quit.load(Ordering::SeqCst) => break,
                    _ => {
                        // SAFETY: Removes the timer set above.
                        unsafe {
                            let _ = KillTimer(None, tick);
                        }
                        self.stop_settling();
                        self.show_all();
                        return;
                    }
                }
            }
            self.events();
        }
        self.show_all();
    }

    fn message(&mut self, msg: &MSG) {
        if msg.hwnd.is_invalid() && msg.message == stage::PEEK {
            if let Some(stage) = &self.stage {
                (stage.emit)(stage::Update::Peek((msg.wParam.0 != usize::MAX).then_some(msg.wParam.0)));
            }
        } else if msg.hwnd.is_invalid() && msg.message == stage::CLICK && self.stage.is_some() && self.active.is_some() {
            let at = POINT { x: msg.wParam.0 as i32, y: msg.lParam.0 as i32 };
            if let Some(i) = self.used_screens().iter().position(|s| {
                let r = s.info.rect;
                (r.x..r.x + r.w).contains(&at.x) && (r.y..r.y + r.h).contains(&at.y)
            }) && stage::blank(at) {
                let then = self.desks.desktop(i);
                self.switch(then);
            }
        } else if msg.message == WM_TIMER && msg.wParam.0 == self.settle {
            self.stop_settling();
            self.sync();
        } else if msg.message == WM_TIMER && self.hover != 0 && msg.wParam.0 == self.hover {
            if self.active.is_some() {
                self.hover();
            }
        } else {
            // SAFETY: A message this thread just took.
            unsafe { DispatchMessageW(msg) };
        }
    }

    fn later(&mut self) {
        if self.settle == 0 {
            // SAFETY: Thread timer without a window.
            self.settle = unsafe { SetTimer(None, 0, SETTLE_MS, None) };
        }
    }

    fn stop_settling(&mut self) {
        let id = std::mem::take(&mut self.settle);
        if id != 0 {
            // SAFETY: Set by `later`.
            unsafe {
                let _ = KillTimer(None, id);
            }
        }
    }

    fn tick(&mut self) {
        self.check_glaze();
        if self.active.is_none() {
            return;
        }
        if self.drag.as_ref().is_some_and(|d| !in_hand(d.id)) {
            // Its end went unheard.
            self.let_go();
        }
        // Win+Shift+arrow moves a window without an event of its own.
        let id = root(foreground());
        let moved = self.desks.holds(id) && self.display_of(id).is_some_and(|d| self.desks.display_of(id) != Some(d));
        let entered = self.options.primary_only && !self.desks.holds(id) && self.display_of(id) == Some(0);
        // Settings and windows left alone stay outside, so one look is enough.
        let entered = entered && self.entered.replace(id) != Some(id);
        if !entered && self.display_of(id) != Some(0) {
            self.entered = None;
        }
        let moved = moved && !self.requested.iter().any(|p| p.0 == id);
        if moved || entered || self.desks.astray().iter().any(|p| !self.requested.contains(p)) || self.displays_changed() {
            self.later();
        }
    }

    fn check_glaze(&mut self) {
        if !self.broken && crate::taskbar::show_requested() { return self.give_up("show all requested"); }
        if self.broken {
            return;
        }
        if glaze_runs() {
            self.glaze_seen = Some(Instant::now());
            if self.active.take().is_some() {
                (self.drag, self.paused, self.resizing) = (None, None, None);
                self.show_all();
            }
            self.tell(Err(WorkspaceRest::Glazewm));
        } else if self.active.is_none() && self.glaze_seen.is_none_or(|at| at.elapsed() >= GLAZE_GONE) {
            self.active = Active::hold(ACTIVE);
            self.strikes.clear();
            self.sync();
            // Put back after a restart, but the user may have gone on in a window from another workspace.
            let id = foreground();
            if crate::recovery::wanted(id) {
                let now = self.now();
                let then = self.desks.reveal(now, root(id)).unwrap_or_default();
                self.switch(then);
            }
        }
    }

    fn display_of(&self, id: WindowId) -> Option<usize> {
        // SAFETY: Only looks up the display.
        let m = unsafe { MonitorFromWindow(hwnd(id), MONITOR_DEFAULTTONEAREST) }.0 as isize;
        self.screens.iter().position(|s| s.handle == m)
    }

    fn displays_changed(&self) -> bool {
        screens::handles().is_some_and(|now| now.len() != self.screens.len() || self.screens.iter().any(|s| !now.contains(&s.handle)))
            || self.screens.iter().any(|s| screens::work_of(s.handle).is_some_and(|now| now != (s.info.rect, s.work)))
    }

    /// The displays that have workspaces. The primary one comes first.
    fn used_screens(&self) -> &[Screen] {
        if self.options.primary_only { &self.screens[..self.screens.len().min(1)] } else { &self.screens }
    }

    /// Look at the real windows and make them match.
    fn sync(&mut self) {
        if self.active.is_none() {
            return;
        }
        if self.screens.is_empty() || self.displays_changed() {
            match screens::screens() {
                Ok(list) if !list.is_empty() => {
                    self.screens = list;
                    // Every tile has a new place, also one that did not follow before.
                    self.told.clear();
                }
                // Between two display setups there may be none.
                _ => return self.later(),
            }
        }
        let keys: Vec<_> = self.used_screens().iter().map(|s| s.key.clone()).collect();
        self.desks.displays(self.now(), &keys);
        let area = |s: &Screen| Area { full: s.info.rect, work: s.work, scale: s.info.scale };
        self.desks.areas(self.used_screens().iter().map(area).collect());
        if let Some((id, time)) = self.late.take()
            && id == foreground()
        {
            self.fronted(id, time);
        }
        // An app that brings its window to the front, as for a link, makes Windows show it.
        // After one closes, Windows itself picks the next and does not care about workspaces.
        let picked = self.closed.is_some_and(|at| at.elapsed() < QUICK);
        let mut called = false;
        // SAFETY: Only reads the clock events are stamped with.
        let since = unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(self.switched);
        for id in crate::recovery::ours() {
            if owner(id).is_none() {
                crate::recovery::forget(id);
            } else if !cloak::is_hidden(id) {
                let main = root(id);
                if main == root(foreground()) && self.desks.is_elsewhere(main) && since > LEFT_MS && !picked && !self.is_quick(main) {
                    called = true;
                    crate::recovery::forget(id);
                    continue;
                }
                // Explorer restarted, or the app came back by itself.
                crate::recovery::forget(id);
                *self.strikes.entry(root(id)).or_default() += 1;
            }
        }
        self.desks.hand(self.drag.as_ref().map(|d| d.id));
        self.in_pill.clone_from(&IN_PILL.lock().unwrap_or_else(|e| e.into_inner()));
        // SAFETY: Only reads.
        let own = unsafe { GetCurrentProcessId() };
        let mut seen: Vec<Seen> = vec![];
        let before = std::mem::take(&mut self.faces);
        for h in apps::enumerate_app_windows(&[]) {
            let id = root(h.0 as WindowId);
            let Some(pid) = owner(id).filter(|&p| p != own || cfg!(test)) else { continue };
            if seen.iter().any(|s| s.id == id) || self.in_pill.contains(&id) {
                continue;
            }
            #[cfg(test)]
            if !self.only.contains(&id) {
                continue;
            }
            // News from a chat app is no window to work in. It would take the keyboard from the one in use.
            if !self.desks.holds(id) && apps::notification_popup(h) {
                continue;
            }
            let fate = *self.fates.entry((id, pid)).or_insert_with(|| ignore::fate(id, pid, &self.options.apps));
            if fate.ignored {
                continue;
            }
            let Some(display) = self.display_of(h.0 as WindowId) else { continue };
            // A display without workspaces has no number the desks know.
            let display = if display < self.used_screens().len() { display } else { usize::MAX };
            let face = face(id, h);
            if let Some(stage) = &mut self.stage && display != usize::MAX {
                if crate::recovery::wanted(face.0 as WindowId) && !apps::current_desktop(face) { continue; }
                stage.apps.entry((id, pid)).or_insert_with(|| stage::identity(face, pid));
            }
            if face != hwnd(id) {
                self.faces.insert(id, face);
            }
            // SAFETY: Only reads.
            let (minimized, style) = unsafe { (IsIconic(face).as_bool(), GetWindowLongPtrW(face, GWL_STYLE) as u32) };
            let rect = arrange::visible(face).unwrap_or_default();
            seen.push(Seen { id, pid, display, minimized, zoomed: arrange::zoomed(face), fixed: style & WS_THICKFRAME.0 == 0, rect, float: fate.float, desk: fate.desk, least: self.least(id, face, display, minimized) });
        }
        // The list runs from front to back, and what comes in last counts as last used.
        seen.reverse();
        let now = self.now();
        // SAFETY: Only reads.
        let alive = |id, pid| unsafe { IsWindow(Some(hwnd(id))) }.as_bool() && owner(id) == Some(pid);
        // Many apps only hide their window when it is closed, and go on in the tray.
        // SAFETY: Only reads.
        let visible = |id| unsafe { IsWindowVisible(before.get(&id).copied().unwrap_or(hwnd(id))) }.as_bool();
        self.fates.retain(|&(id, pid), _| alive(id, pid));
        self.leasts.retain(|id, _| owner(*id).is_some());
        let (fates, in_pill) = (&self.fates, &self.in_pill);
        let front = root(foreground());
        let known = self.desks.holds(front);
        let starting = self.stage.is_some() && self.last.is_none();
        let keep = |id, pid| alive(id, pid) && visible(id) && !in_pill.contains(&id) && fates.get(&(id, pid)).is_none_or(|f| !f.ignored);
        if let Some(stage) = &mut self.stage {
            stage.apps.retain(|key, _| fates.contains_key(key));
            self.desks.sync_stage(now, &seen, keep, &stage.apps);
            if starting { self.desks.used(front); }
        } else {
            self.desks.sync(now, &seen, keep);
        }
        self.fill.extend(self.desks.arrived());
        if let Some((id, at, zoomed)) = self.landing.take()
            && self.desks.lift(id)
        {
            self.desks.drop_at(now, id, at, zoomed);
        }
        for (id, face) in before {
            if self.desks.holds(id) {
                self.faces.entry(id).or_insert(face);
            }
        }
        // A rule opened it in another workspace. The user just opened it, so go there.
        // A known one may only still have the keyboard from the workspace just left.
        let elsewhere = if known && !called { None } else { self.desks.reveal(now, front) };
        if self.stage.is_some() && elsewhere.is_some() {
            // This activation already handled the new window. Do not replay it on the next sync.
            self.desks.clear_opened();
        }
        match elsewhere.or_else(|| self.desks.opened(now, front)) {
            Some(then) => self.switch(then),
            None => self.apply(Then::default()),
        }
    }

    fn command(&mut self, cmd: Cmd) {
        if self.active.is_none() {
            if let Cmd::Options(options) = cmd {
                self.set_options(*options);
            }
            return;
        }
        // An edge subscription does not need a fresh enumeration.
        if !matches!(cmd, Cmd::Watch(..)) {
            // A window opened a moment ago has to be known before the switch.
            self.sync();
        }
        let now = self.now();
        let then = match cmd {
            Cmd::Watch(edges, desktop) => {
                if let Some(stage) = &mut self.stage { stage.watch(edges, desktop); }
                return;
            }
            Cmd::Tile(what) => return self.tile(what),
            Cmd::Options(options) => return self.set_options(*options),
            Cmd::Focus(n) => self.desks.pick(now, n, self.options.toggle),
            Cmd::Send(n) => self.desks.send(now, root(foreground()), n),
            Cmd::Back => self.desks.back(now),
            Cmd::Reveal(id) => match self.desks.reveal(now, root(id)) {
                Some(then) => then,
                None => Then { front: Some(id), desktop: false },
            },
        };
        self.switch(then);
    }

    fn set_options(&mut self, options: Options) {
        self.places = (options.rules.is_some() || self.stage.is_some()).then(|| self.places.take().unwrap_or_else(Hooks::places));
        if self.options.apps != options.apps {
            self.fates.clear();
        }
        self.desks.rules(options.rules);
        self.desks.bind(options.bound);
        MANUAL.store(false, Ordering::Release);
        self.options = options;
        (self.drag, self.paused, self.resizing) = (None, None, None);
        self.told.clear();
        self.watch_mouse();
        self.sync();
    }

    fn tile(&mut self, what: Tile) {
        let front = foreground();
        let id = root(front);
        // SAFETY: Only reads.
        let own = owner(id) == Some(unsafe { GetCurrentProcessId() });
        match what {
            Tile::Pause => {
                if MANUAL.swap(false, Ordering::AcqRel) { self.told.clear(); self.sync(); return; }
                self.paused = if self.paused.is_some() { None } else { Active::hold(PAUSED) };
                (self.drag, self.resizing) = (None, None);
                self.told.clear();
                self.sync();
            }
            Tile::Close if self.desks.holds(id) && !own => {
                // SAFETY: Only asks, as a click on the X does. A dialog in front closes by itself.
                unsafe {
                    let _ = PostMessageW(Some(hwnd(front)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            Tile::Minimize if self.desks.holds(id) => apps::minimize(self.face(id).0 as WindowId),
            Tile::Close | Tile::Minimize => {}
            Tile::Resizing(on) => {
                let start = on && self.resizing.is_none() && self.options.rules.is_some() && self.desks.holds(id);
                self.resizing = Active::hold(RESIZING).filter(|_| start).map(|a| (id, a));
            }
            Tile::Redraw => {
                self.told.clear();
                self.sync();
            }
            Tile::Manage => {
                if let Some(pid) = owner(id).filter(|_| !own) {
                    self.fates.insert((id, pid), Fate::default());
                }
                self.sync();
            }
            _ => {
                let now = self.now();
                // A new wish counts, also for a window that did not follow the last one.
                self.told.clear();
                match self.desks.tile(now, id, what) {
                    then if then == Then::default() => self.apply(then),
                    then => self.switch(then),
                }
            }
        }
    }

    fn face(&self, id: WindowId) -> HWND {
        self.faces.get(&id).copied().unwrap_or(hwnd(id))
    }

    /// The workspaces with the windows other parts of Pilune know.
    fn list(&self) -> Vec<Workspace> {
        let mut all = self.desks.list();
        for id in all.iter_mut().flat_map(|w| &mut w.windows) {
            *id = self.face(*id).0 as WindowId;
        }
        all
    }

    /// The place of a window that fills a display without workspaces. `None` when it is not there or already covers it.
    fn whole(&self, id: WindowId) -> Option<Rect> {
        let h = self.face(id);
        if self.desks.holds(id) || owner(id).is_none() || arrange::zoomed(h) {
            return None;
        }
        let display = self.display_of(h.0 as WindowId).filter(|&d| d >= self.used_screens().len())?;
        let (screen, now) = (&self.screens[display], arrange::visible(h)?);
        let full = screen.info.rect;
        if now.w >= full.w && now.h >= full.h {
            return None;
        }
        self.desks.alone(Area { full, work: screen.work, scale: screen.info.scale })
    }

    /// The size this window needs at least. Each is asked once per display, because its scale matters.
    fn least(&mut self, id: WindowId, face: HWND, display: usize, minimized: bool) -> (i32, i32) {
        let known = self.leasts.get(&id).copied();
        if let Some((_, least)) = known.filter(|k| k.0 == display || minimized) {
            return least;
        }
        if minimized || display == usize::MAX || self.options.rules.is_none() {
            return (0, 0);
        }
        let least = arrange::least(face, LEAST_MS).unwrap_or_default();
        self.leasts.insert(id, (display, least));
        least
    }

    /// It did not get as small as its tile. An app may have been too busy to say so, or only shows it by staying large.
    fn too_large(&mut self, id: WindowId, h: HWND, tile: Rect, last: bool) {
        let (Some(now), Some((_, known))) = (arrange::visible(h), self.leasts.get(&id).copied()) else { return };
        if now.w <= tile.w + 1 && now.h <= tile.h + 1 {
            return;
        }
        let Some(told) = arrange::least(h, 2 * LEAST_MS) else { return };
        let needs = |told: i32, now: i32, tile: i32| if last && now > tile + 1 { now } else { told.min(now) };
        let least = (needs(told.0, now.w, tile.w).max(known.0), needs(told.1, now.h, tile.h).max(known.1));
        if let Some(k) = self.leasts.get_mut(&id) {
            k.1 = least;
        }
    }

    /// Bring every tile to its place, also in workspaces that are hidden, so a switch shows them in place.
    fn place(&mut self) {
        if self.paused.is_some() || MANUAL.load(Ordering::Acquire) {
            self.fill.clear();
            return;
        }
        let mut places = self.desks.places();
        for id in self.fill.clone() {
            // Its size counts from where the mouse lets go of it. That brings a look of its own.
            if in_hand(self.face(id).0 as WindowId) {
                continue;
            }
            match self.whole(id) {
                Some(r) => places.push((id, Place::At(r))),
                None => {
                    self.fill.remove(&id);
                }
            }
        }
        self.told.retain(|id, _| places.iter().any(|p| p.0 == *id));
        for (id, place) in places {
            if in_drawer(id) || MANUAL.load(Ordering::Acquire) { continue; }
            let h = self.face(id);
            if self.drag.as_ref().is_some_and(|d| d.id == id) || owner(id).is_none() {
                continue;
            }
            let zoomed = arrange::zoomed(h);
            let there = match place {
                Place::At(r) => !zoomed && arrange::visible(h).is_some_and(|now| near(now, r)),
                Place::Zoomed => zoomed,
            };
            if there {
                self.fill.remove(&id);
                continue;
            }
            // Moving it now would fight with the mouse. Letting go brings another look.
            if in_hand(h.0 as WindowId) {
                continue;
            }
            let told = self.told.get(&id).filter(|t| t.place == place);
            let tries = match told {
                Some(t) if t.at.elapsed() < SETTLED => {
                    self.later();
                    continue;
                }
                Some(t) if t.tries >= TRIES && (t.at.elapsed() < REST || self.fill.contains(&id)) => {
                    self.fill.remove(&id);
                    continue;
                }
                Some(t) if t.tries >= TRIES => 0,
                Some(t) => t.tries,
                None => 0,
            };
            if let Place::At(r) = place
                && !zoomed
                && tries > 0
            {
                self.too_large(id, h, r, tries + 1 == TRIES);
            }
            self.told.insert(id, Told { place, tries: tries + 1, at: Instant::now() });
            self.later();
            match place {
                Place::Zoomed => arrange::show(h, SW_MAXIMIZE),
                // Its edges differ while it is maximized, so it is measured again after this.
                Place::At(_) if zoomed => arrange::show(h, SW_SHOWNOACTIVATE),
                Place::At(r) => {
                    let Some(to) = arrange::fit(h, r) else { continue };
                    if !arrange::set(h, to) && windows::core::Error::from_thread().code() == E_ACCESSDENIED {
                        // It runs with administrator rights.
                        self.desks.refuses(id);
                        self.fill.remove(&id);
                    }
                }
            }
        }
    }


    /// The window that gets the frame when this one is in use: a window of the workspaces, its dialog in front of it, or one
    /// of Pilune's own such as Settings. Not the bar, menus or windows left alone.
    fn framed(&self, front: WindowId) -> Option<HWND> {
        let h = hwnd(front);
        // `root` stops at a dialog that is no popup, although it has an owner.
        // SAFETY: Only reads. Windows does not let owners form a circle.
        let owner_of = |&id: &WindowId| unsafe { GetWindow(hwnd(id), GW_OWNER) }.ok().filter(|o| !o.is_invalid()).map(|o| root(o.0 as WindowId));
        if let Some(id) = std::iter::successors(Some(root(front)), owner_of).find(|&id| self.desks.holds(id)) {
            let face = self.face(id);
            return Some(face);
        }
        // SAFETY: Only reads.
        let (own, style) = unsafe { (GetCurrentProcessId(), GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
        (owner(front) == Some(own) && style & WS_EX_APPWINDOW.0 != 0).then_some(h)
    }

    /// Draw the thick frame around the window in use, as long as it is on screen and does not fill it.
    fn outline(&mut self) {
        let around = || {
            let color = self.options.border.filter(|_| self.active.is_some())?;
            let front = foreground();
            let h = self.framed(front)?;
            // SAFETY: Only reads.
            let gone = unsafe { IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() };
            if gone || cloak::is_hidden(h.0 as WindowId) || arrange::zoomed(h) {
                return None;
            }
            let screen = &self.screens[self.display_of(h.0 as WindowId)?];
            let (at, full) = (arrange::visible(h)?, screen.info.rect);
            if at.w >= full.w && at.h >= full.h {
                return None;
            }
            Some((Around { window: h, at, room: screen.work, scale: screen.info.scale }, color))
        };
        match around() {
            Some((around, color)) => self.outline.show(around, color, self.options.border_width.max(1)),
            None => self.outline.hide(),
        }
    }

    /// Floating windows stay in front of the tiles.
    fn lift_floating(&self) {
        for id in self.desks.floating() {
            if in_drawer(id) { continue; }
            // SAFETY: Only changes the order of windows. An app that hangs does not hold this up.
            unsafe {
                let _ = SetWindowPos(self.face(id), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }

    fn grab(&mut self, id: WindowId) {
        if self.options.rules.is_none() || self.paused.is_some() {
            return;
        }
        let main = root(id);
        let h = self.face(main);
        if h.0 as WindowId != id {
            return;
        }
        // Also one from outside the workspaces, because it may come in.
        if let Some(from) = arrange::visible(h) {
            self.drag = Some(Drag { id: main, from, zoomed: arrange::zoomed(h), lifted: false });
        }
    }

    /// The window in hand moved or changed size.
    fn pull(&mut self) {
        let Some(d) = &self.drag else { return };
        let Some(now) = arrange::visible(self.face(d.id)).filter(|_| !d.lifted) else { return };
        // Windows makes a maximized window small again when it is pulled off.
        let moved = d.zoomed && !arrange::zoomed(self.face(d.id))
            || (now.w, now.h) == (d.from.w, d.from.h) && (now.x - d.from.x).abs().max((now.y - d.from.y).abs()) >= PULL;
        if !moved {
            return;
        }
        let id = d.id;
        let lifted = self.desks.lift(id);
        if let Some(d) = &mut self.drag {
            d.lifted = lifted;
        }
        if lifted {
            self.apply(Then::default());
        }
    }

    fn let_go(&mut self) {
        let Some(d) = self.drag.take() else { return };
        let h = self.face(d.id);
        self.told.remove(&d.id);
        let outside = !self.desks.holds(d.id);
        if d.lifted || outside {
            let mut at = POINT::default();
            // SAFETY: Only writes the point. On a locked screen it stays where the window is.
            if unsafe { GetCursorPos(&mut at) }.is_err()
                && let Some(r) = arrange::visible(h)
            {
                at = POINT { x: r.x + r.w / 2, y: r.y + r.h / 2 };
            }
            let (now, at, zoomed) = (self.now(), (at.x, at.y), arrange::zoomed(h));
            if outside {
                self.landing = Some((d.id, at, zoomed));
            } else {
                self.desks.drop_at(now, d.id, at, zoomed);
            }
        } else if let Some(r) = arrange::visible(h).filter(|r| (r.w, r.h) != (d.from.w, d.from.h) && !arrange::zoomed(h)) {
            self.desks.stretched(d.id, r);
        }
        self.sync();
    }

    fn switch(&mut self, then: Then) {
        if then == Then::default() {
            return;
        }
        // SAFETY: Only reads the clock events are stamped with.
        self.switched = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
        self.strikes.clear();
        self.apply(then);
        self.jump(then.front);
    }

    /// Take the mouse pointer along to where the user goes.
    fn jump(&self, to: Option<WindowId>) {
        let Some(screen) = self.screens.get(self.desks.display()) else { return };
        let mut at = POINT::default();
        // SAFETY: Only writes the point. On a locked screen there is none.
        if self.options.jump == CursorJump::Off || unsafe { GetCursorPos(&mut at) }.is_err() {
            return;
        }
        let inside = |r: Rect| (r.x..r.x + r.w).contains(&at.x) && (r.y..r.y + r.h).contains(&at.y);
        let window = to.filter(|_| self.options.jump == CursorJump::Window).and_then(|id| {
            // Its tile, because the window may still be on its way.
            let tile = self.desks.places().into_iter().find_map(|(w, place)| match place {
                Place::At(r) if w == id => Some(r),
                _ => None,
            });
            tile.or_else(|| arrange::visible(self.face(id)))
        });
        let r = window.unwrap_or(screen.info.rect);
        if !inside(r) {
            // SAFETY: Only moves the pointer.
            let _ = unsafe { SetCursorPos(r.x + r.w / 2, r.y + r.h / 2) };
        }
    }

    /// Look where the mouse is a few times a second, as long as the user wants the keyboard to follow it.
    fn watch_mouse(&mut self) {
        // SAFETY: Thread timers without a window. The one removed was set here.
        unsafe {
            if self.options.follow && self.hover == 0 {
                self.hover = SetTimer(None, 0, HOVER_MS, None);
            } else if !self.options.follow && self.hover != 0 {
                let _ = KillTimer(None, std::mem::take(&mut self.hover));
            }
        }
    }

    /// The keyboard goes to the window the mouse was moved to and rests on.
    fn hover(&mut self) {
        let mut at = POINT::default();
        // SAFETY: Only reads the pointer, the buttons and the window below.
        let (window, pressed) = unsafe {
            if GetCursorPos(&mut at).is_err() {
                return;
            }
            let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| GetAsyncKeyState(k.0.into()) < 0);
            (root(WindowFromPoint(at).0 as WindowId), pressed)
        };
        let (last, over) = std::mem::replace(&mut self.mouse, (at, window));
        // It rests for one round on a window it came to. Menus, Start and windows left alone keep the keyboard.
        let rests = over == window && self.moved_to == Some(window);
        if (last.x, last.y) != (at.x, at.y) {
            self.moved_to = Some(window);
        }
        if !rests || pressed || self.paused.is_some() || self.drag.is_some() {
            return;
        }
        self.moved_to = None;
        let front = root(foreground());
        if window != front && self.desks.holds(window) && self.desks.holds(front) {
            raise::ask(self.face(window).0 as WindowId, true);
        }
    }

    /// Show what belongs on screen, bring up the window to work in, then hide the rest. In this order the screen is never empty.
    fn apply(&mut self, then: Then) {
        let families = families();
        let away: Vec<WindowId> =
            self.desks.hidden().into_iter().map(|w| w.0).filter(|id| self.strikes.get(id).is_none_or(|&n| n < STRIKES)).collect();
        let hide: Vec<WindowId> = away.iter().filter_map(|id| families.get(id)).flatten().copied().collect();
        let keep: HashSet<WindowId> = hide.iter().copied().collect();
        let ours = crate::recovery::ours();
        let show: Vec<WindowId> = ours.iter().copied().filter(|id| !keep.contains(id)).collect();
        let (wait, hide): (Vec<WindowId>, Vec<WindowId>) =
            hide.into_iter().filter(|id| !ours.contains(id)).partition(|&id| cloak::is_landing(id));
        let hide: Vec<WindowId> = hide.into_iter().filter(|&id| !cloak::is_hidden(id)).collect();
        if !wait.is_empty() {
            self.later();
        }

        if (!show.is_empty() || !hide.is_empty() || !matches!(self.last, Some(Ok(_)))) && !self.save(ours.iter().chain(&hide)) {
            // Never hide a window that a crash would lose.
            return self.give_up("cannot write the workspace file");
        }
        self.place();
        for id in show {
            if let Err(e) = crate::recovery::set(id, false) {
                (self.log)(&format!("show {id:#x}: {e}"));
            }
        }
        self.bring_home();
        if let Some(id) = then.front {
            raise::ask(id, true);
        } else if then.desktop {
            raise::desktop();
        } else if hide.contains(&foreground()) {
            self.refocus();
        }
        self.quick.retain(|_, at| at.elapsed() < QUICK);
        let mut failed = None;
        for &id in &hide {
            if cloak::is_coming(id) {
                self.quick.insert(root(id), Instant::now());
            }
            let owner = crate::drawer::window_pid_start(id);
            if !self.saved.borrow().iter().any(|&(h, p, start)| h == id && owner == Some((p, start)))
                || in_drawer(id) || glaze_runs()
            {
                continue;
            }
            if let Err(e) = crate::recovery::set(id, true) {
                // A dialog may follow its main window without being asked.
                if !cloak::is_hidden(id) {
                    self.strikes.insert(root(id), STRIKES);
                    failed = Some(e);
                }
            }
        }
        if let Some(e) = failed {
            // A refused dialog must not leave its owner hidden without a reachable card.
            if self.stage.is_some() {
                for id in crate::recovery::ours() {
                    if self.strikes.get(&root(id)).is_some_and(|&n| n >= STRIKES) {
                        let _ = crate::recovery::set(id, false);
                    }
                }
            }
            (self.log)(&format!("hide: {e}"));
            if crate::recovery::ours().is_empty() && hide.len() > 1 {
                return self.give_up("Windows no longer hides windows for Pilune");
            }
        }
        self.outline();
        self.tell(Ok(self.list()));
    }

    /// The keyboard goes to the workspace on screen.
    fn refocus(&self) {
        match self.desks.front() {
            Some(id) => raise::ask(id, true),
            None => raise::desktop(),
        }
    }

    fn give_up(&mut self, why: &str) {
        (self.log)(why);
        self.broken = true;
        self.active = None;
        self.show_all();
        self.tell(Err(WorkspaceRest::Broken));
    }

    fn save<'a>(&self, hidden: impl Iterator<Item = &'a WindowId>) -> bool {
        if self.unread {
            return false;
        }
        let with_owner = |&id: &WindowId| {
            let (pid, start) = crate::drawer::window_pid_start(id)?;
            Some((id, pid, start))
        };
        let Some(hidden) = hidden.map(with_owner).collect::<Option<Vec<_>>>() else { return false };
        *self.saved.borrow_mut() = hidden.clone();
        Journal { desks: self.desks.clone(), hidden }.write(&self.path).is_ok()
    }

    /// Move windows that sit on another display than their workspace.
    fn bring_home(&mut self) {
        let mut list = self.desks.astray();
        pending_moves(&mut self.requested, &mut list);
        if list.is_empty() {
            return;
        }
        let screens: arrange::Screens = self.screens.iter().map(|s| (s.info.rect, s.info.scale)).collect();
        // It waits for apps to follow a change of scale.
        arrange::to_displays(&list, &screens);
    }

    fn show_all(&mut self) {
        self.outline.hide();
        if let Some(stage) = &mut self.stage {
            stage.watch(vec![], false);
            stage.publish(vec![]);
        }
        for id in crate::recovery::ours() {
            if owner(id).is_none() {
                crate::recovery::forget(id);
            } else if let Err(e) = crate::recovery::set(id, false) {
                (self.log)(&format!("show {id:#x}: {e}"));
            }
        }
        self.save(crate::recovery::ours().iter());
        crate::recovery::scan();
    }

    fn stage_columns(&self) -> Vec<stage::Column> {
        let mut columns = vec![stage::Column::default(); self.used_screens().len()];
        let cards = self.desks.cards(|id| {
            let face = self.face(id).0 as WindowId;
            self.strikes.get(&id).is_none_or(|&n| n < STRIKES)
                && crate::recovery::wanted(face) && cloak::hidden(face) == Some(true)
        });
        for (display, id, small) in cards {
            if let Some(column) = columns.get_mut(display) {
                column.cards.push((self.face(id).0 as WindowId, small));
            }
        }
        for id in self.desks.windows().filter(|&id| !self.desks.is_elsewhere(id)) {
            let Some(i) = self.desks.display_of(id).filter(|&i| i < columns.len()) else { continue };
            let face = self.face(id);
            // SAFETY: Only inspect an enumerated window.
            if columns[i].covered || unsafe { IsIconic(face) }.as_bool() || cloak::is_hidden(face.0 as WindowId) { continue; }
            let full = self.screens[i].info.rect;
            columns[i].covered |= arrange::zoomed(face) || arrange::visible(face).is_some_and(|r|
                r.x <= full.x && r.y <= full.y && r.x + r.w >= full.x + full.w && r.y + r.h >= full.y + full.h);
        }
        columns
    }

    fn tell(&mut self, now: Now) {
        if self.stage.is_some() {
            let columns = if now.is_ok() { self.stage_columns() } else { Vec::new() };
            if let Some(stage) = &mut self.stage { stage.publish(columns); }
        }
        if self.last.as_ref() != Some(&now) {
            self.last = Some(now.clone());
            (self.emit)(now);
        }
    }

    fn events(&mut self) {
        let mut events = EVENTS.take();
        events.retain(|e| !self.outline.is_part(hwnd(e.1)));
        if self.active.is_some() && self.in_pill != *IN_PILL.lock().unwrap_or_else(|e| e.into_inner()) {
            self.later();
        }
        if self.active.is_none() || events.is_empty() {
            return;
        }
        // Keys pressed in another window are meant for that one.
        if self.resizing.as_ref().is_some_and(|r| r.0 != root(foreground())) {
            self.resizing = None;
        }
        for (event, id, time) in events {
            match event {
                EVENT_SYSTEM_FOREGROUND => self.fronted(id, time),
                EVENT_SYSTEM_MOVESIZESTART => self.grab(id),
                EVENT_SYSTEM_MOVESIZEEND if self.drag.is_some() => self.let_go(),
                EVENT_OBJECT_LOCATIONCHANGE => {
                    if self.drag.as_ref().is_some_and(|d| self.face(d.id) == hwnd(id)) {
                        self.pull();
                    } else if self.desks.holds(root(id)) {
                        self.later();
                    }
                }
                EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_SYSTEM_MINIMIZESTART => {
                    if self.desks.holds(id) || self.faces.values().any(|&f| f == hwnd(id)) {
                        self.closed = Some(Instant::now());
                        self.later();
                    }
                }
                EVENT_OBJECT_SHOW => {
                    // Most of these are menus, tooltips and controls inside a window.
                    // SAFETY: Only reads.
                    if unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd(id)) }.is_err() || self.desks.holds(root(id)) {
                        self.later();
                    }
                }
                _ => self.later(),
            }
        }
        // At once, so the frame sticks to a window that is dragged or closed.
        self.outline();
    }

    fn is_quick(&self, main: WindowId) -> bool {
        self.quick.get(&main).is_some_and(|at| at.elapsed() < QUICK)
    }

    /// Another window came to the front.
    fn fronted(&mut self, id: WindowId, time: u32) {
        // It may be gone again, or be from before the last switch.
        let front = foreground();
        if front == 0 && self.desks.is_elsewhere(root(id)) {
            // Windows is still handing over the keyboard.
            self.late = Some((id, time));
            return self.later();
        }
        if id != front || (time.wrapping_sub(self.switched) as i32) < 0 {
            return;
        }
        let main = root(id);
        if !self.desks.holds(main) {
            return self.later();
        }
        // One that is being hidden right now does not count as called.
        let called = self.desks.is_elsewhere(main) && !cloak::is_coming(main);
        if !crate::recovery::wanted(id) && !crate::recovery::wanted(main) && !called {
            self.desks.used(main);
            if self.desks.is_tiled(main) {
                self.lift_floating();
            }
            self.outline();
            return self.tell(Ok(self.list()));
        }
        // It took the keyboard for the switch before the last one.
        if self.is_quick(main) {
            return self.refocus();
        }
        let then = if self.closed.is_some_and(|at| at.elapsed() < CLOSED) {
            let front = self.desks.front();
            Then { front, desktop: front.is_none() }
        } else {
            let now = self.now();
            self.desks.reveal(now, main).unwrap_or_default()
        };
        self.switch(then);
    }
}


fn pending_moves(requested: &mut HashSet<(WindowId, usize)>, list: &mut Vec<(WindowId, usize)>) {
    requested.retain(|pair| list.contains(pair));
    list.retain(|pair| requested.insert(*pair));
}

#[test]
fn a_stalled_move_is_not_repeated_until_the_destination_changes() {
    let mut requested = HashSet::new();
    for target in [2, 0] {
        for attempt in 0..50 {
            let mut moves = vec![(7, target)];
            pending_moves(&mut requested, &mut moves);
            assert_eq!(moves.len(), usize::from(attempt == 0));
        }
    }
}

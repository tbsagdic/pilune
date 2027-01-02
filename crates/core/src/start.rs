//! Start: ô tìm, app ghim, dự án, file gần đây, tất cả ứng dụng.

use std::collections::{HashMap, HashSet};

use crate::app::{App, Open};
use crate::config::{AppGroup, Edit};
use crate::data::{FileHit, Installed, MonitorId, Ms, Pic, Repo, TimerKind, Unix};
use crate::msg::{Action, Card, ControlPage, Effect, Event, Nav, Place, RepoIn, Sys, Tab, Verb};
use crate::pill::FEEDBACK_MS;
use crate::search::{self, Found, Setting, Source};
use crate::settings;
use crate::widget;
use crate::windows_pages;

/// Gõ ít hơn chừng này chữ thì chưa tìm file.
const FIND_FROM: usize = 2;
/// Dừng gõ từng này thì mới tìm file, vì tìm file chậm hơn hẳn.
const TYPE_PAUSE_MS: Ms = 80;
const ICONS_KEPT_MS: Ms = 15_000;
const NEW_APP_SECS: Unix = 3 * 86_400;
const HOME_ROWS: usize = 4;

// A NUL cannot be part of a Windows path or an AppUserModelID.
pub const ACCOUNT_MENU: &str = "\0account";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Picture {
    #[default]
    Windows,
    Custom,
    Initials,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Home,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Folder {
    Open(usize),
    Pick(String),
    Join(usize, usize),
    Take(String),
    Rename,
    Draft(String),
    Save,
}

/// Trạng thái của Start. Có chữ trong ô tìm thì hiện `found`, không thì hiện `view`.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub display: String,
    pub bounds: (f32, f32),
    pub custom: Option<(f32, f32)>,
    /// Size under the pointer while an edge is being dragged, before it is saved.
    pub sizing: Option<(f32, f32)>,
    pub grid: bool,
    pub decimal_point: bool,
    pub windows_build: Option<u32>,
    pub view: View,
    pub query: String,
    /// Tăng mỗi lần Pilune tự đổi `query`, để ô tìm biết phải thay chữ đang có trong ô.
    pub refill: u32,
    pub found: Vec<Found>,
    pub(crate) command: Option<search::Command>,
    /// Ô đang chọn: vị trí trong `found`, hoặc trong [`cells`]. `None` khi vừa mở, chưa dùng mũi tên.
    pub picked: Option<usize>,
    /// Tăng mỗi lần phải cuộn tới `letter` hoặc `picked`.
    pub reveal: u32,
    pub letter: Option<char>,
    /// App đang mở menu bấm phải. Menu nằm đè lên Start, Start vẫn mở.
    pub menu: Option<String>,
    pub picture: Option<Pic>,
    pub picture_source: Picture,
    /// Khởi động lại hoặc tắt máy đã bấm một lần, chờ bấm lần hai.
    pub confirm: Option<Sys>,
    /// Chiều cao màn hình đang mở Start, để biết đủ chỗ cho những phần nào.
    pub room: f32,

    /// Mọi app trên máy, xếp theo tên tiếng Việt.
    pub apps: Vec<Installed>,
    /// App ghim còn cài trên máy, theo thứ tự trong cấu hình.
    pub pinned: Vec<String>,
    pub folders: Vec<AppGroup>,
    pub folder: Option<usize>,
    pub moving: Option<String>,
    pub pin_drag: Option<(usize, usize, Option<Ms>)>,
    pub rename: Option<String>,
    /// App ẩn khỏi "Tất cả" và tìm kiếm, đồng bộ từ `config.start.hidden`.
    pub hidden: Vec<String>,
    /// Trang chính chỉ hiện app đã ghim, đồng bộ từ `config.start.pinned_only`.
    pub pinned_only: bool,
    /// Dùng gần nhất đứng trước. Trang chính hiện bốn cái đầu.
    pub repos: Vec<Repo>,
    pub recent: Vec<FileHit>,
    /// Icon đã nạp, theo `Installed::id`. Bỏ hết 15 giây sau khi đóng Start.
    pub icons: HashMap<String, Pic>,

    /// Icon đã hỏi, kể cả app không có icon, để không hỏi lại mãi.
    asked: HashSet<String>,
    /// Số của lần tìm file mới nhất.
    turn: u32,
    files: Vec<FileHit>,
    find_at: Option<Ms>,
    drop_icons_at: Option<Ms>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    App(String),
    Repo(usize),
    File(usize),
}

impl Start {
    pub fn folder_of(&self, id: &str) -> Option<usize> {
        self.folders.iter().position(|g| g.apps.len() >= 2 && g.apps.iter().any(|a| a == id))
    }

    // Flat pins remain the source of truth for search, icons and uninstalled apps.
    pub fn columns(&self) -> usize {
        self.custom.map_or(6, |(w, _)| ((w - 24.) / 100.).floor().clamp(4., 12.) as usize)
    }

    pub fn pin_target(&self, now: Ms) -> Option<(usize, usize, bool)> {
        let (from, to, hold) = self.pin_drag?;
        (from != to).then_some((from, to, self.folder.is_none() && hold.is_some_and(|at| now >= at)))
    }

    pub fn tiles(&self) -> Vec<&String> {
        if let Some(i) = self.folder {
            return self.folders[i].apps.iter().collect();
        }
        self.pinned.iter().filter(|id| self.folder_of(id).is_none_or(|i| self.folders[i].apps[0] == **id)).collect()
    }

    pub(crate) fn leave_folder(&mut self) {
        self.folder = None;
        self.moving = None;
        self.pin_drag = None;
        self.rename = None;
        self.picked = None;
        self.refill += 1;
    }

    fn cell_key<'a>(&'a self, cell: &'a Cell) -> (std::mem::Discriminant<Cell>, &'a str) {
        let key = match cell {
            Cell::App(id) => id,
            Cell::Repo(i) => &self.repos[*i].path,
            Cell::File(i) => &self.recent[*i].path,
        };
        (std::mem::discriminant(cell), key)
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|h| h == id)
    }

    pub fn visible_apps(&self) -> impl Iterator<Item = &Installed> {
        self.apps.iter().filter(|a| !a.loose && !self.is_hidden(&a.id))
    }
}

/// Số dự án và số file hiện ở trang chính. Màn hình thấp thì bỏ file trước, rồi tới dự án.
pub fn home_counts(s: &Start) -> (usize, usize) {
    if s.pinned_only || s.folder.is_some() || s.moving.is_some() {
        return (0, 0);
    }
    // Số đo lấy từ mockup: ô tìm và hàng dưới, tiêu đề và lưới app ghim, dự án, file.
    let half = |n: usize| n.div_ceil(2) as f32;
    let (repos, files) = (s.repos.len().min(HOME_ROWS), s.recent.len().min(HOME_ROWS));
    let pins = 24.0 + s.tiles().len().div_ceil(s.columns()) as f32 * 88.0;
    let repo_h = if repos == 0 { 0.0 } else { 38.0 + half(repos) * 66.0 - 8.0 };
    let file_h = if files == 0 { 0.0 } else { 38.0 + half(files) * 54.0 - 8.0 };
    let left = s.room - 24.0 - 136.0 - pins;
    if s.room == 0.0 || repo_h + file_h <= left {
        (repos, files)
    } else if repo_h <= left {
        (repos, 0)
    } else {
        (0, 0)
    }
}

/// Các ô của trang đang hiện, từ trên xuống, kèm hàng và cột. App ghim sáu cột, còn lại hai cột.
pub fn cells(s: &Start) -> Vec<(u16, u16, Cell)> {
    let mut out = Vec::new();
    if s.view == View::All {
        let mut at = (0, 0);
        let mut group = None;
        for app in s.visible_apps() {
            let l = letter(&app.name);
            if group.replace(l).is_some_and(|g| g != l) && at.1 != 0 {
                at = (at.0 + 1, 0);
            }
            out.push((at.0, at.1, Cell::App(app.id.clone())));
            let cols = if s.grid { 6 } else { 2 };
            at = if at.1 + 1 < cols { (at.0, at.1 + 1) } else { (at.0 + 1, 0) };
        }
        return out;
    }
    let (repos, files) = home_counts(s);
    let mut row = 0;
    let mut add = |cols: usize, cells: Vec<Cell>| {
        let rows = cells.len().div_ceil(cols) as u16;
        out.extend(cells.into_iter().enumerate().map(|(i, c)| (row + (i / cols) as u16, (i % cols) as u16, c)));
        row += rows;
    };
    add(s.columns(), s.tiles().into_iter().cloned().map(Cell::App).collect());
    add(2, (0..repos).map(Cell::Repo).collect());
    add(2, (0..files).map(Cell::File).collect());
    out
}

/// Xếp theo tên tiếng Việt, Đ đứng ngay sau D.
pub(crate) fn sort(apps: &mut [Installed]) {
    apps.sort_by_cached_key(|a| {
        let l = letter(&a.name);
        let rank = if l == 'Đ' { ('D' as u32) * 2 + 1 } else { (l as u32) * 2 };
        (rank, search::bare(&a.name), a.name.clone())
    });
}

/// Chữ cái để nhóm trong "Tất cả ứng dụng": Đ riêng, số và ký hiệu là '#'.
pub fn letter(name: &str) -> char {
    let first = name.trim_start().chars().next().unwrap_or('#');
    if matches!(first, 'đ' | 'Đ') {
        return 'Đ';
    }
    let plain = search::bare(&first.to_string()).chars().next().unwrap_or('#');
    if plain.is_ascii_alphabetic() { plain.to_ascii_uppercase() } else { '#' }
}

/// Cài trong ba ngày qua: có chấm cạnh tên.
pub fn is_new(app: &Installed, now: Unix) -> bool {
    app.since.is_some_and(|t| now - t < NEW_APP_SECS)
}

/// Ô gần nhất theo hướng mũi tên. Mỗi hàng có số cột riêng, nên so vị trí theo tỉ lệ chiều ngang.
fn step(cells: &[(u16, u16, Cell)], view: View, from: Option<usize>, nav: Nav) -> Option<usize> {
    let Some(from) = from.filter(|&i| i < cells.len()) else {
        return (nav == Nav::Down && !cells.is_empty()).then_some(0);
    };
    let x = |c: &(u16, u16, Cell)| {
        let cols = if view == View::Home && matches!(c.2, Cell::App(_)) { 6.0 } else { 2.0 };
        (f32::from(c.1) + 0.5) / cols
    };
    let (row, here) = (cells[from].0, x(&cells[from]));
    let side = |i: Option<usize>| i.filter(|&i| cells.get(i).is_some_and(|c| c.0 == row)).or(Some(from));
    let target = match nav {
        Nav::Left => return side(from.checked_sub(1)),
        Nav::Right => return side(Some(from + 1)),
        // Lên từ hàng đầu thì trở lại ô tìm.
        Nav::Up if row == 0 => return None,
        Nav::Up => row - 1,
        _ => row + 1,
    };
    let near = |a: &usize, b: &usize| (x(&cells[*a]) - here).abs().total_cmp(&(x(&cells[*b]) - here).abs());
    (0..cells.len()).filter(|&i| cells[i].0 == target).min_by(near).or(Some(from))
}

impl App {
    fn start_open(&self) -> bool {
        matches!(self.open, Some(Open { place: Place::Start, .. }))
    }

    pub(crate) fn start_do(&mut self, mon: MonitorId, action: Action, fx: &mut Vec<Effect>) {
        match action {
            Action::StartButton if !self.config.start.win_key => {
                self.set_open(None, fx);
                fx.push(Effect::OpenStart);
            }
            Action::StartButton | Action::Hot(_) => {
                let next = (!self.start_open()).then_some(Open { monitor: mon, place: Place::Start, held: true });
                self.set_open(next, fx);
            }
            Action::StartType(text) => self.start_type(text, fx),
            Action::StartNav(nav) => self.start_nav(mon, nav, fx),
            Action::StartSize(w, h, false) => {
                self.start.sizing = (w > 0 && h > 0).then_some((f32::from(w), f32::from(h)));
            }
            Action::StartSize(w, h, true) => {
                self.start.sizing = None;
                let s = &self.start;
                if w == 0 || h == 0 {
                    self.saved.start_sizes.remove(&s.display);
                } else {
                    let share = |size: u16, limit: f32| (f32::from(size) * 10000. / limit.max(1.)).round() as u16;
                    self.saved.start_sizes.insert(s.display.clone(), (share(w, s.bounds.0), share(h, s.bounds.1)));
                }
                fx.push(Effect::Save(Box::new(self.saved.clone())));
            }
            Action::StartGrid(grid) => {
                self.start.grid = grid;
                self.config.start.grid = grid;
                self.start.reveal = self.start.reveal.wrapping_add(1);
                fx.push(Effect::EditConfig(Edit::Put("start".into(), "grid".into(), crate::config::Value::Bool(grid))));
            }
            Action::StartGo(view) => {
                let s = &mut self.start;
                s.leave_folder();
                (s.view, s.picked, s.menu, s.letter) = (view, None, None, None);
                self.start_clear(fx);
                if view == View::All {
                    let all = self.start.visible_apps().map(|a| a.id.clone()).collect();
                    self.load_icons(all, fx);
                }
            }
            Action::StartLetter(c) => {
                self.start.letter = Some(c);
                self.start.reveal += 1;
            }
            Action::StartPick(i) => self.start.picked = i,
            Action::StartRun(i) => {
                if let Some(found) = self.start.found.get(i).cloned() {
                    self.start_run(mon, found, false, false, fx);
                }
            }
            Action::StartMenu(id) => self.start.menu = id,
            Action::StartPicture(source) => {
                self.start.menu = None;
                fx.push(Effect::StartPicture(source));
            }
            Action::StartPin(id, on) => {
                let mut pins = self.config.start.pinned.clone().unwrap_or_default();
                pins.retain(|p| *p != id);
                if on {
                    pins.push(id);
                }
                self.save_pins(pins, fx);
            }
            Action::StartHide(id, hide) => {
                let mut hidden = self.config.start.hidden.clone();
                hidden.retain(|h| *h != id);
                if hide {
                    hidden.push(id);
                }
                self.config.start.hidden = hidden.clone();
                self.start.menu = None;
                self.start_pins();
                if !self.start.found.is_empty() {
                    self.start_refind(fx);
                }
                fx.push(Effect::EditConfig(Edit::StartHidden(hidden)));
            }
            Action::StartSort(from, step) => {
                use crate::msg::Sorted;
                match step {
                    Sorted::Near(to, _) => self.start.pin_drag = Some((from, to as usize, None)),
                    Sorted::Over(to) => self.start.pin_drag = Some((from, to as usize, Some(self.now + 220))),
                    Sorted::Drop => {
                        let target = self.start.pin_target(self.now);
                        self.start.pin_drag = None;
                        if let Some((source, to, join)) = target {
                            self.move_pins(source, to, join, fx);
                        }
                    }
                    _ => self.start.pin_drag = None,
                }
            }
            Action::StartMove(from, to) => self.move_pins(from, to, false, fx),
            Action::StartFolder(op) => self.folder_action(op, fx),
            Action::AppOpen(id) => {
                self.remember(&id, fx);
                self.set_open(None, fx);
                fx.push(Effect::Launch(id));
            }
            Action::AppVerb(id, verb) => {
                self.set_open(None, fx);
                fx.push(Effect::AppVerb(id, verb));
            }
            Action::RepoOpen(path, how) => {
                self.remember(&path, fx);
                self.set_open(None, fx);
                fx.push(Effect::OpenRepo(path, how));
            }
            Action::FileOpen(path) => {
                self.set_open(None, fx);
                fx.push(Effect::OpenFile(path));
            }
            Action::FileReveal(path) => {
                self.set_open(None, fx);
                fx.push(Effect::RevealFile(path));
            }
            _ => {}
        }
    }

    /// Xoá ô tìm.
    fn start_clear(&mut self, fx: &mut Vec<Effect>) {
        self.start.refill += 1;
        self.start_type(String::new(), fx);
    }

    fn start_type(&mut self, text: String, fx: &mut Vec<Effect>) {
        if !text.is_empty() {
            self.start.folder = None;
            self.start.moving = None;
        }
        let watching = self.start_watches_control();
        self.start.command = (self.start_open() && self.config.start.web_target(&text).1 == text)
            .then(|| search::control_command(&text)).flatten();
        if watching != self.start_watches_control() && !self.away {
            fx.push(Effect::WatchControl((!watching).then_some(ControlPage::Main)));
        }
        self.start.query = text;
        self.start.menu = None;
        self.start.turn += 1;
        let query = self.start.query.trim();
        self.start.find_at = (query.chars().count() >= FIND_FROM).then_some(self.now + TYPE_PAUSE_MS);
        if query.is_empty() {
            self.start.files.clear();
        }
        // File tìm được ở lần trước mà vẫn khớp thì giữ lại, để danh sách không chớp theo từng phím.
        let wanted = search::bare(query);
        self.start.files.retain(|f| search::bare(&f.name).contains(&wanted));
        self.start.picked = None;
        self.start_refind(fx);
    }

    /// Tìm lại khi chữ hoặc nguồn đổi. Dòng người dùng đã chủ động chọn thì giữ, còn dòng đầu luôn là kết quả tốt nhất:
    /// nếu không, Enter sẽ mở trang web chỉ vì danh sách dự án tới chậm.
    fn start_refind(&mut self, fx: &mut Vec<Effect>) {
        let s = &self.start;
        let kept = s.picked.filter(|i| *i > 0).and_then(|i| s.found.get(i).cloned());
        self.start_find();
        let s = &mut self.start;
        let at = kept.and_then(|k| s.found.iter().position(|f| *f == k)).unwrap_or(0);
        s.picked = (!s.found.is_empty()).then_some(at);
        let shown = s.found.iter().filter_map(|f| match f {
            Found::App(id) => Some(id.clone()),
            Found::WindowsPage(i) => windows_pages::get(*i).map(|p| p.icon_key().to_string()),
            _ => None,
        });
        let shown = shown.collect();
        self.load_icons(shown, fx);
    }

    pub(crate) fn start_watches_control(&self) -> bool {
        self.start.command.as_ref().is_some_and(search::Command::watches_control)
    }

    pub(crate) fn refresh_command(&mut self, fx: &mut Vec<Effect>) {
        if self.start.command.is_some() {
            self.start_refind(fx);
        }
    }

    fn start_find(&mut self) {
        if self.config.start.web_target(&self.start.query).1 != self.start.query {
            self.start.found = vec![Found::Web(self.start.query.clone())];
            return;
        }
        let src = Source {
            apps: &self.start.apps,
            repos: &self.start.repos,
            pinned: &self.start.pinned,
            hidden: &self.config.start.hidden,
            uses: &self.saved.uses,
            plugins: &self.widgets.plugins,
            now: self.unix(),
            clock: self.clock,
        };
        let mut found = search::find_for_build(
            &self.start.query, &src,
            if self.start.decimal_point || crate::lang::decimal() == "." { '.' } else { ',' },
            self.start.windows_build,
        );
        if !found.is_empty() {
            if let Some((plan, _)) = self.state.power_timer
                && matches!(search::bare(self.start.query.trim()).as_str(),
                    "cancel shutdown" | "cancel restart" | "cancel sleep" | "huy tat may" | "huy khoi dong lai" | "huy ngu")
            {
                found.insert(0, Found::CancelPower(plan));
            }
            if let Some(command) = &self.start.command {
                command.insert(self, &mut found);
            }
            search::add_files(&mut found, self.start.files.clone());
            self.find_presets(&mut found);
            self.find_modes(&mut found);
        }
        if self.config.chat.enabled && !self.start.query.trim().is_empty() {
            found.push(Found::Chat(self.start.query.trim().into()));
        }
        self.start.found = found;
    }

    fn start_nav(&mut self, mon: MonitorId, nav: Nav, fx: &mut Vec<Effect>) {
        if self.start.view == View::Home && self.start.query.is_empty() {
            let s = &self.start;
            let tiles = s.tiles();
            if s.folder.is_some() && matches!(nav, Nav::Enter { ctrl: false, shift: true }) {
                return self.folder_action(Folder::Rename, fx);
            }
            if let Some(i) = s.picked && let Some(&id) = tiles.get(i) {
                match nav {
                    Nav::Pin => return self.folder_action(Folder::Pick(id.clone()), fx),
                    Nav::Delete if s.folder.is_some() => return self.folder_action(Folder::Take(id.clone()), fx),
                    Nav::Enter { ctrl, .. } => {
                        if let Some(from) = s.moving.as_ref().and_then(|p| tiles.iter().position(|t| *t == p)) {
                            return self.move_pins(from, i, !ctrl, fx);
                        }
                        if s.folder.is_none() && let Some(g) = s.folder_of(id) {
                            return self.folder_action(Folder::Open(g), fx);
                        }
                    }
                    _ => {}
                }
            }
        }
        if !matches!(nav, Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::Enter { .. }) {
            return;
        }
        let s = &mut self.start;
        if s.found.is_empty() {
            let cells = cells(s);
            let Nav::Enter { ctrl, shift } = nav else {
                s.picked = step(&cells, s.view, s.picked, nav);
                s.letter = None;
                s.reveal += 1;
                return;
            };
            let action = match s.picked.and_then(|i| cells.into_iter().nth(i)) {
                Some((_, _, Cell::App(id))) if ctrl && shift && !id.starts_with("steam:") => {
                    Action::AppVerb(id, Verb::Admin)
                }
                Some((_, _, Cell::App(id))) => Action::AppOpen(id),
                Some((_, _, Cell::Repo(i))) => Action::RepoOpen(s.repos[i].path.clone(), repo_in(ctrl, shift)),
                Some((_, _, Cell::File(i))) => Action::FileOpen(s.recent[i].path.clone()),
                None => return,
            };
            return self.start_do(mon, action, fx);
        }
        let (n, at) = (s.found.len(), s.picked.unwrap_or(0));
        match nav {
            Nav::Up => s.picked = Some((at + n - 1) % n),
            Nav::Down => s.picked = Some((at + 1) % n),
            Nav::Left | Nav::Right => {}
            Nav::Enter { ctrl, shift } => {
                if let Some(found) = s.found.get(at).cloned() {
                    self.start_run(mon, found, ctrl, shift, fx);
                }
            }
            _ => {}
        }
    }

    fn start_run(&mut self, mon: MonitorId, found: Found, ctrl: bool, shift: bool, fx: &mut Vec<Effect>) {
        let now = self.now;
        match found {
            Found::App(id) if ctrl && shift && !id.starts_with("steam:") => {
                return self.start_do(mon, Action::AppVerb(id, Verb::Admin), fx);
            }
            Found::App(id) => return self.start_do(mon, Action::AppOpen(id), fx),
            Found::Repo(path) => return self.start_do(mon, Action::RepoOpen(path, repo_in(ctrl, shift)), fx),
            Found::File(f) => return self.start_do(mon, Action::FileOpen(f.path), fx),
            Found::WindowsPage(idx) => {
                self.set_open(None, fx);
                fx.push(Effect::OpenWindowsPage(idx));
                return;
            }
            Found::Setting(setting) => {
                let card = match setting {
                    Setting::Wifi => Card::Control(ControlPage::Wifi),
                    Setting::Bluetooth => Card::Control(ControlPage::Bluetooth),
                    Setting::Display => Card::Control(ControlPage::Display),
                    Setting::Sound => Card::Control(ControlPage::Sound),
                    Setting::CleanRam => Card::Machine(Tab::Clean),
                    Setting::Layouts => {
                        let place = Place::Panel(crate::msg::Page::Layouts);
                        self.set_open(Some(Open { monitor: mon, place, held: true }), fx);
                        return;
                    }
                    Setting::Screenshot => {
                        self.on_action(now, mon, Action::Sys(Sys::Screenshot), fx);
                        return;
                    }
                    Setting::Record => {
                        self.on_action(now, mon, Action::Sys(Sys::Record), fx);
                        return;
                    }
                    Setting::TaskManager => {
                        self.set_open(None, fx);
                        self.taskmgr_open(mon, None, fx);
                        return;
                    }
                    Setting::Pilune => return self.settings_do(mon, settings::Do::Open(settings::Tab::Hello), fx),
                };
                self.set_open(Some(Open { monitor: mon, place: Place::Card(card), held: true }), fx);
                return;
            }
            Found::Widget(id) => {
                self.set_open(Some(Open { monitor: mon, place: widget::place(id), held: true }), fx);
                return;
            }
            _ => self.set_open(None, fx),
        }
        match found {
            Found::Event(w) => {
                let message = if crate::widget::time::add_event(self, w, fx) {
                    crate::t!("Đã thêm vào lịch", "Added to calendar")
                } else {
                    crate::t!("Ngày đã qua hơn 60 ngày", "Over 60 days ago")
                };
                self.state.pill.show_said(now, message.into(), FEEDBACK_MS);
            }
            Found::Todo(text) => {
                self.add_todo(&text, fx);
                self.state.pill.show_said(now, crate::t!("Đã thêm việc", "Task added").into(), FEEDBACK_MS);
            }
            Found::Calc { value, .. } => {
                self.state.pill.show_said(now, crate::tf!("Đã chép {value}", "Copied {value}"), FEEDBACK_MS);
                fx.push(Effect::Copy(value));
            }
            Found::Power(plan) if plan.at > self.unix() => {
                self.state.power_timer = Some((plan, (plan.at - self.unix()) as u32));
            }
            Found::CancelPower(_) => self.on_action(now, mon, Action::CancelPowerTimer, fx),
            Found::Mode { id, .. } => self.toggle_mode(id, fx),
            Found::Control { set, .. } => self.on_action(now, mon, Action::Set(set), fx),
            Found::MusicTimer(n) => self.set_music_timer(now, crate::music_timer::Do::Minutes(n)),
            Found::Timer(n) => self.on_action(now, mon, Action::StartTimer(TimerKind::Timer, n), fx),
            Found::Focus(n) => self.on_action(now, mon, Action::StartTimer(TimerKind::Focus, n), fx),
            Found::Port(n) => fx.push(Effect::OpenUrl(format!("http://localhost:{n}"))),
            Found::Chat(q) if self.config.chat.enabled => {
                self.on_action(now, mon, Action::Open(Place::Chat), fx);
                self.chat.act(crate::ask::Do::Draft(q), fx);
                self.chat.refill += 1;
            }
            Found::Web(q) => {
                let (template, query) = self.config.start.web_target(&q);
                fx.push(Effect::OpenUrl(search::web_url(template, query)));
            }
            _ => {}
        }
    }

    /// `Esc`: đóng menu, rồi xoá chữ, rồi về trang chính, rồi mới đóng Start. Trả `false` khi Start không mở.
    pub(crate) fn start_back(&mut self, fx: &mut Vec<Effect>) -> bool {
        if !self.start_open() {
            return false;
        }
        if self.start.menu.take().is_some() {
        } else if self.start.rename.take().is_some() {
            self.start.refill += 1;
        } else if self.start.moving.take().is_some() {
        } else if let Some(i) = self.start.folder {
            let id = self.start.folders[i].apps[0].clone();
            self.start.leave_folder();
            self.start.picked = self.start.tiles().iter().position(|p| **p == id);
            self.start.reveal += 1;
        } else if !self.start.query.is_empty() {
            self.start_clear(fx);
        } else if self.start.view == View::All {
            (self.start.view, self.start.picked) = (View::Home, None);
        } else {
            self.set_open(None, fx);
        }
        true
    }

    fn remember(&mut self, id: &str, fx: &mut Vec<Effect>) {
        let now = self.unix();
        search::remember(&mut self.saved.uses, id, now);
        fx.push(Effect::Save(Box::new(self.saved.clone())));
    }

    fn folder_action(&mut self, op: Folder, fx: &mut Vec<Effect>) {
        let s = &mut self.start;
        s.menu = None;
        match op {
            Folder::Open(i) if s.folders.get(i).is_some_and(|g| g.apps.len() >= 2) => {
                s.folder = Some(i);
                s.moving = None;
                s.picked = Some(0);
                s.reveal += 1;
            }
            Folder::Pick(id) => {
                let Some(i) = s.tiles().iter().position(|p| **p == id) else { return };
                s.picked = Some(i);
                s.moving = Some(id);
            }
            Folder::Join(from, to) => self.move_pins(from, to, true, fx),
            Folder::Take(id) => {
                let Some(i) = s.folder_of(&id) else { return };
                self.config.start.folders[i].apps.retain(|a| a != &id);
                let mut pins = self.config.start.pinned.clone().unwrap_or_default();
                pins.retain(|a| a != &id);
                pins.push(id);
                self.save_pins(pins, fx);
            }
            Folder::Rename => {
                let Some(i) = s.folder else { return };
                s.rename = Some(s.folders[i].name.clone());
                s.refill += 1;
            }
            Folder::Draft(name) if s.rename.is_some() => s.rename = Some(name),
            Folder::Save => {
                let (Some(i), Some(name)) = (s.folder, s.rename.take()) else { return };
                s.refill += 1;
                let name = name.trim();
                if name.is_empty() { return; }
                self.config.start.folders[i].name = name.chars().take(64).collect();
                self.save_pins(self.config.start.pinned.clone().unwrap_or_default(), fx);
            }
            _ => {}
        }
    }

    fn move_pins(&mut self, from: usize, to: usize, join: bool, fx: &mut Vec<Effect>) {
        self.start.moving = None;
        let s = &self.start;
        let tiles = s.tiles();
        let (Some(&id), Some(&target)) = (tiles.get(from), tiles.get(to)) else { return };
        if id == target { return; }
        let cfg = &mut self.config.start;
        let mut pins = cfg.pinned.clone().unwrap_or_default();
        let block = |id: &String| {
            if s.folder.is_none() && let Some(g) = cfg.folders.iter().find(|g| g.apps.contains(id)) {
                return g.apps.clone();
            }
            vec![id.clone()]
        };
        let moving = block(id);
        let dest = block(target);
        pins.retain(|a| !moving.contains(a));
        let Some(at) = pins.iter().position(|a| dest.contains(a)) else { return };
        let merge = join && s.folder.is_none();
        if merge {
            let name = cfg.folders.iter().find(|g| g.apps.contains(target) || g.apps.contains(id))
                .map(|g| g.name.clone()).unwrap_or_else(|| crate::t!("Thư mục", "Folder").into());
            cfg.folders.retain(|g| !g.apps.contains(target) && !g.apps.contains(id));
            let mut apps = dest;
            apps.extend(moving);
            pins.retain(|a| !apps.contains(a));
            pins.splice(at..at, apps.iter().cloned());
            cfg.folders.push(AppGroup { name, apps });
        } else {
            let at = if from < to { pins.iter().rposition(|a| dest.contains(a)).unwrap() + 1 } else { at };
            pins.splice(at..at, moving);
            if let Some(i) = s.folder {
                let members = &mut cfg.folders[i].apps;
                *members = pins.iter().filter(|a| members.contains(a)).cloned().collect();
            }
        }
        let target = target.clone();
        self.save_pins(pins, fx);
        self.start.picked = if merge {
            self.start.tiles().iter().position(|p| **p == target)
        } else { Some(to) };
        self.start.reveal += 1;
    }

    fn save_pins(&mut self, pins: Vec<String>, fx: &mut Vec<Effect>) {
        let grouped = !self.config.start.folders.is_empty();
        for g in &mut self.config.start.folders {
            g.apps.retain(|a| pins.contains(a));
        }
        if let Some(i) = self.start.folder
            && self.config.start.folders.get(i).is_none_or(|g| g.apps.len() < 2)
        {
            self.start.leave_folder();
        }
        self.config.start.folders.retain(|g| g.apps.len() >= 2);
        self.start.moving = None;
        self.config.start.pinned = Some(pins.clone());
        self.start.menu = None;
        self.start_pins();
        self.load_icons(self.start.pinned.clone(), fx);
        let edit = if grouped {
            Edit::StartFolders { pins, folders: self.config.start.folders.clone() }
        } else { Edit::StartPins(pins) };
        fx.push(Effect::EditConfig(edit));
    }

    /// Tính lại app ghim và đồng bộ danh sách ẩn, chế độ chỉ hiện app ghim từ cấu hình.
    /// App đã gỡ hoặc đang ẩn thì không hiện, nhưng vẫn giữ trong cấu hình để cài lại hay hiện lại là có.
    pub(crate) fn start_pins(&mut self) {
        self.sync_pins();
        if !self.start.found.is_empty() {
            self.start_find();
            self.start.picked = (!self.start.found.is_empty()).then(|| self.start.picked.unwrap_or(0).min(self.start.found.len() - 1));
        }
    }

    fn sync_pins(&mut self) {
        self.start.hidden = self.config.start.hidden.clone();
        self.start.grid = self.config.start.grid;
        self.start.pinned_only = self.config.start.pinned_only;
        let hidden = &self.start.hidden;
        let known = |id: &String| {
            !hidden.iter().any(|h| h == id)
                && (self.browser_profiles.contains_key(id) || self.start.apps.is_empty() || self.start.apps.iter().any(|a| a.id == *id))
        };
        self.start.pinned = self.config.start.pinned.iter().flatten().filter(|id| known(id)).cloned().collect();
        let s = &mut self.start;
        let mut seen = HashSet::new();
        s.folders = self.config.start.folders.clone();
        for g in &mut s.folders {
            g.apps.retain(|a| s.pinned.contains(a) && seen.insert(a.clone()));
        }
        if let Some(i) = s.folder {
            if let Some(g) = s.folders.get(i).filter(|g| g.apps.len() >= 2) {
                s.picked = s.picked.map(|p| p.min(g.apps.len() - 1));
            } else {
                s.leave_folder();
            }
        }
    }

    fn load_icons(&mut self, ids: Vec<String>, fx: &mut Vec<Effect>) {
        let missing: Vec<String> = ids.into_iter().filter(|id| self.start.asked.insert(id.clone())).collect();
        if !missing.is_empty() {
            fx.push(Effect::LoadIcons(missing));
        }
    }

    pub(crate) fn start_event(&mut self, ev: Event, fx: &mut Vec<Effect>) {
        // Dữ liệu đến muộn có thể đẩy ô khác vào vị trí đang chọn.
        let kept = self.start.picked.filter(|_| self.start.found.is_empty()
            && matches!(ev, Event::Installed(_) | Event::Repos(_) | Event::Recent(_)))
            .and_then(|i| {
                let list = cells(&self.start);
                let (kind, key) = self.start.cell_key(&list.get(i)?.2);
                Some((kind, key.to_owned()))
            });
        match ev {
            Event::Installed(mut apps) => {
                sort(&mut apps);
                let installed: HashSet<_> = apps.iter().map(|a| a.id.as_str()).collect();
                self.start.icons.retain(|id, _| installed.contains(id.as_str()));
                self.start.apps = apps;
                self.sync_pins();
                // Icon của app vừa cập nhật có thể đã đổi.
                self.start.asked.clear();
                if self.start_open() {
                    self.load_icons(self.start.pinned.clone(), fx);
                    self.start_sources_changed(fx);
                }
            }
            Event::Icons(list) => {
                // Trả lời tới sau khi icon đã bị bỏ thì không giữ.
                if self.start_open() || self.start.drop_icons_at.is_some() {
                    self.start.icons.extend(list);
                }
            }
            Event::Repos(repos) => {
                let same = repos.len() == self.start.repos.len()
                    && repos.iter().all(|r| self.start.repos.iter().any(|old| old.path == r.path));
                self.start.repos = repos;
                self.start_sources_changed(fx);
                // Có thêm dự án thì cũng có thêm file để tìm.
                let searching = self.start.query.trim().chars().count() >= FIND_FROM
                    && self.start.found.iter().any(|f| matches!(f, Found::Web(_)));
                if !same && searching && self.start.find_at.is_none() {
                    self.start.turn += 1;
                    self.start.find_at = Some(self.now);
                }
            }
            Event::Recent(files) => self.start.recent = files,
            Event::Files(turn, files) if turn == self.start.turn && !self.start.found.is_empty() => {
                self.start.files = files;
                self.start_refind(fx);
            }
            _ => {}
        }
        if let Some((kind, key)) = kept {
            self.start.picked = cells(&self.start).iter().position(|(_, _, cell)| {
                self.start.cell_key(cell) == (kind, key.as_str())
            });
        }
    }

    fn start_sources_changed(&mut self, fx: &mut Vec<Effect>) {
        if !self.start.found.is_empty() {
            self.start_refind(fx);
        }
    }

    /// `open` vừa đổi, `before` là nơi mở trước đó.
    pub(crate) fn start_moved(&mut self, before: Option<&Open>, fx: &mut Vec<Effect>) {
        let was = before.is_some_and(|o| o.place == Place::Start);
        let monitor = match &self.open {
            Some(Open { monitor, place: Place::Start, .. }) => Some(*monitor),
            _ => None,
        };
        if !was && monitor.is_none() {
            return;
        }
        if self.start.confirm.is_some() {
            self.drop_confirm();
        }
        if self.start_watches_control() && self.control_page().is_none() {
            fx.push(Effect::WatchControl(None));
        }
        let s = &mut self.start;
        s.command = None;
        (s.view, s.picked, s.menu, s.letter) = (View::Home, None, None, None);
        s.leave_folder();
        s.query.clear();
        s.refill += 1;
        s.found.clear();
        s.files.clear();
        s.find_at = None;
        s.turn += 1;
        let Some(monitor) = monitor else {
            s.drop_icons_at = Some(self.now + ICONS_KEPT_MS);
            return;
        };
        s.drop_icons_at = None;
        s.room = self.monitors.get(monitor).map_or(0.0, |m| m.rect.h as f32 / m.scale);
        if !was {
            if !self.config.start.pinned_only {
                fx.push(Effect::LoadStart);
            }
            self.load_icons(self.start.pinned.clone(), fx);
        }
    }

    pub(crate) fn start_tick(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        let s = &mut self.start;
        if s.find_at.take_if(|at| now >= *at).is_some() {
            fx.push(Effect::FindFiles(s.turn, s.query.trim().into()));
        }
        if s.drop_icons_at.take_if(|at| now >= *at).is_some() {
            s.icons = HashMap::new();
            s.asked = HashSet::new();
        }
    }

    /// Mốc sớm nhất mà `start_tick` có việc.
    pub(crate) fn start_wake(&self) -> Option<Ms> {
        [self.start.find_at, self.start.drop_icons_at].into_iter().flatten().min()
    }
}

fn repo_in(ctrl: bool, shift: bool) -> RepoIn {
    match (ctrl, shift) {
        (true, _) => RepoIn::Code,
        (_, true) => RepoIn::Terminal,
        _ => RepoIn::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{Bitmap, FileKind, MonitorInfo, Rect, Saved};
    use crate::msg::{Hot, Msg, Set};

    fn controls() -> App {
        use crate::data::{Display, Displays, Volume};
        let mut a = app(1080);
        a.on(0, Msg::Event(Event::Volume(Volume { level: 35, muted: false })));
        a.control.radios.wifi = Some(true);
        a.control.radios.bluetooth = Some(false);
        a.control.power.quiet = Some(false);
        a.control.power.night = Some(true);
        a.control.displays = Some(Displays {
            list: vec![Display { monitor: 1, w: 1920, h: 1080, hz: 60, rates: vec![], brightness: Some(70) }],
            dark: true,
            ..Displays::default()
        });
        a.on(1, Msg::Do(1, Action::StartButton));
        a
    }

    #[test]
    fn control_commands_only_apply_once_on_enter() {
        for (queries, expected) in [
            ("vol 40|volume 40|am luong 40|âm lượng 40", Set::Volume(40)),
            ("vol 0", Set::Volume(0)),
            ("brightness 60|do sang 60|độ sáng 60", Set::Brightness(1, 60)),
            ("brightness 100", Set::Brightness(1, 100)),
            ("mute|tat tieng|tắt tiếng", Set::Mute(true)),
            ("unmute|bat tieng|bật tiếng", Set::Mute(false)),
            ("wifi off|tat wifi|tắt Wi-Fi|off wi‑fi|wifi tắt|ưifi off", Set::Wifi(false)),
            ("bat bluetooth|Bluetooth on|on bluetooth", Set::Bluetooth(true)),
            ("dark mode on|bật chế độ tối|light mode off", Set::Dark(true)),
            ("night light off|tắt ánh đêm", Set::Night(false)),
            ("quiet mode on|bật yên lặng|im lang bat", Set::Quiet(true)),
            ("airplane mode on|bật chế độ máy bay|may bay bat", Set::Airplane(true)),
            ("off airplane mode", Set::Airplane(false)),
        ] {
            for q in queries.split('|') {
                let mut a = controls();
                let changes = |e: &&Effect| matches!(e, Effect::Set(_) | Effect::SetVolume(_));
                let fx = a.on(2, Msg::Do(1, Action::StartType(q.into())));
                assert_eq!(fx.iter().filter(changes).count(), 0, "{q}");
                assert!(matches!(a.start.found.first(), Some(Found::Control { set, .. }) if set == &expected), "{q}: {:?}", a.start.found);
                let fx = a.on(3, Msg::Do(1, Action::StartNav(ENTER)));
                let effect = match expected {
                    Set::Volume(n) => Effect::SetVolume(n),
                    _ => Effect::Set(expected.clone()),
                };
                assert_eq!(fx.iter().filter(changes).collect::<Vec<_>>(), [&effect], "{q}");
            }
        }
    }

    #[test]
    fn plain_switches_follow_normal_results_and_click_the_displayed_target() {
        for (q, expected) in [
            ("wifi", Set::Wifi(false)), ("bluetooth", Set::Bluetooth(true)),
            ("che do toi", Set::Dark(false)), ("light mode", Set::Dark(false)),
            ("anh dem", Set::Night(false)), ("quiet mode", Set::Quiet(true)),
            ("máy bay", Set::Airplane(true)),
        ] {
            let mut a = controls();
            a.start.apps.push(installed(q));
            act(&mut a, 2, Action::StartType(q.into()));
            assert!(matches!(a.start.found[0], Found::App(_)), "{q}");
            let i = a.start.found.len() - 2;
            assert!(matches!(&a.start.found[i], Found::Control { set, .. } if set == &expected), "{q}");
            assert!(act(&mut a, 3, Action::StartRun(i)).contains(&Effect::Set(expected)));
        }
    }

    #[test]
    fn control_commands_require_known_values_and_a_valid_query() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        for q in ["vol 40", "mute", "unmute", "brightness 60", "wifi off", "bluetooth", "dark mode", "night light", "quiet mode", "airplane mode"] {
            act(&mut a, 1, Action::StartType(q.into()));
            assert!(!a.start.found.iter().any(|f| matches!(f, Found::Control { .. })), "{q}");
        }
        let mut a = controls();
        for q in ["vol -1", "volume 101", "brightness 256", "do sang -1", "vol 1.2", "vol +3", "wifi off on", "!g wifi off", "sound"] {
            act(&mut a, 2, Action::StartType(q.into()));
            assert!(a.start.command.is_none(), "{q}");
        }
        a.control.displays.as_mut().unwrap().list[0].monitor = 0;
        act(&mut a, 3, Action::StartType("brightness 60".into()));
        assert!(!a.start.found.iter().any(|f| matches!(f, Found::Control { .. })));
    }

    #[test]
    fn a_command_tracks_control_readings_only_while_needed() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        let fx = act(&mut a, 1, Action::StartType("wifi off".into()));
        assert!(fx.contains(&Effect::WatchControl(Some(ControlPage::Main))));
        let radios = crate::data::Radios { wifi: Some(true), ..Default::default() };
        a.on(2, Msg::Event(Event::Radios(radios)));
        assert!(matches!(a.start.found[0], Found::Control { set: Set::Wifi(false), .. }));
        a.on(3, Msg::Event(Event::Radios(Default::default())));
        assert!(!a.start.found.iter().any(|f| matches!(f, Found::Control { .. })));
        assert!(act(&mut a, 4, Action::StartType("sound".into())).contains(&Effect::WatchControl(None)));
        assert_eq!(a.start.found[0], Found::Setting(Setting::Sound));
        act(&mut a, 5, Action::StartType("wifi".into()));
        a.on(6, Msg::Event(Event::Radios(radios)));
        assert_eq!(a.start.found[0], Found::Setting(Setting::Wifi));
        assert!(a.on(7, Msg::Event(Event::Away(true))).contains(&Effect::WatchControl(None)));
        assert!(a.on(8, Msg::Event(Event::Away(false))).contains(&Effect::WatchControl(Some(ControlPage::Main))));
        assert!(act(&mut a, 9, Action::StartButton).contains(&Effect::WatchControl(None)));
    }

    #[test]
    fn commands_respect_missing_brightness_and_connected_wifi_without_a_radio() {
        let mut a = controls();
        a.control.displays.as_mut().unwrap().list[0].brightness = None;
        a.net = crate::data::Net::Wifi(3);
        a.control.radios = Default::default();
        for q in ["brightness 60", "wifi off", "airplane mode on"] {
            act(&mut a, 2, Action::StartType(q.into()));
            assert!(!a.start.found.iter().any(|f| matches!(f, Found::Control { .. })), "{q}");
        }
    }

    fn pic() -> Pic {
        Pic(std::sync::Arc::new(Bitmap { w: 1, h: 1, px: vec![0; 4] }))
    }

    fn installed(name: &str) -> Installed {
        Installed { id: search::bare(name), name: name.into(), exe: String::new(), since: None, loose: false }
    }

    fn file(name: &str) -> FileHit {
        FileHit { path: format!("e:\\{name}"), name: name.into(), folder: "a".into(), kind: FileKind::Code, used: None }
    }

    fn repo(name: &str) -> Repo {
        Repo { path: format!("e:\\{name}"), name: name.into(), branch: "main".into(), dirty: 0, ahead: 0, used: 0 }
    }

    /// Tám app, bảy app ghim, ba dự án, hai file, một màn hình cao `h`.
    fn app(h: i32) -> App {
        let mut config = Config::default();
        config.start.pinned = Some(["a1", "a2", "a3", "a4", "a5", "a6", "a7", "removed"].map(String::from).into());
        let mut app = App::new(config, Saved::default());
        let monitor = MonitorInfo { rect: Rect { x: 0, y: 0, w: 1920, h }, scale: 1.0, hz: 60 };
        app.on(0, Msg::Event(Event::Monitors(vec![monitor.clone(), monitor])));
        let apps = ["A1", "A2", "A3", "A4", "A5", "A6", "A7", "Discord"].map(installed);
        app.on(0, Msg::Event(Event::Installed(apps.into())));
        app.on(0, Msg::Event(Event::Repos(["r1", "r2", "r3"].map(repo).into())));
        app.on(0, Msg::Event(Event::Recent(["f1", "f2"].map(file).into())));
        app
    }

    fn act(app: &mut App, at: Ms, action: Action) -> Vec<Effect> {
        app.on(at, Msg::Do(0, action))
    }

    fn nav(app: &mut App, keys: &[Nav]) -> Option<Cell> {
        for k in keys {
            act(app, app.now, Action::StartNav(*k));
        }
        app.start.picked.map(|i| cells(&app.start)[i].2.clone())
    }

    const ENTER: Nav = Nav::Enter { ctrl: false, shift: false };

    #[test]
    fn conversion_copies_the_displayed_value() {
        let mut a = controls();
        act(&mut a, 2, Action::StartType("5 km in miles".into()));
        let Found::Calc { value, .. } = a.start.found[0].clone() else { panic!() };
        assert_eq!(value, "3,1069 mi");
        assert!(act(&mut a, 3, Action::StartNav(ENTER)).contains(&Effect::Copy(value)));
    }

    fn scheduled() -> App {
        let mut a = controls();
        let clock = crate::data::Clock { unix: crate::sample::NOW, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 };
        a.on(2, Msg::Event(Event::Clock(clock)));
        let fx = act(&mut a, 2, Action::StartType("shutdown in 2 min".into()));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Sys(_))));
        assert!(a.state.power_timer.is_none());
        act(&mut a, 2, Action::StartNav(ENTER));
        assert!(matches!(a.pill, crate::app::Pill::PowerTimer { warning: false, .. }));
        assert!(a.saved.timer.is_none());
        a
    }

    #[test]
    fn power_timer_warns_fires_once_and_can_be_replaced() {
        let mut a = scheduled();
        a.on(60_002, Msg::Event(Event::Wake));
        assert!(matches!(a.pill, crate::app::Pill::PowerTimer { warning: true, .. }));
        act(&mut a, 60_003, Action::PillClick);
        assert!(a.panel_open() && a.state.power_timer.is_some(), "a click still opens the panel");
        let fx = a.on(124_000, Msg::Event(Event::Wake));
        assert!(fx.contains(&Effect::Sys(Sys::ShutDown)), "a few seconds late is fine");
        assert!(!a.on(124_001, Msg::Event(Event::Wake)).contains(&Effect::Sys(Sys::ShutDown)));
        let mut a = scheduled();
        act(&mut a, 3, Action::StartButton);
        act(&mut a, 4, Action::StartType("restart in 1 min".into()));
        act(&mut a, 5, Action::StartRun(0));
        assert!(a.on(60_002, Msg::Event(Event::Wake)).contains(&Effect::Sys(Sys::Restart)));
        assert!(!a.on(120_002, Msg::Event(Event::Wake)).contains(&Effect::Sys(Sys::ShutDown)));
    }

    #[test]
    fn power_timer_distinguishes_an_off_display_from_suspend() {
        let mut a = scheduled();
        a.on(10, Msg::Event(Event::Away(true)));
        assert!(a.on(120_002, Msg::Event(Event::Wake)).contains(&Effect::Sys(Sys::ShutDown)));

        let mut a = scheduled();
        a.on(10, Msg::Event(Event::Away(true)));
        a.on(11, Msg::Event(Event::Suspended(true)));
        for (at, event) in [(120_002, Event::Wake), (120_003, Event::Suspended(false)), (140_000, Event::Away(false))] {
            let fx = a.on(at, Msg::Event(event));
            assert!(!fx.iter().any(|e| matches!(e, Effect::Sys(_))));
        }
        assert!(matches!(a.pill, crate::app::Pill::Said(_)));
    }

    #[test]
    fn power_timer_cancel_and_missed_wakes_never_emit_system_actions() {
        for q in ["cancel shutdown", "huỷ tắt máy", ""] {
            let mut a = scheduled();
            if q.is_empty() {
                act(&mut a, 65_000, Action::CancelPowerTimer);
            } else {
                act(&mut a, 3, Action::StartButton);
                act(&mut a, 4, Action::StartType(q.into()));
                assert!(matches!(a.start.found[0], Found::CancelPower(_)));
                act(&mut a, 5, Action::StartNav(ENTER));
            }
            assert!(a.state.power_timer.is_none());
            assert!(!a.on(120_002, Msg::Event(Event::Wake)).iter().any(|e| matches!(e, Effect::Sys(_))));
        }
        for (at, event) in [(120_003, Event::Suspended(false)), (160_000, Event::Wake)] {
            let mut a = scheduled();
            if at == 120_003 { a.on(10, Msg::Event(Event::Suspended(true))); }
            let fx = a.on(at, Msg::Event(event));
            assert!(!fx.iter().any(|e| matches!(e, Effect::Sys(_))));
            assert!(matches!(a.pill, crate::app::Pill::Said(_)));
            assert!(a.state.power_timer.is_none());
        }
    }

    #[test]
    fn win_opens_and_closes_and_loads_once() {
        let mut app = app(1080);
        let fx = act(&mut app, 10, Action::Hot(Hot::Win));
        assert_eq!(app.open, Some(Open { monitor: 0, place: Place::Start, held: true }));
        assert!(fx.contains(&Effect::LoadStart));
        // App đã gỡ khỏi máy thì không hiện và không hỏi icon.
        let pins: Vec<String> = (1..8).map(|i| format!("a{i}")).collect();
        assert_eq!(app.start.pinned, pins);
        assert!(fx.contains(&Effect::LoadIcons(pins)));
        assert!(app.config.start.pinned.as_ref().unwrap().contains(&"removed".to_string()));

        act(&mut app, 20, Action::StartButton);
        assert_eq!(app.open, None);
        // Mở lại trong 15 giây thì icon còn, không hỏi lại.
        let fx = act(&mut app, 30, Action::StartButton);
        assert!(!fx.iter().any(|e| matches!(e, Effect::LoadIcons(_))));
    }

    #[test]
    fn windows_start_when_turned_off() {
        let mut app = app(1080);
        app.config.start.win_key = false;
        assert!(act(&mut app, 10, Action::StartButton).contains(&Effect::OpenStart));
        assert_eq!(app.open, None);
    }

    #[test]
    fn ram_installed_replaces_stale_icons() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        for id in 1..=240 {
            let a = installed(&id.to_string());
            app.on(id, Msg::Event(Event::Installed(vec![a.clone()])));
            app.on(id, Msg::Event(Event::Icons(vec![(a.id, pic())])));
        }
        assert_eq!(app.start.icons.len(), 1);
    }

    #[test]
    fn icons_are_dropped_15_seconds_after_closing() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        app.on(10, Msg::Event(Event::Icons(vec![("a1".into(), pic())])));
        let fx = act(&mut app, 1_000, Action::StartButton);
        assert!(fx.contains(&Effect::Wake(Some(16_000))), "{fx:?}");
        app.on(15_999, Msg::Event(Event::Wake));
        assert_eq!(app.start.icons.len(), 1);
        app.on(16_000, Msg::Event(Event::Wake));
        assert!(app.start.icons.is_empty());
        // Icon tới muộn không được giữ lại.
        app.on(16_100, Msg::Event(Event::Icons(vec![("a1".into(), pic())])));
        assert!(app.start.icons.is_empty());
        assert!(act(&mut app, 17_000, Action::StartButton).iter().any(|e| matches!(e, Effect::LoadIcons(_))));
    }

    #[test]
    fn typing_finds_at_once_and_asks_for_files_after_a_pause() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        let fx = act(&mut app, 100, Action::StartType("d".into()));
        assert_eq!(app.start.found[0], Found::App("discord".into()));
        assert_eq!(app.start.picked, Some(0));
        assert!(fx.contains(&Effect::LoadIcons(vec!["discord".into()])));
        act(&mut app, 150, Action::StartType("di".into()));
        act(&mut app, 200, Action::StartType("dis".into()));
        let fx = app.on(279, Msg::Event(Event::Wake));
        assert!(!fx.iter().any(|e| matches!(e, Effect::FindFiles(..))));
        let fx = app.on(280, Msg::Event(Event::Wake));
        let asked: Vec<_> = fx.iter().filter(|e| matches!(e, Effect::FindFiles(_, q) if q == "dis")).collect();
        assert_eq!(asked.len(), 1);
        assert!(!app.on(500, Msg::Event(Event::Wake)).iter().any(|e| matches!(e, Effect::FindFiles(..))));
        // Một chữ thì chưa tìm file.
        act(&mut app, 600, Action::StartType("d".into()));
        assert!(!app.on(900, Msg::Event(Event::Wake)).iter().any(|e| matches!(e, Effect::FindFiles(..))));
    }

    #[test]
    fn installed_refresh_keeps_the_selected_search_result() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 1, Action::StartType("a".into()));
        act(&mut app, 2, Action::StartNav(Nav::Down));
        assert_eq!(app.start.found[app.start.picked.unwrap()], Found::App("a2".into()));
        app.on(3, Msg::Event(Event::Installed(["A2", "A3"].map(installed).into())));
        assert_eq!(app.start.found[app.start.picked.unwrap()], Found::App("a2".into()));
    }

    #[test]
    fn home_selection_tracks_the_target_when_sources_change() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        assert_eq!(nav(&mut app, &[Nav::Down, Nav::Right]), Some(Cell::App("a2".into())));
        app.on(1, Msg::Event(Event::Installed(["A2", "A3"].map(installed).into())));
        assert_eq!(nav(&mut app, &[]), Some(Cell::App("a2".into())));
        assert_eq!(nav(&mut app, &[Nav::Down]), Some(Cell::Repo(0)));
        app.on(2, Msg::Event(Event::Repos(["r2", "r1"].map(repo).into())));
        assert_eq!(nav(&mut app, &[]), Some(Cell::Repo(1)));
        app.on(3, Msg::Event(Event::Repos(vec![repo("r2")])));
        assert_eq!(app.start.picked, None);
    }

    #[test]
    fn late_files_do_not_move_the_picked_row() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 100, Action::StartType("disc".into()));
        let old = app.start.turn;
        act(&mut app, 110, Action::StartType("disco".into()));
        let turn = app.start.turn;
        // Câu trả lời của từ khoá cũ bị bỏ.
        app.on(200, Msg::Event(Event::Files(old, vec![file("old.txt")])));
        assert_eq!(app.start.found.len(), 3);
        // Đang chọn dòng tìm trên web, file chen vào phía trên thì vẫn chọn dòng đó.
        nav(&mut app, &[Nav::Down, Nav::Down]);
        app.on(210, Msg::Event(Event::Files(turn, vec![file("disco.mp3")])));
        assert_eq!(app.start.found.len(), 4);
        assert!(matches!(app.start.found[app.start.picked.unwrap()], Found::Web(_)));
        // Gõ tiếp mà file cũ còn khớp thì nó ở lại, không chớp.
        act(&mut app, 220, Action::StartType("disco.".into()));
        assert!(app.start.found.contains(&Found::File(file("disco.mp3"))));
    }

    #[test]
    fn late_sources_beat_the_web_row() {
        // Mở Start ngay khi vừa khởi động: danh sách app và dự án chưa tới.
        let mut app = App::new(Config::default(), Saved::default());
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 10, Action::StartType("r2".into()));
        assert!(matches!(app.start.found[..], [Found::Web(_)]));
        let turn = app.start.turn;
        app.on(200, Msg::Event(Event::Repos(["r1", "r2"].map(repo).into())));
        assert_eq!((&app.start.found[0], app.start.picked), (&Found::Repo("e:\\r2".into()), Some(0)));
        assert!(app.start.turn > turn, "có dự án mới thì tìm lại file");
        act(&mut app, 300, Action::StartType("dis".into()));
        let fx = app.on(310, Msg::Event(Event::Installed(vec![installed("Discord")])));
        assert_eq!((&app.start.found[0], app.start.picked), (&Found::App("discord".into()), Some(0)));
        assert!(fx.iter().any(|e| matches!(e, Effect::LoadIcons(ids) if ids.contains(&"discord".into()))));
        // Đã chủ động chọn dòng web thì ở nguyên dòng web.
        act(&mut app, 320, Action::StartNav(Nav::Up));
        app.on(330, Msg::Event(Event::Installed(["Discord", "Discover"].map(installed).into())));
        assert!(matches!(app.start.picked.map(|i| &app.start.found[i]), Some(Found::Web(_))));
    }

    #[test]
    fn only_pilune_itself_refills_the_box() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        let at_open = app.start.refill;
        act(&mut app, 10, Action::StartType("x".into()));
        assert_eq!(app.start.refill, at_open);
        // Gõ rồi Esc trong cùng một lượt: chữ về lại rỗng như chưa có gì, nhưng ô tìm phải được bảo xoá.
        app.on(10, Msg::Do(0, Action::Back));
        assert!(app.start.query.is_empty() && app.start.refill > at_open);
        let before = app.start.refill;
        act(&mut app, 20, Action::StartGo(View::All));
        assert!(app.start.refill > before);
    }

    #[test]
    fn pinning_to_the_bar_closes_the_menu_not_start() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 10, Action::StartMenu(Some("discord".into())));
        act(&mut app, 20, Action::AppPin("discord".into(), true));
        assert!(app.start.menu.is_none() && app.start_open());
    }

    #[test]
    fn arrows_walk_through_every_section() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        assert_eq!(app.start.picked, None);
        assert_eq!(nav(&mut app, &[Nav::Down]), Some(Cell::App("a1".into())));
        assert_eq!(nav(&mut app, &[Nav::Right; 5]), Some(Cell::App("a6".into())));
        assert_eq!(nav(&mut app, &[Nav::Right]), Some(Cell::App("a6".into())));
        // Hàng ghim thứ hai chỉ có một app, rồi tới dự án bên trái.
        assert_eq!(nav(&mut app, &[Nav::Down]), Some(Cell::App("a7".into())));
        assert_eq!(nav(&mut app, &[Nav::Down]), Some(Cell::Repo(0)));
        assert_eq!(nav(&mut app, &[Nav::Right, Nav::Down]), Some(Cell::Repo(2)));
        assert_eq!(nav(&mut app, &[Nav::Down, Nav::Right]), Some(Cell::File(1)));
        assert_eq!(nav(&mut app, &[Nav::Down]), Some(Cell::File(1)));
        assert_eq!(nav(&mut app, &[Nav::Up; 5]), None);
        // Chưa chọn gì thì Enter không làm gì.
        act(&mut app, 0, Action::StartNav(ENTER));
        assert_eq!(app.open.as_ref().map(|o| &o.place), Some(&Place::Start));
    }

    #[test]
    fn a_low_screen_hides_files_then_repos() {
        for (h, want) in [(1080, (3, 2)), (560, (3, 0)), (420, (0, 0))] {
            let mut app = app(h);
            act(&mut app, 0, Action::StartButton);
            assert_eq!(home_counts(&app.start), want, "cao {h}");
        }
    }

    #[test]
    fn repo_opens_with_the_right_tool() {
        for (ctrl, shift, how) in [(false, false, RepoIn::Default), (true, false, RepoIn::Code), (false, true, RepoIn::Terminal)] {
            let mut app = app(1080);
            act(&mut app, 0, Action::StartButton);
            act(&mut app, 10, Action::StartType("r2".into()));
            let fx = act(&mut app, 20, Action::StartNav(Nav::Enter { ctrl, shift }));
            assert!(fx.contains(&Effect::OpenRepo("e:\\r2".into(), how)));
            // File lịch sử không được chứa đường dẫn.
            assert!(fx.iter().any(|e| matches!(e, Effect::Save(s) if s.uses.len() == 1 && !s.uses[0].id.contains("r2"))));
            assert_eq!(app.open, None);
        }
    }

    #[test]
    fn every_kind_of_result_runs() {
        let run = |q: &str| {
            let mut app = app(1080);
            act(&mut app, 0, Action::StartButton);
            act(&mut app, 10, Action::StartType(q.into()));
            let fx = act(&mut app, 20, Action::StartRun(0));
            (app, fx)
        };
        let (app, fx) = run("discord");
        assert!(app.open.is_none() && fx.contains(&Effect::Launch("discord".into())));
        let (app, fx) = run("18% của 240");
        assert!(fx.contains(&Effect::Copy("43,2".into())));
        assert_eq!(app.pill, crate::app::Pill::Said("Đã chép 43,2".into()));
        let (app, _) = run("hẹn giờ 10");
        assert_eq!(app.saved.timer.as_ref().map(|t| (t.kind, t.total)), Some((TimerKind::Timer, 600)));
        let (app, _) = run("tập trung");
        assert_eq!(app.saved.timer.as_ref().map(|t| (t.kind, t.total)), Some((TimerKind::Focus, 1_500)));
        assert!(run("5173").1.contains(&Effect::OpenUrl("http://localhost:5173".into())));
        assert!(run("zzz z").1.contains(&Effect::OpenUrl("https://www.google.com/search?q=zzz%20z".into())));
        let (app, _) = run("âm thanh");
        assert_eq!(app.open.unwrap().place, Place::Card(Card::Control(ControlPage::Sound)));
        let (app, _) = run("dọn ram");
        assert_eq!(app.open.unwrap().place, Place::Card(Card::Machine(Tab::Clean)));
    }

    #[test]
    fn back_closes_menu_then_text_then_page_then_start() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 1, Action::StartGo(View::All));
        act(&mut app, 2, Action::StartType("dis".into()));
        act(&mut app, 3, Action::StartMenu(Some("discord".into())));
        act(&mut app, 4, Action::Back);
        assert!(app.start.menu.is_none() && app.start.query == "dis");
        act(&mut app, 5, Action::Back);
        assert!(app.start.query.is_empty() && app.start.view == View::All);
        act(&mut app, 6, Action::Back);
        assert!(app.start.view == View::Home && app.open.is_some());
        act(&mut app, 7, Action::Back);
        assert_eq!(app.open, None);
    }

    #[test]
    fn start_folders_round_trip_merge_reorder_and_dissolve() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        let folder = |a: &mut App, op| act(a, 1, Action::StartFolder(op));
        assert!(crate::config::parse("[start]\npinned=['a1','a2']").unwrap().start.folders.is_empty());
        folder(&mut a, Folder::Join(1, 0));
        assert_eq!(a.start.tiles().len(), 6);
        folder(&mut a, Folder::Join(1, 0));
        assert_eq!(a.start.folders[0].apps, ["a1", "a2", "a3"]);
        folder(&mut a, Folder::Open(0));
        act(&mut a, 2, Action::StartMove(0, 2));
        assert_eq!(a.start.folders[0].apps, ["a2", "a3", "a1"]);
        folder(&mut a, Folder::Rename);
        folder(&mut a, Folder::Draft("  Công việc  ".into()));
        let fx = folder(&mut a, Folder::Save);
        let edit = fx.iter().find_map(|e| match e { Effect::EditConfig(e) => Some(e), _ => None }).unwrap();
        let saved = crate::config::edit("[start]\npinned=[]", edit).unwrap();
        let loaded = crate::config::parse(&saved).unwrap().start;
        assert_eq!(loaded.folders[0].name, "Công việc");
        assert_eq!(loaded.folders, a.config.start.folders);
        assert_eq!(loaded.pinned, a.config.start.pinned);
        folder(&mut a, Folder::Take("a2".into()));
        assert_eq!(a.start.tiles().len(), 2);
        folder(&mut a, Folder::Take("a1".into()));
        assert!(a.start.folder.is_none() && a.config.start.folders.is_empty());
        assert_eq!(a.start.tiles().len(), 7);
        folder(&mut a, Folder::Join(1, 0));
        act(&mut a, 3, Action::StartMove(0, 2));
        assert_eq!(a.start.folder_of(a.start.tiles()[2]), Some(0));
        let id = a.start.folders[0].apps[0].clone();
        act(&mut a, 4, Action::StartPin(id, false));
        assert!(a.config.start.folders.is_empty());
        assert_eq!(a.start.tiles().len(), 6);
    }

    #[test]
    fn reload_never_renames_a_replacement_folder() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        act(&mut a, 1, Action::StartFolder(Folder::Join(1, 0)));
        act(&mut a, 2, Action::StartFolder(Folder::Join(2, 1)));
        act(&mut a, 3, Action::StartFolder(Folder::Open(0)));
        act(&mut a, 4, Action::StartFolder(Folder::Rename));
        act(&mut a, 5, Action::StartFolder(Folder::Draft("Work".into())));
        let mut cfg = a.config.clone();
        cfg.start.folders.remove(0);
        let expected = cfg.start.folders.clone();
        a.on(6, Msg::Event(Event::Config(Box::new(cfg))));
        act(&mut a, 7, Action::StartFolder(Folder::Save));
        assert_eq!(a.config.start.folders, expected);
        assert!(a.start.folder.is_none());
    }

    #[test]
    fn dissolving_one_folder_never_opens_its_neighbor() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        act(&mut a, 1, Action::StartFolder(Folder::Join(1, 0)));
        act(&mut a, 2, Action::StartFolder(Folder::Join(2, 1)));
        act(&mut a, 3, Action::StartFolder(Folder::Open(0)));
        act(&mut a, 4, Action::StartFolder(Folder::Take("a2".into())));
        assert!(a.start.folder.is_none());
        assert_eq!(a.start.folders[0].apps, ["a3", "a4"]);
    }

    #[test]
    fn keyboard_can_manage_and_launch_folder_apps() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        nav(&mut a, &[Nav::Down, Nav::Pin, Nav::Right, ENTER, ENTER]);
        assert_eq!(a.start.folder, Some(0));
        nav(&mut a, &[Nav::Enter { ctrl: false, shift: true }]);
        assert!(a.start.rename.is_some());
        act(&mut a, 2, Action::Back);
        nav(&mut a, &[Nav::Pin, Nav::Right, ENTER]);
        assert_eq!(a.start.folders[0].apps, ["a1", "a2"]);
        nav(&mut a, &[Nav::Delete]);
        assert!(a.start.folder.is_none());
        nav(&mut a, &[Nav::Down, Nav::Pin, Nav::Right, Nav::Enter { ctrl: true, shift: false }]);
        assert_eq!(a.start.picked, Some(1));
        let id = a.start.tiles()[1].clone();
        assert!(act(&mut a, 3, Action::StartNav(ENTER)).contains(&Effect::Launch(id)));
    }

    #[test]
    fn start_folders_preserve_missing_members_and_search() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        act(&mut a, 1, Action::StartFolder(Folder::Join(1, 0)));
        act(&mut a, 2, Action::StartType("a2".into()));
        assert!(a.start.found.contains(&Found::App("a2".into())));
        act(&mut a, 3, Action::Back);
        act(&mut a, 4, Action::StartFolder(Folder::Open(0)));
        act(&mut a, 5, Action::Back);
        assert!(a.start_open() && a.start.folder.is_none());
        a.on(6, Msg::Event(Event::Installed(vec![installed("A1")])));
        assert_eq!(a.start.tiles().len(), 1);
        assert_eq!(a.config.start.folders[0].apps.len(), 2);
        a.on(7, Msg::Event(Event::Installed(vec![installed("A1"), installed("A2")])));
        assert_eq!(a.start.folders[0].apps.len(), 2);
        assert_eq!(a.start.tiles().len(), 1);
    }

    #[test]
    fn pin_preview_and_drop_share_the_same_hold_threshold() {
        use crate::msg::Sorted;
        for (delay, join) in [(219, false), (220, true)] {
            let mut a = app(1080);
            act(&mut a, 0, Action::StartButton);
            act(&mut a, 1, Action::StartSort(0, Sorted::Start));
            act(&mut a, 2, Action::StartSort(0, Sorted::Over(2)));
            assert_eq!(a.start.pin_target(2 + delay), Some((0, 2, join)));
            act(&mut a, 2 + delay, Action::StartSort(0, Sorted::Drop));
            assert_eq!(!a.start.folders.is_empty(), join);
            assert!(a.start.pin_target(500).is_none());
        }
    }

    #[test]
    fn pins_move_and_keep_missing_apps() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        let fx = act(&mut app, 1, Action::StartMove(0, 2));
        let want: Vec<String> = ["a2", "a3", "a1", "a4", "a5", "a6", "a7", "removed"].map(String::from).into();
        assert!(fx.contains(&Effect::EditConfig(Edit::StartPins(want))));
        act(&mut app, 2, Action::StartMove(2, 0));
        assert_eq!(app.start.pinned[..3], ["a1", "a2", "a3"]);
        act(&mut app, 3, Action::StartPin("discord".into(), true));
        assert_eq!(app.start.pinned.last().unwrap(), "discord");
        act(&mut app, 4, Action::StartPin("a1".into(), false));
        assert_eq!(app.start.pinned[0], "a2");
        assert_eq!(app.config.start.pinned.as_ref().unwrap().len(), 8);
    }

    #[test]
    fn grid_layout_is_remembered_and_drives_keyboard_cells() {
        let mut a = app(1080);
        act(&mut a, 0, Action::StartButton);
        act(&mut a, 1, Action::StartGo(View::All));
        let fx = act(&mut a, 2, Action::StartGrid(true));
        assert!(a.config.start.grid && a.start.grid);
        assert!(fx.iter().any(|e| matches!(e, Effect::EditConfig(Edit::Put(_, key, _)) if key == "grid")));
        assert_eq!(cells(&a.start)[2].1, 2);
    }

    #[test]
    fn all_apps_are_sorted_and_grouped() {
        let mut app = app(1080);
        let names = ["Zalo", "Đồng hồ", "Discord", "Ảnh", "AMD", "7-Zip", "ăn uống", "Edge", "微信"];
        app.on(1, Msg::Event(Event::Installed(names.map(installed).into())));
        let got: Vec<(char, &str)> = app.start.apps.iter().map(|a| (letter(&a.name), a.name.as_str())).collect();
        let want = [('#', "7-Zip"), ('#', "微信"), ('A', "AMD"), ('A', "ăn uống"), ('A', "Ảnh"), ('D', "Discord"), ('Đ', "Đồng hồ"), ('E', "Edge"), ('Z', "Zalo")];
        assert_eq!(got, want);
        act(&mut app, 2, Action::StartButton);
        let fx = act(&mut app, 3, Action::StartGo(View::All));
        assert!(fx.iter().any(|e| matches!(e, Effect::LoadIcons(ids) if ids.len() == 9)));
        // Nhóm A có ba app: hai cái một hàng, cái thứ ba xuống hàng, nhóm D bắt đầu hàng mới.
        let at: Vec<(u16, u16)> = cells(&app.start).iter().map(|c| (c.0, c.1)).collect();
        assert_eq!(at, [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0)]);
        act(&mut app, 4, Action::StartLetter('Đ'));
        assert_eq!(app.start.letter, Some('Đ'));
    }

    #[test]
    fn only_apps_from_the_last_three_days_are_new() {
        let app = |since| Installed { since, ..installed("a") };
        assert!(is_new(&app(Some(1_000)), 1_000 + 3 * 86_400 - 1));
        assert!(!is_new(&app(Some(1_000)), 1_000 + 3 * 86_400));
        assert!(!is_new(&app(None), 0));
    }

    #[test]
    fn start_adds_calendar_event_and_todo_on_enter() {
        use crate::data::Clock;

        let mut app = app(1080);
        app.on(0, Msg::Event(Event::Clock(Clock {
            unix: 1_798_182_300,
            year: 2026,
            month: 12,
            day: 25,
            weekday: 4,
            hour: 14,
            minute: 5,
        })));
        act(&mut app, 10, Action::StartButton);
        act(&mut app, 20, Action::StartType("họp nhóm t6 14h".into()));
        assert!(matches!(app.start.found.first(), Some(Found::Event(_))));
        let fx = act(&mut app, 30, Action::StartNav(ENTER));
        assert!(app.open.is_none());
        assert_eq!(app.saved.widgets.time.events.len(), 1);
        assert_eq!(app.saved.widgets.time.events[0].title, "họp nhóm");
        assert_eq!(app.pill, crate::app::Pill::Said("Đã thêm vào lịch".into()));
        assert!(fx.iter().any(|e| matches!(e, Effect::Save(_))));

        act(&mut app, 40, Action::StartButton);
        act(&mut app, 50, Action::StartType("việc mua sữa".into()));
        assert_eq!(app.start.found.first(), Some(&Found::Todo("mua sữa".into())));
        let fx = act(&mut app, 60, Action::StartNav(ENTER));
        assert!(app.open.is_none());
        assert_eq!(app.saved.todos.len(), 1);
        assert_eq!(app.saved.todos[0].text, "mua sữa");
        assert!(fx.iter().any(|e| matches!(e, Effect::Save(_))));
    }

    #[test]
    fn hiding_an_app_removes_it_from_all_search_and_pins_until_unhidden() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 1, Action::StartType("dis".into()));
        assert!(app.start.found.contains(&Found::App("discord".into())));

        let fx = act(&mut app, 2, Action::StartHide("discord".into(), true));
        assert!(fx.contains(&Effect::EditConfig(Edit::StartHidden(vec!["discord".into()]))));
        assert!(!app.start.found.contains(&Found::App("discord".into())));

        act(&mut app, 3, Action::StartGo(View::All));
        assert!(!cells(&app.start).iter().any(|(_, _, c)| *c == Cell::App("discord".into())));

        // Ẩn một app đang ghim thì nó biến mất khỏi trang chính, hiện lại thì quay lại.
        act(&mut app, 4, Action::StartGo(View::Home));
        act(&mut app, 5, Action::StartHide("a1".into(), true));
        assert!(!app.start.pinned.contains(&"a1".to_string()));
        act(&mut app, 6, Action::StartHide("a1".into(), false));
        assert!(app.start.pinned.contains(&"a1".to_string()));
    }

    #[test]
    fn pinned_only_hides_and_skips_loading_repos_and_recent() {
        let mut app = app(1080);
        app.config.start.pinned_only = true;
        app.start_pins();
        let fx = act(&mut app, 10, Action::StartButton);
        assert!(!fx.contains(&Effect::LoadStart), "pinned_only bật thì không đọc dự án và file gần đây");
        assert_eq!(home_counts(&app.start), (0, 0));
        assert!(cells(&app.start).iter().all(|(_, _, c)| matches!(c, Cell::App(_))));
    }

    #[test]
    fn ctrl_shift_enter_runs_app_as_admin_and_file_reveal_emits_effect() {
        let mut app = app(1080);
        act(&mut app, 0, Action::StartButton);
        act(&mut app, 10, Action::StartType("discord".into()));
        let fx = act(&mut app, 20, Action::StartNav(Nav::Enter { ctrl: true, shift: true }));
        assert!(fx.contains(&Effect::AppVerb("discord".into(), crate::msg::Verb::Admin)));

        let fx = act(&mut app, 30, Action::FileReveal(r"e:\a\b.txt".into()));
        assert!(fx.contains(&Effect::RevealFile(r"e:\a\b.txt".into())));
    }
}

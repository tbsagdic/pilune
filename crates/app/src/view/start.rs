//! Start: ô tìm, app ghim, dự án, file gần đây, tất cả ứng dụng, kết quả tìm và khung chi tiết.

use pilune_core::{t, tf};
use pilune_core::color::{BLACK, Color, MUTED, TILE, WARN, WHITE};
use pilune_core::data::{FileHit, FileKind, Installed, Pic, Repo};
use pilune_core::fmt;
use pilune_core::msg::{Action, RepoIn, Sys, Verb};
use pilune_core::search::{self, Found, SETTINGS, Setting};
use pilune_core::settings;
use pilune_core::start::{Cell, Folder, View, cells, home_counts, is_new, letter};
use pilune_core::widget::{self, Glyph};
use pilune_core::windows_pages::{self, Kind as WinKind};
use pilune_ui::layout;
use pilune_ui::node::{
    Align, Gesture, Key, Kind, Len, Live, Motion, Node, TextStyle, col, icon, pic, row, space, stack, text,
};

use super::{Cx, ellipsis};

pub fn restored_size((w, h): (u16, u16), bounds: (f32, f32)) -> (f32, f32) {
    let size = |share, limit: f32, min: f32| (f32::from(share) * limit / 10000.).round().max(min).min(limit);
    (size(w, bounds.0, 520.), size(h, bounds.1, 300.))
}

pub const START_W: f32 = 646.0;
/// Bề rộng khi đang tìm để chia hai cột: danh sách kết quả bên trái và khung chi tiết bên phải.
pub const START_SEARCH_W: f32 = 760.0;
const PAD: f32 = 20.0;
const INNER: f32 = START_W - 2.0 * PAD;
/// Lưới app ghim rộng hơn phần còn lại 8 px mỗi bên, để icon thẳng lề với chữ.
const GRID: f32 = INNER + 16.0;
/// Dòng kết quả thò ra ngoài lề trái từng này, để nền của dòng đang chọn ôm lấy icon thẳng lề.
const OUT: f32 = 9.0;
const DETAIL_W: f32 = 232.0;
const SPLIT_GAP: f32 = 14.0;
const SEARCH_LIST_W: f32 = START_SEARCH_W - (PAD - OUT) - PAD - DETAIL_W - SPLIT_GAP;
const DETAIL_PAD_X: f32 = 12.0;
const DETAIL_INNER: f32 = DETAIL_W - 2.0 * DETAIL_PAD_X;
const LIST_W: f32 = 578.0;
const LIST_H: f32 = 452.0;
const HOT: Color = WHITE.alpha(0.11);
const CHIP: Color = WHITE.alpha(0.12);

/// The card of Phone Link beside the page, with its margin.
const PHONE_W: f32 = 222.;

fn phone_app(cx: &Cx) -> Option<String> {
    let s = &cx.app.start;
    if !cx.app.config.start.phone_link || !s.found.is_empty() || s.view == View::All
        || s.folder.is_some() || s.moving.is_some() { return None; }
    s.apps.iter().find(|a| a.id.eq_ignore_ascii_case("Microsoft.YourPhone_8wekyb3d8bbwe!App"))
        .map(|a| a.id.clone())
}

fn phone_card(cx: &Cx, id: String) -> Node<Action> {
    let label = t!("Liên kết Điện thoại", "Phone Link");
    let mut lines = vec![row([pin_icon(cx, &id, 28.), text(label, 15., 650)]).gap(10.)];
    for notice in cx.app.notices.iter().filter(|n| n.is_phone_link()).take(3) {
        lines.push(ellipsis(&notice.title, 13., 500).max_w(168.).color(MUTED));
    }
    lines.push(row([text(t!("Mở", "Open"), 13., 600), icon("f-chevron-right", 12.)])
        .center().gap(8.).h(Len::Px(32.)).bg(CHIP).radius(12.));
    col(lines).gap(15.).pad(15., 18., 15., 16.).w(Len::Px(PHONE_W - 20.))
        .bg(CHIP).hover(HOT).radius(20.).button(label, Action::AppOpen(id))
}

pub fn start_width(cx: &Cx) -> f32 {
    let extra = if phone_app(cx).is_some() { PHONE_W } else { 0. };
    let available = if cx.app.config.start.from_button && cx.edge.vertical() {
        cx.screen_w() - cx.thickness() - cx.bar_gap() - 22.
    } else {
        cx.screen_w() - 24.
    };
    (base_width(cx) + extra).min(available.max(1.))
}

/// Bề rộng hiện tại của Start: giữ nguyên [`START_W`] ở trang chính và Tất cả, nới sang [`START_SEARCH_W`] khi tìm.
fn base_width(cx: &Cx) -> f32 {
    let width = if cx.app.start.found.is_empty() { cx.app.start.custom.map_or(START_W, |r| r.0) } else { START_SEARCH_W };
    width.min((cx.screen_w() - 24.).max(1.))
}

/// Page width before a narrower window scales the whole page down.
fn page_w(cx: &Cx) -> f32 {
    cx.app.start.custom.map_or(START_W, |(w, _)| w.max(START_W))
}

/// Page height the user chose, in the same units as [`page_w`].
fn page_h(cx: &Cx) -> Option<f32> {
    cx.app.start.custom.map(|(w, h)| h * w.max(START_W) / w.max(1.))
}

/// One of the two columns of projects and recent files.
fn column(cx: &Cx) -> f32 {
    (page_w(cx) - 2. * PAD - 8.) / 2.
}

/// Width of the All apps list, beside its letters.
fn list_w(cx: &Cx) -> f32 {
    page_w(cx) - START_W + LIST_W
}

/// Nội dung Start. Trang nào đang hiện thì đọc trong `cx.app.start`.
pub fn start(cx: &Cx) -> Node<Action> {
    let s = &cx.app.start;
    let w = if s.found.is_empty() { page_w(cx) } else { START_SEARCH_W };
    if let Some(view) = super::panel::file_preview(cx, w, LIST_H) { return view; }
    let motion = if s.folder.is_some() || s.view == View::All { Motion::PageForward } else { Motion::PageBack };
    let (name, body, foot) = if !s.found.is_empty() {
        ("start/found", found(cx), 14.0)
    } else if s.view == View::All {
        ("start/all", every_app(cx), 0.0)
    } else {
        (if s.folder.is_some() { "start/folder" } else { "start/home" }, home(cx), 0.0)
    };
    // Đang gõ thì danh sách đổi liên tục: mờ chéo, không trượt ngang.
    let motion = if foot > 0.0 { Motion::Slide } else { motion };
    let mut kids = vec![search_box(cx), col([body]).w(Len::Px(w)).key(Key::of(name), motion)];
    if foot > 0.0 {
        kids.push(blank(1.0, foot));
    } else if s.folder.is_some() || s.moving.is_some() {
        let help = if s.moving.is_some() && s.folder.is_none() {
            t!("Enter để gộp  ·  Ctrl+Enter để di chuyển", "Enter to group  ·  Ctrl+Enter to move")
        } else if s.moving.is_some() {
            t!("Enter để di chuyển", "Enter to move")
        } else {
            t!("Ctrl+P di chuyển  ·  Del đưa ra  ·  Shift+Enter đổi tên",
               "Ctrl+P move  ·  Del take out  ·  Shift+Enter rename")
        };
        kids.push(row([text(help, 12., 500).color(MUTED)]).center().h(Len::Px(52.)));
    } else {
        kids.push(footer(cx));
    }
    let mut page = col(kids).w(Len::Px(w));
    super::button_feedback(&mut page, None);
    // Menu của một app nằm ở cửa sổ khác, nên bấm vào chỗ trống của Start phải tự đóng nó.
    if s.menu.is_some() {
        page.label = Some(t!("Đóng menu", "Close menu").into());
        page = page.on(Gesture::Click, Action::StartMenu(None));
    } else if s.folder.is_some() || s.moving.is_some() {
        page.label = Some(t!("Quay lại", "Back").into());
        page = page.on(Gesture::Click, Action::Back);
    }
    let phone = phone_app(cx);
    let scale = if phone.is_some() { start_width(cx) / (w + PHONE_W) } else { start_width(cx) / w };
    if let Some((_, height)) = s.custom && s.found.is_empty() {
        page = page.h(Len::Px(height / scale));
    }
    if let Some(id) = phone {
        page = row([page, col([phone_card(cx, id)]).pad(0., 20., 20., 0.)]).align(Align::Start);
    }
    if scale < 1. { page.shrink(scale) } else { page }
}

fn blank(w: f32, h: f32) -> Node<Action> {
    Node::new(Kind::Space).size(w, h)
}

fn search_box(cx: &Cx) -> Node<Action> {
    use pilune_core::msg::Nav;
    let s = &cx.app.start;
    let editing = s.rename.is_some();
    let hint = if editing {
        t!("Tên thư mục", "Folder name")
    } else {
        t!("Tìm app, dự án, file, hoặc gõ lệnh", "Find apps, projects, files or commands")
    };
    let mut field = Node::new(Kind::Input {
        hint: hint.into(),
        style: TextStyle::new(15.0, 500),
        make: Action::StartType,
        live: Some(Live {
            value: s.rename.as_ref().unwrap_or(&s.query).clone(),
            turn: cx.app.start.refill,
            typed: if editing { |v| Action::StartFolder(Folder::Draft(v)) } else { Action::StartType },
            nav: if editing {
                |n| matches!(n, Nav::Enter { .. }).then_some(Action::StartFolder(Folder::Save))
            } else if s.view == View::Home && s.query.is_empty() {
                |n| matches!(n, Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::Enter { .. } | Nav::Pin | Nav::Delete)
                    .then_some(Action::StartNav(n))
            } else {
                |n| matches!(n, Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::Enter { .. }).then_some(Action::StartNav(n))
            },
        }),
        secret: false,
    })
    .key(Key::of("start-input"), Motion::Slide)
    .grow()
    .h(Len::Px(44.0))
    .align(Align::Center);
    if cx.app.start_background.is_some() { field.color = Some(WHITE); }
    field.label = Some(hint.into());
    let glyph = if editing { "f-text-t" } else { "f-search" };
    row([icon(glyph, 17.0).color(MUTED), field, kbd("esc")]).h(Len::Px(54.0)).gap(11.0).pad(PAD, 0.0, PAD, 0.0)
}

fn kbd(s: &str) -> Node<Action> {
    row([text(s, 12.0, 600).color(MUTED)]).h(Len::Px(23.0)).pad(8.0, 0.0, 8.0, 0.0).bg(CHIP).radius(7.0)
}

fn kbd_enter(prefix: Option<&str>) -> Node<Action> {
    let mut kids = Vec::with_capacity(2);
    if let Some(p) = prefix {
        kids.push(text(p, 11.0, 600).color(MUTED));
    }
    kids.push(icon("f-arrow-enter-left", 11.0).color(MUTED));
    row(kids).gap(3.0).h(Len::Px(20.0)).pad(6.0, 0.0, 6.0, 0.0).bg(CHIP).radius(6.0)
}

fn app_icon(cx: &Cx, id: &str, size: f32) -> Node<Action> {
    if let Some((_, icon)) = cx.app.browser_profiles.get(id) {
        return picture(Some(cx.app.custom_icons.get(id).unwrap_or(icon)), size);
    }
    let running = || cx.app.apps.iter().find(|a| a.id == id).and_then(|a| a.icon.as_ref());
    picture(cx.app.start.icons.get(id).or_else(running), size)
}

fn picture(p: Option<&Pic>, size: f32) -> Node<Action> {
    p.map_or_else(|| blank(size, size), |p| pic(p, size, size))
}

fn app_name<'a>(cx: &Cx<'a>, id: &'a str) -> &'a str {
    if let Some((name, _)) = cx.app.browser_profiles.get(id) { return name }
    cx.app.start.apps.iter().find(|a| a.id == id).map_or(id, |a| &a.name)
}

fn heading(s: &str) -> Node<Action> {
    row([text(s, 13.0, 600).color(MUTED)]).h(Len::Px(16.25)).pad(2.0, 0.0, 2.0, 0.0)
}

// ---- Trang chính ----

fn home(cx: &Cx) -> Node<Action> {
    let s = &cx.app.start;
    let (repos, files) = home_counts(s);
    let cells = cells(s);
    let at = |cell: &Cell| cells.iter().position(|c| c.2 == *cell);
    let hot = |i: Option<usize>| i.is_some() && i == s.picked;

    let all = row([text(t!("Tất cả ứng dụng", "All apps"), 13.0, 600), icon("f-chevron-right", 13.0).color(MUTED)])
        .h(Len::Px(32.0))
        .gap(3.0)
        .pad(10., 0., 10., 0.)
        .radius(10.)
        .key(Key::of("start-all"), Motion::Slide)
        .button(t!("Tất cả ứng dụng", "All apps"), Action::StartGo(View::All));
    let head = row([heading(t!("Đã ghim", "Pinned")), space(), all]).h(Len::Px(16.25));

    let head = if s.folder.is_some() || s.moving.is_some() {
        let back = row([icon("f-chevron-left", 16.)]).size(32., 32.).center().radius(10.).hover(CHIP)
            .button(t!("Quay lại", "Back"), Action::Back);
        let mut kids = vec![back];
        if s.moving.is_some() {
            kids.push(text(t!("Chọn vị trí mới", "Choose a destination"), 15., 600));
        } else if let Some(i) = s.folder {
            let g = &s.folders[i];
            let (label, op) = if s.rename.is_some() {
                (t!("Lưu", "Save"), Folder::Save)
            } else { (t!("Đổi tên", "Rename"), Folder::Rename) };
            kids.push(ellipsis(&g.name, 16., 600).grow());
            kids.push(row([text(label, 13., 600)]).h(Len::Px(32.)).pad(12., 0., 12., 0.)
                .radius(10.).bg(CHIP).hover(HOT).button(label, Action::StartFolder(op)));
        }
        inset(0., row(kids).h(Len::Px(36.)).gap(10.))
    } else {
        // Extend the hover plate into the margin, keeping the chevron in place.
        col([head]).pad(PAD, 0., PAD - 8., 0.)
    };

    let pins = s.tiles().into_iter().enumerate().map(|(i, id)| pinned(cx, i, id, hot(Some(i)))).collect::<Vec<_>>();
    let pins = pins.chunks(s.columns()).map(|line| row(line.to_vec()).align(Align::Start)).collect::<Vec<_>>();
    let mut kids = vec![head, col(pins).pad((START_W - GRID) / 2.0, 8.0, 0.0, 0.0)];
    if repos > 0 {
        let tiles = (0..repos).map(|i| repo(cx, &s.repos[i], at(&Cell::Repo(i)), hot(at(&Cell::Repo(i)))));
        kids.push(inset(14.0, heading(t!("Dự án", "Projects"))));
        kids.push(inset(8.0, two_columns(tiles.collect())));
    }
    if files > 0 {
        let rows = (0..files).map(|i| file(cx, &s.recent[i], hot(at(&Cell::File(i)))));
        kids.push(inset(14.0, heading(t!("Mở gần đây", "Recent"))));
        kids.push(inset(8.0, two_columns(rows.collect())));
    }
    let mut body = col(kids);
    // Ghim rất nhiều app thì cuộn được, hàng dưới luôn thấy.
    // The search box takes 54; without a chosen size, 10 more keep the page off the screen edge.
    let room = page_h(cx).unwrap_or(s.room - 24. - 10.) - 54. - 72.;
    let fits = (s.room <= 0.0 && s.custom.is_none()) || layout(cx.ink, &body, page_w(cx), f32::INFINITY).rect.h <= room;
    if !fits {
        if s.folder.is_none() && s.moving.is_none() {
            let title = t!("Tất cả ứng dụng", "All apps");
            let end = row([text(title, 13., 600), icon("f-chevron-right", 13.)])
                .center().gap(4.).size(page_w(cx) - 2. * PAD, 36.).radius(10.).hover(HOT)
                .button(title, Action::StartGo(View::All));
            body = col([body, inset(8., end)]);
        }
        // The 32 px All apps button extends 8 px above its heading. Include that
        // overhang in the scroll clip without shifting the text or the grid.
        let overhang = if s.folder.is_none() && s.moving.is_none() { 8. } else { 0. };
        body = body.pad(0., overhang, 0., 0.).max_h(room + overhang)
            .key(Key::of("start-home-scroll"), Motion::Slide).scroll();
        if let Some((_, _, Cell::App(id))) = s.picked.and_then(|i| cells.get(i)) {
            body = body.reveal(Key::at("start-app", id), s.reveal, false);
        }
        if overhang > 0. { body = below(-overhang, body); }
    }
    if s.custom.is_some() { body = body.h(Len::Px(room.max(1.))); }
    // With nothing to scroll here, scrolling down still leads to all apps.
    if fits && s.folder.is_none() && s.moving.is_none() {
        body = body.wheel(|steps| if steps < 0 { Action::StartGo(View::All) } else { Action::StartPick(None) });
    }
    body
}

fn below(top: f32, n: Node<Action>) -> Node<Action> {
    col([n]).pad(0.0, top, 0.0, 0.0)
}

/// Một phần của trang, thụt vào đúng lề.
fn inset(top: f32, n: Node<Action>) -> Node<Action> {
    col([n]).pad(PAD, top, PAD, 0.0)
}

fn two_columns(cells: Vec<Node<Action>>) -> Node<Action> {
    col(cells.chunks(2).map(|line| row(line.to_vec()).gap(8.0)).collect::<Vec<_>>()).gap(8.0)
}

fn pin_icon(cx: &Cx, id: &str, size: f32) -> Node<Action> {
    let icon = app_icon(cx, id, size);
    if cx.app.start_background.is_none() && cx.theme().surface.light && let Kind::Pic(p) = &icon.kind {
        // Transparent white glyphs disappear against a light Start surface.
        let mut pixels = p.0.px.as_chunks::<4>().0.iter().filter(|px| px[3] >= 192);
        if pixels.clone().next().is_some() && pixels.all(|px| px[..3].iter().all(|&c| c >= px[3] - 32)) {
            return icon.bg(Color::rgb(0x465266)).radius(size * 0.25);
        }
    }
    icon
}

fn pinned(cx: &Cx, i: usize, id: &str, hot: bool) -> Node<Action> {
    let s = &cx.app.start;
    let folder = s.folder_of(id).filter(|_| s.folder.is_none());
    let (name, image, action, spoken) = if let Some(index) = folder {
        let g = &s.folders[index];
        let tiles = g.apps.iter().take(4).map(|a| pin_icon(cx, a, 14.)).collect::<Vec<_>>();
        let rows = tiles.chunks(2).map(|icons| row(icons.to_vec()).gap(2.)).collect::<Vec<_>>();
        let image = col(rows).gap(2.).pad(2., 2., 2., 2.).size(34., 34.).radius(9.).bg(WHITE.alpha(0.16));
        let spoken = tf!("Thư mục {}, {} ứng dụng", "Folder {}, {} apps" | "Folder {}, {} app" if g.apps.len() == 1, g.name, g.apps.len());
        (g.name.as_str(), image, Action::StartFolder(Folder::Open(index)), spoken)
    } else {
        let name = app_name(cx, id);
        (name, pin_icon(cx, id, 34.), Action::AppOpen(id.into()), name.to_string())
    };
    let action = if let Some(from) = s.moving.as_ref().and_then(|p| s.tiles().iter().position(|t| *t == p)) {
        Action::StartFolder(Folder::Join(from, i))
    } else { action };
    let label = Node::new(Kind::Text(super::single_line(name), TextStyle { lines: 2, ..TextStyle::new(12.0, 500) }));
    // Khoá để trượt khi đổi chỗ, và để menu biết mọc ra từ đâu.
    let width = (page_w(cx) - (START_W - GRID)) / s.columns() as f32;
    let cell = col([image, label.max_w(width - 8.0).justify(Align::Center)])
        .size(width, 88.0)
        .align(Align::Center)
        .gap(7.0)
        .pad(4.0, 11.0, 4.0, 0.0)
        .radius(15.0)
        .bg(if s.moving.as_deref() == Some(id) { cx.theme().accent.alpha(0.25) } else if hot { HOT } else { WHITE.alpha(0.0) })
        .hover(HOT)
        .key(Key::at("start-app", id), Motion::Slide)
        .button(spoken, action)
        .on(Gesture::Right, Action::StartMenu(Some(id.into())))
        .sort(i as u64, Some(|from, step| Action::StartSort(from as usize, step)));
    let cell = if s.folder.is_none() { cell.sort_nest() } else { cell };
    let keyboard = s.moving.as_ref().and_then(|id| s.tiles().iter().position(|t| *t == id))
        .filter(|&from| hot && from != i).map(|from| (from, i, s.folder.is_none()));
    let Some((from, _, join)) = s.pin_target(cx.app.now).or(keyboard).filter(|t| t.1 == i) else { return cell };
    let accent = cx.theme().accent;
    let line = || space().size(3., 72.).radius(1.5).bg(accent);
    let mut layers = vec![if join { cell.bg(accent.alpha(0.45)) } else { cell }];
    if !join || keyboard.is_some() {
        layers.push(row([line()]).pad(if from < i { width - 3. } else { 0. }, 8., 0., 8.));
    }
    stack(layers).size(width, 88.)
}

fn repo_state(r: &Repo) -> String {
    let mut s = r.branch.clone();
    if r.dirty > 0 {
        s += &tf!(", {} file chưa commit", ", {} uncommitted files", r.dirty);
    }
    if r.ahead > 0 {
        s += &tf!(", {} commit chưa đẩy", ", {} unpushed commits", r.ahead);
    }
    if r.dirty == 0 && r.ahead == 0 {
        s += t!(", sạch", ", clean");
    }
    s
}

fn two_lines(name: &str, sub: &str) -> Node<Action> {
    col([ellipsis(name, 14.0, 600), ellipsis(sub, 13.0, 500).color(MUTED)]).grow()
}

fn repo(cx: &Cx, r: &Repo, at: Option<usize>, hot: bool) -> Node<Action> {
    let badge = row([icon("k-branch", 19.0)]).size(27.0, 27.0).center().bg(CHIP).radius(8.0);
    let mut kids = vec![badge, two_lines(&r.name, &repo_state(r))];
    if hot {
        // Icon thật của app nếu đã có sẵn trong bộ nhớ, không thì icon một màu.
        let tool = |names: [&str; 2], plain: &'static str, label: &str, how| {
            let known = cx.app.start.apps.iter().find(|a| names.contains(&a.name.as_str()));
            let image = known.and_then(|a| cx.app.start.icons.get(&a.id));
            let image = image.map_or_else(|| icon(plain, 18.0), |p| pic(p, 18.0, 18.0));
            row([image])
                .size(30.0, 30.0)
                .center()
                .radius(9.0)
                .bg(BLACK.alpha(0.3))
                .hover(CHIP)
                .button(format!("{label} {}", r.name), Action::RepoOpen(r.path.clone(), how))
                .on(Gesture::Enter, Action::StartPick(at))
                .on(Gesture::Leave, Action::StartPick(None))
        };
        kids.push(
            row([
                tool(["Visual Studio Code", "Code"], "f-code", t!("Mở bằng VS Code:", "Open in VS Code:"), RepoIn::Code),
                tool(["Terminal", "Windows Terminal"], "f-window-console", t!("Mở Terminal:", "Open terminal:"), RepoIn::Terminal),
            ])
            .gap(4.0),
        );
    }
    row(kids)
        .size(column(cx), 58.0)
        .gap(11.0)
        .pad(12.0, 0.0, if hot { 9.0 } else { 12.0 }, 0.0)
        .bg(if hot { WHITE.alpha(0.15) } else { TILE })
        .radius(15.0)
        .button(&r.name, Action::RepoOpen(r.path.clone(), RepoIn::Default))
        .on(Gesture::Enter, Action::StartPick(at))
        .on(Gesture::Leave, Action::StartPick(None))
}

fn file_icon(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Folder => "f-folder",
        FileKind::Code => "f-code",
        FileKind::Image => "f-image",
        FileKind::Document | FileKind::Other => "f-document",
    }
}

/// Nơi chứa và lúc mở gần nhất, ví dụ "du-an-web, 20 phút".
fn file_state(cx: &Cx, f: &FileHit) -> String {
    let when = f.used.map(|at| fmt::ago(at, cx.app.unix()));
    let when = when.as_deref().map(|w| w.strip_suffix(t!(" trước", " ago")).unwrap_or(w));
    [Some(f.folder.as_str()).filter(|s| !s.is_empty()), when].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn file(cx: &Cx, f: &FileHit, hot: bool) -> Node<Action> {
    let row = row([icon(file_icon(f.kind), 20.0).color(MUTED), two_lines(&f.name, &file_state(cx, f))])
        .size(column(cx), 46.0)
        .gap(12.0)
        .pad(12.0, 0.0, 12.0, 0.0)
        .radius(13.0)
        .bg(if hot { HOT } else { WHITE.alpha(0.0) })
        .hover(HOT)
        .button(&f.name, Action::FileOpen(f.path.clone()))
        .on(Gesture::Preview, Action::PreviewFile(f.path.clone()));
    if hot { row.on(Gesture::DefaultPreview, Action::PreviewFile(f.path.clone())) } else { row }
}

// ---- Tất cả ứng dụng ----

fn every_app(cx: &Cx) -> Node<Action> {
    let s = &cx.app.start;
    let back = row([icon("f-chevron-left", 16.0)])
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .bg(CHIP)
        .hover(WHITE.alpha(0.18))
        .button(t!("Quay lại", "Back"), Action::Back);
    let visible: Vec<&Installed> = s.visible_apps().collect();
    let count = text(tf!("{} app", "{} apps" | "{} app" if visible.len() == 1, visible.len()), 13.0, 500).color(MUTED);
    let toggle = if s.grid { t!("Danh sách", "List") } else { t!("Lưới", "Grid") };
    let choice = row([text(toggle, 13., 600)]).size(96., 28.).center().radius(9.).bg(CHIP).hover(HOT)
        .button(toggle, Action::StartGrid(!s.grid));
    let head = row([back, text(t!("Tất cả ứng dụng", "All apps"), 16.0, 600), space(), count, choice]).h(Len::Px(28.0)).gap(10.0);

    let mut groups: Vec<(char, Vec<(usize, &Installed)>)> = Vec::new();
    for (i, &app) in visible.iter().enumerate() {
        let l = letter(&app.name);
        match groups.last_mut() {
            Some(g) if g.0 == l => g.1.push((i, app)),
            _ => groups.push((l, vec![(i, app)])),
        }
    }
    let h = if let Some(h) = page_h(cx) { (h - 54. - 34. - 72.).max(1.) } else if s.room > 0.0 { LIST_H.min(s.room - 24.0 - 64.0 - 34.0 - 72.0) } else { LIST_H };
    let letters = groups.iter().map(|g| {
        row([text(g.0.to_string(), 12.0, 600).color(MUTED)])
            .center()
            .size(26.0, (h / groups.len() as f32).min(28.0))
            .radius(7.0)
            .hover(WHITE.alpha(0.14))
            .button(tf!("Tới chữ {}", "Jump to {}", g.0), Action::StartLetter(g.0))
    });
    let letters = col(letters.collect::<Vec<_>>()).justify(Align::Between).h(Len::Px(h));
    // Mỗi nhóm một lớp có khoá, để bấm cột chữ thì cuộn tới được.
    let sections = groups.iter().enumerate().map(|(n, (l, apps))| {
        let head = row([text(l.to_string(), 13.0, 600).color(MUTED)])
            .h(Len::Px(16.25))
            .pad(8.0, 0.0, 8.0, 0.0);
        let lines = apps.chunks(if s.grid { 6 } else { 2 }).map(|line| row(line.iter().map(|(i, a)| listed(cx, *i, a)).collect::<Vec<_>>()).gap(10.0));
        let lines = col(lines.collect::<Vec<_>>());
        col([head, below(4.0, lines)])
            .w(Len::Px(list_w(cx)))
            .pad(0.0, if n == 0 { 2.0 } else { 10.0 }, 0.0, 0.0)
            .key(Key::at("start-letter", l), Motion::Slide)
    });
    let mut list = col(sections.collect::<Vec<_>>())
        .size(list_w(cx), h)
        .key(Key::of("start-all-scroll"), Motion::Slide)
        .scroll();
    let target = match (s.letter, s.picked.and_then(|i| visible.get(i))) {
        (Some(l), _) => Some(Key::at("start-letter", l)),
        (_, Some(app)) => Some(Key::at("start-row", &app.id)),
        _ => None,
    };
    if let Some(target) = target {
        list = list.reveal(target, s.reveal, s.letter.is_some());
    }
    let body = row([list, letters]).gap(10.0).align(Align::Start);
    col([inset(0.0, head), body.pad(PAD, 6.0, 0.0, 0.0)])
}

fn listed(cx: &Cx, i: usize, app: &Installed) -> Node<Action> {
    let hot = cx.app.start.picked == Some(i);
    let label = cx.app.browser_profiles.get(&app.id).map_or(&app.name, |p| &p.0);
    let name = ellipsis(label, 14.0, 600);
    let mut kids = vec![app_icon(cx, &app.id, 22.0)];
    if is_new(app, cx.app.unix()) {
        kids.extend([name, blank(6.0, 6.0).bg(cx.theme().accent).radius(3.0)]);
    } else {
        // Đặt sẵn cỡ để khỏi phải đo chữ của vài trăm app.
        kids.push(name.grow().h(Len::Px(17.5)));
    }
    let n = if cx.app.start.grid {
        let width = (list_w(cx) - 50.) / 6.;
        col([app_icon(cx, &app.id, 30.), ellipsis(label, 12., 500).max_w(width - 4.)])
            .size(width, 74.).gap(6.).center()
    } else {
        row(kids).size((list_w(cx) - 10.0) / 2.0, 38.0).gap(11.0).pad(9.0, 0.0, 9.0, 0.0)
    }
        .radius(12.0)
        .hover(HOT)
        .button(label, Action::AppOpen(app.id.clone()))
        .on(Gesture::Right, Action::StartMenu(Some(app.id.clone())));
    // Chỉ dòng đang chọn hoặc đang mở menu mới cần khoá: hàng trăm lớp riêng thì tốn bộ nhớ vô ích.
    let menu = cx.app.start.menu.as_ref() == Some(&app.id);
    let n = if hot { n.bg(HOT) } else { n };
    match (hot, menu) {
        (_, true) => n.key(Key::at("start-app", &app.id), Motion::Slide),
        (true, _) => n.key(Key::at("start-row", &app.id), Motion::Slide),
        _ => n,
    }
}

// ---- Kết quả tìm và khung chi tiết ----

fn found(cx: &Cx) -> Node<Action> {
    let s = &cx.app.start;
    let picked = s.picked.unwrap_or(0).min(s.found.len().saturating_sub(1));
    let mark = blank(SEARCH_LIST_W, 58.0)
        .bg(WHITE.alpha(0.1))
        .radius(15.0)
        .key(Key::of("start-picked"), Motion::Stretch);
    let rows: Vec<Node<Action>> = s.found.iter().enumerate().map(|(i, f)| result(cx, i, f, SEARCH_LIST_W)).collect();
    // Danh sách có lớp riêng và không phụ thuộc `picked`, nên đổi dòng chọn chỉ vẽ lại khung chi tiết.
    let list_rows = col(rows).w(Len::Px(SEARCH_LIST_W)).key(Key::of("start-list"), Motion::Slide);
    let mark = row([mark]).pad(0.0, picked as f32 * 58.0, 0.0, 0.0);
    let list = stack([mark, list_rows]).w(Len::Px(SEARCH_LIST_W));

    let detail = s
        .found
        .get(picked)
        .map_or_else(|| blank(DETAIL_W, 1.0), |f| detail_pane(cx, picked, f))
        .key(Key::of("start-detail"), Motion::Slide);
    // Giữ chỗ cho khung cao nhất để ô tìm không nhảy khi đổi dòng. Khung đang chọn
    // đã được tính trong hàng nên chỉ cần đo các khung còn lại.
    let other_height = s.found.iter().enumerate()
        .filter(|(i, _)| *i != picked)
        .map(|(i, f)| layout(cx.ink, &detail_pane(cx, i, f), DETAIL_W, f32::INFINITY).rect.h)
        .fold(0.0, f32::max);
    let split = row([list, stack([blank(DETAIL_W, other_height), detail])])
        .gap(SPLIT_GAP)
        .align(Align::Start)
        .pad(PAD - OUT, 0.0, PAD, 0.0);

    let word = |s: &str| text(s, 14.0, 500).color(MUTED);
    let hint = row([kbd("↑↓"), word(t!("chọn", "select"))])
        .gap(7.0)
        .h(Len::Px(28.0))
        .pad(2.0, 0.0, 2.0, 0.0)
        .key(Key::of("start-hint"), Motion::Slide);
    col([split, inset(9.0, hint)])
}

struct Line {
    image: Node<Action>,
    name: String,
    sub: String,
}

fn setting_icon(s: Setting) -> &'static str {
    match s {
        Setting::Wifi => "f-wifi-1",
        Setting::Bluetooth => "f-bluetooth",
        Setting::Display => "f-desktop",
        Setting::Sound => "f-speaker-2",
        Setting::CleanRam => "f-broom",
        Setting::Layouts => "f-layout-column-two-split-right",
        Setting::Screenshot => "f-screenshot",
        Setting::Record => "f-video",
        Setting::TaskManager => "f-desktop-pulse",
        Setting::Pilune => "f-settings",
    }
}

fn result(cx: &Cx, i: usize, f: &Found, w: f32) -> Node<Action> {
    let plain = |name: &'static str| icon(name, 25.0);
    let line = |image, name: &str, sub: &str| Line { image, name: name.into(), sub: sub.into() };
    let l = match f {
        Found::Event(w) => line(icon("k-calendar", 25.0), &w.title, &pilune_core::when::summary(w, &cx.app.clock, &cx.app.config.clock)),
        Found::Todo(text) => line(plain("f-checkmark-circle"), text, t!("Việc cần làm", "To-do")),
        Found::App(id) => {
            let kind = if id.starts_with("steam:") { t!("Trò chơi Steam", "Steam game") } else { t!("Ứng dụng", "Apps") };
            line(app_icon(cx, id, 26.0), app_name(cx, id), kind)
        }
        Found::Repo(path) => {
            let repo = cx.app.start.repos.iter().find(|r| r.path == *path);
            let sub = repo.map_or(t!("Dự án", "Projects").to_string(), |r| tf!("Dự án, {}", "Project, {}", repo_state(r)));
            line(icon("k-branch", 26.0), repo.map_or(path, |r| &r.name), &sub)
        }
        Found::File(f) => line(plain(file_icon(f.kind)), &f.name, &file_state(cx, f)),
        Found::Setting(s) => {
            let name = SETTINGS.iter().find(|x| x.0 == *s).map_or("", |x| x.1);
            line(plain(setting_icon(*s)), name, t!("Trong Pilune", "In Pilune"))
        }
        Found::WindowsPage(idx) => {
            let page = windows_pages::get(*idx);
            let image = page
                .and_then(|p| cx.app.start.icons.get(p.icon_key()))
                .map_or_else(|| blank(26.0, 26.0), |p| pic(p, 26.0, 26.0));
            let kind = page.map_or("", |p| match p.kind {
                WinKind::Tool => t!(p.en, "Windows tools"),
                WinKind::Settings => t!(p.en, "Windows settings"),
            });
            line(image, page.map_or("", |p| p.name()), kind)
        }
        Found::Widget(id) => {
            let image = match cx.app.widgets.plugins.iter().find(|p| p.id == *id) {
                Some(p) => p.icon.as_ref().map_or(blank(0.0, 0.0), |g| super::widget::glyph(cx, g, 25.0)),
                None => super::widget::glyph(cx, &Glyph::Icon(widget::find(id).map_or("", |i| i.icon)), 25.0),
            };
            line(image, cx.app.cluster_name(id), t!("Tiện ích", "Widgets"))
        }
        Found::Calc { value, input } => line(plain("f-calculator"), value, input),
        Found::Power(plan) | Found::CancelPower(plan) => {
            let title = power_title(f, plan.label());
            line(plain("f-power"), &title, &plan.time(&cx.app.clock, cx.app.unix(), &cx.app.config.clock))
        }
        Found::Mode { title, current, .. } | Found::Control { title, current, .. } => line(plain("f-settings"), title, current),
        Found::Timer(n) => line(plain("f-timer"), &tf!("Hẹn giờ {n} phút", "{n} min timer"), t!("Bắt đầu ngay", "Start now")),
        Found::MusicTimer(n) => line(plain("f-timer"), &tf!("Tắt nhạc sau {n} phút", "Stop music in {n} min"), t!("Bắt đầu ngay", "Start now")),
        Found::Focus(n) => line(plain("f-weather-moon"), &tf!("Tập trung {n} phút", "Focus for {n} min"), t!("Bắt đầu ngay", "Start now")),
        Found::Port(n) => line(plain("f-globe"), &format!("localhost:{n}"), t!("Mở trong trình duyệt", "Open in browser")),
        Found::Chat(q) => line(plain("k-bot-sparkle"), &tf!("Hỏi AI: {q}", "Ask AI: {q}"), t!("Trò chuyện", "Chat")),
        Found::Web(q) => line(
            plain("f-globe"),
            &tf!("Tìm “{q}” trên web", "Search web for “{q}”"),
            &web_name(cx.app.config.start.web_target(q).0),
        ),
    };
    let title = if matches!(f, Found::Calc { .. }) {
        ellipsis(&l.name, 20.0, 600).color(cx.theme().accent)
    } else {
        ellipsis(&l.name, 16.0, 600)
    };
    let kids = vec![
        row([l.image]).size(38.0, 38.0).center().bg(CHIP).radius(11.0),
        col([title, ellipsis(&l.sub, 13.0, 500).color(MUTED)]).grow(),
    ];
    let n = row(kids)
        .size(w, 58.0)
        .gap(14.0)
        .pad(9.0, 0.0, 9.0, 0.0)
        .radius(15.0)
        .button(l.name, Action::StartRun(i))
        .on(Gesture::Enter, Action::StartPick(Some(i)));
    match f {
        Found::File(file) if i == cx.app.start.picked.unwrap_or(0) && file.kind != FileKind::Folder =>
            n.on(Gesture::DefaultPreview, Action::PreviewFile(file.path.clone())),
        Found::App(id) => n
            .key(Key::at("start-app", id), Motion::Slide)
            .on(Gesture::Right, Action::StartMenu(Some(id.clone()))),
        _ => n,
    }
}

struct DetailAction {
    icon: &'static str,
    label: &'static str,
    /// `None`: không có phím tắt; `Some(None)`: `↵`; `Some(Some("Ctrl"))`: `Ctrl ↵`.
    key: Option<Option<&'static str>>,
    action: Action,
}

fn power_title(f: &Found, label: &str) -> String {
    if matches!(f, Found::CancelPower(_)) {
        format!("{} · {label}", t!("Huỷ", "Cancel"))
    } else {
        label.into()
    }
}

fn detail_icon_box(inner: Node<Action>) -> Node<Action> {
    row([inner]).size(56.0, 56.0).center().bg(CHIP).radius(15.0)
}

fn last_used_label(cx: &Cx, id: &str) -> Option<String> {
    let key = search::trace(id);
    let u = cx.app.saved.uses.iter().find(|u| u.id == key)?;
    Some(tf!("Dùng {}", "Use {}", fmt::ago(u.last, cx.app.unix())))
}

fn detail_pane(cx: &Cx, picked: usize, f: &Found) -> Node<Action> {
    let run_now = Action::StartRun(picked);
    let mut infos: Vec<String> = Vec::new();
    let mut actions: Vec<DetailAction> = Vec::new();
    let mut accent_title = false;

    let (hero, name, kind_label): (Node<Action>, String, &'static str) = match f {
        Found::App(id) => {
            let is_steam = id.starts_with("steam:");
            let in_start = cx.app.start.pinned.contains(id);
            let on_bar = cx.app.config.apps.pinned.iter().flatten().any(|p| p == id);
            if let Some(used) = last_used_label(cx, id) {
                infos.push(used);
            } else if cx.app.start.apps.iter().find(|a| a.id == *id).is_some_and(|a| is_new(a, cx.app.unix())) {
                infos.push(t!("Mới cài", "New").into());
            }
            actions.push(DetailAction {
                icon: if is_steam { "f-play" } else { "f-open" },
                label: t!("Mở", "Open"),
                key: Some(None),
                action: Action::AppOpen(id.clone()),
            });
            if !is_steam {
                actions.push(DetailAction {
                    icon: "f-key",
                    label: t!("Quyền quản trị", "Administrator"),
                    key: Some(Some("Ctrl ⇧")),
                    action: Action::AppVerb(id.clone(), Verb::Admin),
                });
            }
            actions.push(DetailAction {
                icon: "f-folder-open",
                label: t!("Vị trí file", "File location"),
                key: None,
                action: Action::AppVerb(id.clone(), Verb::Location),
            });
            actions.push(DetailAction {
                icon: if in_start { "f-pin-off" } else { "f-pin" },
                label: if in_start { t!("Bỏ ghim Start", "Unpin Start") } else { t!("Ghim vào Start", "Pin to Start") },
                key: None,
                action: Action::StartPin(id.clone(), !in_start),
            });
            actions.push(DetailAction {
                icon: if on_bar { "f-pin-off" } else { "f-pin" },
                label: if on_bar { t!("Bỏ ghim thanh", "Unpin bar") } else { t!("Ghim lên thanh", "Pin to bar") },
                key: None,
                action: Action::AppPin(id.clone(), !on_bar),
            });
            actions.push(DetailAction {
                icon: "f-dismiss",
                label: t!("Ẩn khỏi Start", "Hide from Start"),
                key: None,
                action: Action::StartHide(id.clone(), true),
            });
            actions.push(DetailAction {
                icon: "f-delete",
                label: t!("Gỡ cài đặt", "Uninstall"),
                key: None,
                action: Action::AppVerb(id.clone(), Verb::Uninstall),
            });
            (
                app_icon(cx, id, 56.0),
                app_name(cx, id).to_string(),
                if is_steam { t!("Trò chơi Steam", "Steam game") } else { t!("Ứng dụng", "Apps") },
            )
        }
        Found::Repo(path) => {
            let repo = cx.app.start.repos.iter().find(|r| r.path == *path);
            let title = repo.map_or(path.as_str(), |r| r.name.as_str()).to_string();
            if let Some(r) = repo {
                infos.push(repo_state(r));
                if r.used > 0 {
                    infos.push(fmt::ago(r.used, cx.app.unix()));
                }
            }
            if cx.app.config.t3code.enabled {
                actions.push(DetailAction {
                    icon: "f-open",
                    label: t!("Mở trong T3 Code", "Open in T3 Code"),
                    key: Some(None),
                    action: Action::RepoOpen(path.clone(), RepoIn::Default),
                });
                actions.push(DetailAction {
                    icon: "f-code",
                    label: t!("Mở bằng VS Code", "Open in VS Code"),
                    key: Some(Some("Ctrl")),
                    action: Action::RepoOpen(path.clone(), RepoIn::Code),
                });
            } else {
                actions.push(DetailAction {
                    icon: "f-code",
                    label: t!("Mở bằng VS Code", "Open in VS Code"),
                    key: Some(None),
                    action: Action::RepoOpen(path.clone(), RepoIn::Default),
                });
            }
            actions.push(DetailAction {
                icon: "f-window-console",
                label: if cx.app.config.pilune_terminal() { t!("Terminal của Pilune", "Pilune terminal") } else { t!("Mở Terminal", "Open terminal") },
                key: Some(Some("⇧")),
                action: Action::RepoOpen(path.clone(), RepoIn::Terminal),
            });
            (detail_icon_box(icon("k-branch", 32.0)), title, t!("Dự án", "Projects"))
        }
        Found::File(f) => {
            if !f.folder.is_empty() {
                infos.push(f.folder.clone());
            }
            if let Some(at) = f.used {
                infos.push(fmt::ago(at, cx.app.unix()));
            }
            actions.push(DetailAction {
                icon: "f-open",
                label: t!("Mở", "Open"),
                key: Some(None),
                action: Action::FileOpen(f.path.clone()),
            });
            if f.kind != FileKind::Folder {
                actions.push(DetailAction {
                    icon: "f-document",
                    label: t!("Xem nhanh (F3)", "Preview (F3)"),
                    key: None,
                    action: Action::PreviewFile(f.path.clone()),
                });
            }
            actions.push(DetailAction {
                icon: "f-folder-open",
                label: t!("Mở thư mục chứa", "Open folder"),
                key: None,
                action: Action::FileReveal(f.path.clone()),
            });
            let kind = if f.kind == FileKind::Folder { t!("Thư mục", "Folder") } else { t!("File", "File") };
            (detail_icon_box(icon(file_icon(f.kind), 30.0)), f.name.clone(), kind)
        }
        Found::WindowsPage(idx) => {
            let page = windows_pages::get(*idx);
            let image = page
                .and_then(|p| cx.app.start.icons.get(p.icon_key()))
                .map_or_else(|| blank(56.0, 56.0), |p| pic(p, 56.0, 56.0));
            // Tên tiếng Anh giúp người dùng tiếng Việt đối chiếu, chiều ngược lại thì thừa.
            if let Some(p) = page.filter(|_| !pilune_core::lang::english()) {
                infos.push(p.en.to_string());
            }
            actions.push(DetailAction { icon: "f-open", label: t!("Mở", "Open"), key: Some(None), action: run_now });
            let kind = match page.map(|p| p.kind) {
                Some(WinKind::Tool) => t!("Công cụ Windows", "Windows tools"),
                _ => t!("Cài đặt Windows", "Windows settings"),
            };
            (image, page.map_or("", |p| p.name()).to_string(), kind)
        }
        Found::Setting(s) => {
            let name = SETTINGS.iter().find(|x| x.0 == *s).map_or("", |x| x.1);
            actions.push(DetailAction { icon: "f-open", label: t!("Mở", "Open"), key: Some(None), action: run_now });
            (detail_icon_box(icon(setting_icon(*s), 30.0)), name.to_string(), t!("Cài đặt Pilune", "Pilune settings"))
        }
        Found::Widget(id) => {
            let image = match cx.app.widgets.plugins.iter().find(|p| p.id == *id) {
                Some(p) => p.icon.as_ref().map_or(blank(32.0, 32.0), |g| super::widget::glyph(cx, g, 32.0)),
                None => super::widget::glyph(cx, &Glyph::Icon(widget::find(id).map_or("", |i| i.icon)), 32.0),
            };
            actions.push(DetailAction { icon: "f-open", label: t!("Mở", "Open"), key: Some(None), action: run_now });
            (detail_icon_box(image), cx.app.cluster_name(id).to_string(), t!("Tiện ích", "Widgets"))
        }
        Found::Calc { value, input } => {
            accent_title = true;
            infos.push(input.clone());
            actions.push(DetailAction { icon: "f-copy", label: t!("Chép", "Copy"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-calculator", 30.0)), value.clone(), t!("Phép tính", "Calculator"))
        }
        Found::Power(plan) | Found::CancelPower(plan) => {
            infos.push(plan.time(&cx.app.clock, cx.app.unix(), &cx.app.config.clock));
            let label = if matches!(f, Found::CancelPower(_)) { t!("Huỷ", "Cancel") } else { t!("Bắt đầu", "Start") };
            actions.push(DetailAction { icon: "f-timer", label, key: Some(None), action: run_now });
            (detail_icon_box(icon("f-power", 30.0)), power_title(f, plan.label()), t!("Hẹn giờ", "Timer"))
        }
        Found::Mode { title, current, .. } | Found::Control { title, current, .. } => {
            infos.push(current.clone());
            actions.push(DetailAction { icon: "f-checkmark-circle", label: t!("Áp dụng", "Apply"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-settings", 30.0)), title.clone(), t!("Trung tâm điều khiển", "Control Center"))
        }
        Found::Timer(n) => {
            infos.push(t!("Bắt đầu ngay", "Start now").into());
            actions.push(DetailAction { icon: "f-play", label: t!("Bắt đầu", "Start"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-timer", 30.0)), tf!("Hẹn giờ {n} phút", "{n} min timer"), t!("Hẹn giờ", "Timer"))
        }
        Found::MusicTimer(n) => {
            infos.push(t!("Bắt đầu ngay", "Start now").into());
            actions.push(DetailAction { icon: "f-play", label: t!("Bắt đầu", "Start"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-timer", 30.0)), tf!("Tắt nhạc sau {n} phút", "Stop music in {n} min"), t!("Hẹn giờ tắt nhạc", "Sleep timer"))
        }
        Found::Focus(n) => {
            infos.push(t!("Bắt đầu ngay", "Start now").into());
            actions.push(DetailAction { icon: "f-play", label: t!("Bắt đầu", "Start"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-weather-moon", 30.0)), tf!("Tập trung {n} phút", "Focus for {n} min"), t!("Tập trung", "Focus"))
        }
        Found::Port(n) => {
            infos.push(t!("Mở trong trình duyệt", "Open in browser").into());
            actions.push(DetailAction { icon: "f-open", label: t!("Mở", "Open"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-globe", 30.0)), format!("localhost:{n}"), t!("Cổng nội bộ", "Local port"))
        }
        Found::Event(w) => {
            infos.push(pilune_core::when::summary(w, &cx.app.clock, &cx.app.config.clock));
            actions.push(DetailAction { icon: "f-add", label: t!("Thêm", "Add"), key: Some(None), action: run_now });
            (detail_icon_box(icon("k-calendar", 32.0)), w.title.clone(), t!("Sự kiện lịch", "Calendar event"))
        }
        Found::Todo(t) => {
            actions.push(DetailAction { icon: "f-add", label: t!("Thêm", "Add"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-checkmark-circle", 30.0)), t.clone(), t!("Việc cần làm", "To-do"))
        }
        Found::Chat(q) => {
            actions.push(DetailAction {
                icon: "f-open",
                label: t!("Soạn câu hỏi", "Draft question"),
                key: Some(None),
                action: run_now,
            });
            (
                detail_icon_box(icon("k-bot-sparkle", 30.0)),
                tf!("Hỏi AI: {q}", "Ask AI: {q}"),
                t!("Trò chuyện", "Chat"),
            )
        }
        Found::Web(q) => {
            infos.push(web_name(cx.app.config.start.web_target(q).0));
            actions.push(DetailAction { icon: "f-open", label: t!("Mở", "Open"), key: Some(None), action: run_now });
            (detail_icon_box(icon("f-globe", 30.0)), tf!("Tìm “{q}” trên web", "Search web for “{q}”"), t!("Tìm trên web", "Search web"))
        }
    };

    let title_style = TextStyle { lines: 2, ..TextStyle::new(if accent_title { 20.0 } else { 15.0 }, 600) };
    let mut title_node = Node::new(Kind::Text(super::single_line(&name), title_style))
        .max_w(DETAIL_INNER)
        .justify(Align::Center);
    if accent_title {
        title_node = title_node.color(cx.theme().accent);
    }

    let mut head_kids = vec![hero, below(10.0, title_node), below(2.0, ellipsis(kind_label, 13.0, 500).color(MUTED))];
    for (idx, info) in infos.into_iter().take(2).enumerate() {
        head_kids.push(below(
            if idx == 0 { 4.0 } else { 2.0 },
            ellipsis(&info, 12.0, 500).color(MUTED).max_w(DETAIL_INNER),
        ));
    }
    let header = col(head_kids).align(Align::Center).w(Len::Px(DETAIL_INNER));

    let divider = row([blank(DETAIL_INNER, 1.0).bg(WHITE.alpha(0.08))]).pad(0.0, 12.0, 0.0, 8.0);

    let act_rows: Vec<Node<Action>> = actions
        .into_iter()
        .enumerate()
        .map(|(i, act)| {
            let primary = i == 0;
            let mut kids = vec![
                icon(act.icon, 14.0).color(if primary { WHITE } else { MUTED }),
                ellipsis(act.label, 13.0, if primary { 600 } else { 500 }).grow(),
            ];
            if let Some(prefix) = act.key {
                kids.push(kbd_enter(prefix));
            }
            let r = row(kids)
                .size(DETAIL_INNER, 32.0)
                .gap(8.0)
                .pad(8.0, 0.0, 8.0, 0.0)
                .radius(9.0)
                .hover(if primary { WHITE.alpha(0.15) } else { HOT })
                .button(act.label, act.action);
            if primary { r.bg(WHITE.alpha(0.09)) } else { r }
        })
        .collect();

    col([header, divider, col(act_rows).gap(2.0).w(Len::Px(DETAIL_INNER))])
        .w(Len::Px(DETAIL_W))
        .pad(DETAIL_PAD_X, 16.0, DETAIL_PAD_X, 10.0)
        .bg(TILE)
        .radius(15.0)
}

/// Tên trang tìm kiếm, lấy từ địa chỉ trong cấu hình.
fn web_name(template: &str) -> String {
    let host = template.split("://").nth(1).unwrap_or(template).split('/').next().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    match host {
        "google.com" => "Google".into(),
        "duckduckgo.com" => "DuckDuckGo".into(),
        "bing.com" => "Bing".into(),
        _ => host.into(),
    }
}

// ---- Hàng dưới ----

pub(super) fn picture_options(cx: &Cx) -> [(&'static str, bool, Action); 3] {
    use pilune_core::start::Picture;
    [
        (t!("Chọn ảnh", "Choose picture"), Picture::Custom),
        (t!("Tài khoản Windows", "Windows account"), Picture::Windows),
        (t!("Chữ cái đầu", "Initials"), Picture::Initials),
    ].map(|(label, source)| (label, cx.app.start.picture_source == source, Action::StartPicture(source)))
}

pub(super) fn account_face(cx: &Cx) -> Node<Action> {
    let accent = cx.theme().accent;
    let name = &cx.app.name;
    if let Some(photo) = &cx.app.start.picture {
        pic(photo, 30., 30.).radius(15.)
    } else {
        let initial: String = name.trim().chars().next().into_iter().flat_map(char::to_uppercase).collect();
        let face = if initial.is_empty() { icon("f-person", 16.0) } else { text(initial, 14.0, 700) };
        row([face.color(BLACK)]).size(30.0, 30.0).center().bg(accent).radius(15.0)
    }
}

fn footer(cx: &Cx) -> Node<Action> {
    use pilune_core::start::ACCOUNT_MENU;
    let name = &cx.app.name;
    let face = account_face(cx);
    let pending = cx.app.start.confirm;
    let question = match pending {
        Some(Sys::Restart) => t!("Khởi động lại?", "Restart?"),
        Some(Sys::ShutDown) => t!("Tắt máy?", "Shut down?"),
        _ => "",
    };
    let button = |image: &'static str, label: &str, what: Sys| {
        let asking = pending == Some(what);
        let label = if asking { question } else { label };
        let node = row([icon(image, 18.0).color(if asking { WARN } else { WHITE })])
            .size(36.0, 36.0)
            .center()
            .radius(11.0)
            .hover(CHIP)
            .button(label, Action::Sys(what))
            .tip(label);
        if asking { node.bg(WARN.alpha(0.18)) } else { node }
    };
    let hibernate = cx.app.can_hibernate.then(|| button("f-hibernate", t!("Ngủ đông", "Hibernate"), Sys::Hibernate));
    row([
        row([row([face]).pad(2.0, 0.0, 7.0, 0.0), ellipsis(name, 14.0, 600).max_w(220.0)])
            .h(Len::Px(36.0))
            .gap(4.0)
            .pad(0., 0., 10., 0.)
            .radius(11.0)
            .key(Key::at("start-app", ACCOUNT_MENU), Motion::Slide)
            .on(Gesture::Right, Action::StartMenu(Some(ACCOUNT_MENU.into())))
            .button(t!("Cài đặt Pilune", "Pilune settings"), Action::Settings(settings::Do::Open(settings::Tab::Hello))),
        row([text(question, 14.0, 600).color(WARN)]).grow().justify(Align::End),
        button("f-settings", t!("Cài đặt", "Settings"), Sys::Settings),
        button("f-lock-closed", t!("Khóa", "Lock"), Sys::Lock),
        button("f-sleep", t!("Ngủ", "Sleep"), Sys::Sleep),
    ].into_iter().chain(hibernate).chain([
        button("f-arrow-clockwise", t!("Khởi động lại", "Restart"), Sys::Restart),
        button("f-power", t!("Tắt máy", "Shut down"), Sys::ShutDown),
    ]).collect::<Vec<_>>())
    .h(Len::Px(72.0))
    .gap(4.0)
    .key(Key::of("start-foot"), Motion::Slide)
    .pad(PAD, 14.0, PAD, 14.0)
}

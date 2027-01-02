//! Cửa sổ Cài đặt. Cột trái là các trang, bên phải là từng nhóm dòng. Mọi công tắc ghi thẳng vào file cấu hình.

use pilune_core::color::{BAD, BLACK, Color, MUTED, TILE, WARN, WHITE, mix_color};
use pilune_core::config::{
    CoverQuality, Edge, FontWeight, FullscreenBar, Magnify, MotionFeel, MotionSpeed, OpenBy, Shape as BarShape, SnapTool, UiSize, Value, WeekStart,
};
use pilune_core::data::{GlassBlock, QuotaState, Rect, Tool, WallTab, WallsState};
use pilune_core::look::{self, CATALOG_FILTERS, CATALOG_PREFIX, CUSTOM_PREFIX, Corners, Material, PRESETS, WALLPAPER_ID};
use pilune_core::msg::{Action, Sys};
use pilune_core::settings::{self, Do, Settings, Side, Slot, Tab, ThemeColorSlot, Zone, zone_mark};
use pilune_core::tf;
use pilune_core::update::Update;
use pilune_core::widget::time::city_now;
use pilune_core::widget::{ALL, Group, Plugin, PluginState, WidgetId, zones};
use pilune_ui::node::{Align, Fill, Gesture, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic, row, shape, space, stack, text};

use super::cards::{blank, switch, title};
use super::{Cluster, Cx, ellipsis, library, small_button, tool_badge};

use pilune_core::{settings::rows::row as spec, t};

mod discord;
mod mail;
mod overview;
mod modes;
mod touchpad;
use pilune_core::settings::mail::Step as MailStep;

thread_local! {
    /// Width right of the side list while a page is being built.
    static PAGE_W: std::cell::Cell<f32> = const { std::cell::Cell::new(SIZE.0 - SIDE_W) };
}

/// Puts [`PAGE_W`] back when the page is done.
struct PageWidth(f32);

impl PageWidth {
    fn set(w: f32) -> Self {
        Self(PAGE_W.replace(w))
    }
}

impl Drop for PageWidth {
    fn drop(&mut self) {
        PAGE_W.set(self.0);
    }
}

pub(super) fn page_w() -> f32 {
    PAGE_W.get()
}

/// Width of the content on the right.
fn picked(cx: &Cx, s: &Settings) -> Option<WidgetId> {
    s.picked.filter(|&id| cx.app.zone_of(id).is_some() || cx.app.saved.desktop.contains_key(id))
}

pub(super) fn full_w() -> f32 {
    (page_w() - PAD * 2.0).min(MAX_W)
}

/// Space on both sides of the content.
pub(super) fn side_pad() -> f32 {
    (page_w() - full_w()) * 0.5
}

pub const SIZE: (f32, f32) = (900.0, 640.0);
const SIDE_W: f32 = 216.0;
const PAD: f32 = 26.0;
const HEAD_H: f32 = 60.0;
/// Bề rộng phần nội dung bên phải.
const MAX_W: f32 = 1040.;

/// Cỡ cửa sổ Cài đặt vừa vặn màn hình hiện tại (khi DPI cao kèm cỡ Rất lớn thì hạ chiều cao để không tràn).
pub fn window_size(cx: &Cx) -> (f32, f32) {
    if let Some(size) = cx.app.settings.as_ref().and_then(|s| s.window) { return size; }
    let max_h = (cx.screen_h() - 56.0).max(400.0);
    (SIZE.0, SIZE.1.min(max_h))
}

/// Tỉ lệ riêng cho cửa sổ Cài đặt để toàn bộ khung (kể cả nút Đóng) nằm gọn trong vùng khả dụng.
pub fn window_scale(room: Rect, base_scale: f32, size: (f32, f32)) -> f32 {
    let base = if base_scale.is_finite() && base_scale > 0.0 { base_scale } else { 1.0 };
    let max_w = (room.w as f32 - 16.0).max(1.0);
    let max_h = (room.h as f32 - 16.0).max(1.0);
    let fit_w = if size.0 > 0.0 { max_w / size.0 } else { base };
    let fit_h = if size.1 > 0.0 { max_h / size.1 } else { base };
    base.min(fit_w).min(fit_h).max(0.25)
}

/// Vị trí (pixel thật) và tỉ lệ riêng của cửa sổ Cài đặt đặt giữa vùng khả dụng.
pub fn fit_window(px: (i32, i32), base_scale: f32) -> ((f32, f32), f32) {
    const MIN_H: f32 = 400.0;
    let (w, h) = (px.0.max(1) as f32, px.1.max(1) as f32);
    let scale = base_scale.min(w / SIZE.0).min(h / MIN_H).max(0.25);
    ((w / scale, h / scale), scale)
}

pub fn window_placement(room: Rect, base_scale: f32, size: (f32, f32)) -> (i32, i32, f32) {
    let scale = window_scale(room, base_scale, size);
    let w_px = (size.0 * scale).ceil() as i32;
    let h_px = (size.1 * scale).ceil() as i32;
    let x = room.x + (room.w - w_px).max(0) / 2;
    let y = room.y + (room.h - h_px).max(0) / 2;
    (x, y, scale)
}
const HOVER: Color = WHITE.alpha(0.07);
const CHIP: Color = WHITE.alpha(0.12);
const CHIP_HOVER: Color = WHITE.alpha(0.18);

type N = Node<Action>;

fn act(what: Do) -> Action {
    Action::Settings(what)
}

fn put(section: &str, key: &str, value: Value) -> Action {
    act(Do::Put(section.into(), key.into(), value))
}

fn choose(section: &str, key: &str, value: &str) -> Action {
    put(section, key, Value::Text(value.into()))
}

pub fn settings(cx: &Cx, s: &Settings) -> N {
    let migrated;
    let s = if s.arrange && matches!(s.tab, Tab::Pill | Tab::Bar) {
        migrated = Settings { tab: if s.tab == Tab::Pill { Tab::Tiles } else { Tab::Widgets }, ..s.clone() };
        &migrated
    } else {
        s
    };
    let (win_w, win_h) = window_size(cx);
    let _page = PageWidth::set(win_w - SIDE_W);
    let theme = cx.theme();
    let searching = !s.find.trim().is_empty();
    let changes = if searching || s.mail.step != MailStep::List || s.discord.open || s.catalog_open {
        Vec::new()
    } else {
        pilune_core::config::page::changed(s.tab, &cx.app.config)
    };
    // A widget's own settings come from several pages, and none of those can be reset from here.
    let widget = !searching && s.tab == Tab::Widgets && picked(cx, s).is_some();
    let changes = if widget { Tab::ALL.iter().flat_map(|&t| pilune_core::config::page::changed(t, &cx.app.config)).collect() } else { changes };
    let motion = if s.back { Motion::PageBack } else { Motion::PageForward };
    let page = if searching {
        "search".to_string()
    } else {
        match s.plugin {
            Some(id) => format!("{:?}/{id}", s.tab),
            // Đổi nhóm trong kho thì danh sách mới bắt đầu lại từ đầu.
            None if s.tab == Tab::Bar && !s.arrange => "Bar/style".into(),
            None if widget => format!("Bar/widget/{}", s.picked.unwrap_or_default()),
            None if s.tab == Tab::Widgets && !s.query.trim().is_empty() => "Bar/tìm".into(),
            None if s.tab == Tab::Widgets => format!("Bar/{}", s.group.map_or("", Group::name)),
            None if s.tab == Tab::Mail && s.mail.step != MailStep::List => format!("Clock/{:?}", s.mail.step),
            None if s.tab == Tab::Pill && s.discord.open => "Pill/discord".into(),
            None if s.tab == Tab::Pill => {
                if s.arrange {
                    "Pill/tiles".into()
                } else {
                    "Pill/style".into()
                }
            }
            None if s.tab == Tab::Look && s.catalog_open => "Look/catalog".into(),
            None if s.tab == Tab::Walls => format!("Walls/{:?}", s.wall),
            None => format!("{:?}", s.tab),
        }
    };
    let main: Vec<N> = if !searching && matches!(s.tab, Tab::Tiles | Tab::Sort) {
        let show_related = win_h >= 520. && !s.tab.page().related.is_empty();
        let height = win_h - HEAD_H - if show_related { 48. } else { 0. };
        let editor = if s.tab == Tab::Tiles { pill_editor(cx, s, height) } else { super::sort::settings_page(cx, s, height) };
        let mut out = vec![editor.key(Key::at("settings-page", page), motion)];
        if show_related {
            let mut links = vec![title(t!("Cài đặt liên quan", "Related settings"))];
            for &id in s.tab.page().related {
                let target = spec(id);
                links.push(button(target.tab.name(), act(Do::Jump { tab: target.tab, row: (target.title)().into() })).tip(target.tab.path()));
            }
            out.push(row(links).gap(10.).align(Align::Center).pad(side_pad(), 0., side_pad(), 0.).h(Len::Px(48.)));
        }
        out
    } else if !searching && s.tab == Tab::Look && s.catalog_open {
        vec![theme_catalog_page(cx, s, win_h - HEAD_H).key(Key::at("settings-page", page), motion)]
    } else {
        // Mô hình của thanh đứng yên ở trên, nên thêm bớt gì trong kho bên dưới cũng thấy ngay.
        let (model, model_h) = match s.tab {
            Tab::Widgets if !searching => {
                let (store, h) = match picked(cx, s) {
                    Some(id) => widget_head(cx, id),
                    None => store_head(s),
                };
                (Some(col([model(cx, s), store])), MODEL_H + h)
            }
            Tab::Apps if !searching => {
                // Thanh ở dưới thì ô app cao hơn hẳn để icon nở lên trên, tràn khỏi ô xem trước này.
                let demo = Cx { apps_cap: Some(8), preview_width: Some(full_w()), pointer: None, edge: Edge::Top, ..*cx };
                let apps = super::cluster(&demo, super::Cluster::Apps).inert();
                (Some(row([apps]).center().size(win_w - SIDE_W, 66.)), 66.)
            }
            Tab::Clock if !searching && s.mail.step == MailStep::List => {
                let date = ellipsis(cx.app.bar_date(), 13., 500).color(MUTED).max_w(160.);
                let time = text(cx.app.bar_time(), 14., 600).color(WHITE);
                let clock = if cx.app.config.clock.two_lines { col([time, date]).center() } else { row([date, time]).gap(8.).center() };
                let sample = row([icon("f-wifi-1", 14.), clock]).gap(10.).center().size(full_w(), 52.).radius(16.).bg(cx.theme().surface.notch);
                (Some(row([sample]).pad(side_pad(), 0., side_pad(), 10.)), 62.)
            }
            _ => (None, 0.0),
        };
        let mut rows = if searching { search_results(cx, &s.find) } else { body(cx, s) };
        if !changes.is_empty() {
            mark_changes(&mut rows, &changes, theme.accent);
        }
        let highlighted = !searching && s.highlight.as_deref().is_some_and(|target| apply_highlight(&mut rows, target, theme.accent));
        if !searching && s.plugin.is_none() && s.mail.step == MailStep::List && !s.tab.page().related.is_empty() {
            rows.push(group(t!("Cài đặt liên quan", "Related settings"), related(s.tab)));
        }
        // Lớp riêng từng nhóm để Composition chỉ vẽ trước một khung nhìn khi cuộn.
        if !searching {
            let prefix = format!("settings-group/{page}/{}", s.advanced);
            for (i, row) in rows.iter_mut().enumerate() {
                if row.key.is_none() {
                    row.key = Some(Key::at(&prefix, i));
                    row.motion = Motion::Jump;
                }
            }
        }
        let body = col(rows)
            .pad(side_pad(), 8.0, side_pad(), PAD)
            .w(Len::Px(win_w - SIDE_W))
            .h(Len::Px(win_h - HEAD_H - model_h))
            .scroll()
            .key(Key::at("settings-page", page), motion);
        // Cuộn tới dòng vừa nhảy từ ô tìm, hoặc danh sách thành phố đang mở ở cuối trang.
        let body = if highlighted {
            body.reveal(Key::of("settings-highlight"), s.turn, false)
        } else if !searching && s.tab == Tab::Mail && s.mail.reveal_list {
            body.reveal(Key::of("mail-accounts"), s.turn, false)
        } else if !searching && s.editing == Some(Slot::Zone) {
            body.reveal(Key::of("zone-pick"), s.turn, false)
        } else {
            body
        };
        model.into_iter().chain([body]).collect()
    };
    let page: Vec<N> = std::iter::once(head(cx, s, !changes.is_empty() && !widget)).chain(main).collect();
    let mut window = row([side(s, win_h), col(page).w(Len::Px(win_w - SIDE_W)).h(Len::Px(win_h))])
        .align(Align::Start)
        .size(win_w, win_h)
        .fill(Fill::Down(vec![(0.0, theme.top), (300.0, theme.surface.window_bottom)]));
    super::button_feedback(&mut window, None);
    window
}

fn related(tab: Tab) -> Vec<N> {
    tab.page().related.iter().map(|&id| {
        let target = spec(id);
        let name = (target.title)();
        let path = target.tab.path();
        line(vec![icon(target.tab.page().icon, 17.), words(name, &path), icon("f-chevron-right", 14.)])
            .h(Len::Px(54.)).radius(10.).hover(HOVER)
            .button(name, act(Do::Jump { tab: target.tab, row: name.into() }))
    }).collect()
}

fn side(s: &Settings, win_h: f32) -> N {
    use settings::nav::Category;
    const TITLE_H: f32 = 48.;
    const FIND_H: f32 = 44.;
    const ROW_H: f32 = 31.;
    let searching = !s.find.trim().is_empty();
    let current = s.tab.page().category;
    let room = (win_h - TITLE_H - FIND_H - 6.).max(ROW_H);
    let mut tabs = Vec::with_capacity(17);
    let mut add = |label: &str, image, tab, nested: bool, active: bool| {
        let weight = if nested && !active { 500 } else { 600 };
        let item = if nested {
            row([ellipsis(label, 12., weight).grow()])
        } else {
            row([icon(image, 15.), ellipsis(label, 12.5, weight).grow()])
        }
            .gap(8.).pad(if nested { 19. } else { 5. }, 0., 4., 0.)
            .size(SIDE_W - 24., ROW_H).radius(9.).hover(HOVER)
            .button(label, act(Do::Open(tab))).control(pilune_ui::node::Control::ListItem);
        tabs.push(if active && !searching { item.bg(WHITE.alpha(0.13)).key(Key::of("active-page"), Motion::Jump) } else { item });
    };
    for category in Category::ALL {
        let first = category.first();
        let single = category.pages().nth(1).is_none();
        let expanded = category == current && !single;
        let image = first.page().icon;
        add(category.name(), image, first, false, single && category == current);
        if expanded {
            for tab in category.pages() {
                add(tab.name(), tab.page().icon, tab, true, tab == s.tab);
            }
        }
    }
    let find_input = Node::new(Kind::Input {
        hint: t!("Tìm cài đặt", "Find settings").into(),
        style: TextStyle::new(13.5, 500),
        make: |t| act(Do::Find(t)),
        live: Some(Live { value: s.find.clone(), turn: s.turn, typed: |t| act(Do::Find(t)), nav: |_| None }),
        secret: false,
    })
    .grow()
    .key(Key::of("settings-find"), Motion::Slide);
    // Giữ bàn phím ở biểu mẫu thư, tránh gõ mật khẩu vào ô tìm cài đặt.
    let find_input = if s.mail.step == MailStep::List && !(s.tab == Tab::Pill && s.discord.open) {
        find_input
    } else {
        find_input.inert()
    };
    let find_box = row([icon("f-search", 14.0).color(MUTED), find_input])
        .gap(7.0)
        .align(Align::Center)
        .w(Len::Px(SIDE_W - 24.0))
        .h(Len::Px(34.0))
        .pad(10.0, 0.0, 10.0, 0.0)
        .bg(BLACK.alpha(0.35))
        .radius(10.0);
    let nav = if ROW_H * tabs.len() as f32 > room {
        col(tabs)
            .h(Len::Px(room))
            .scroll()
            .key(Key::of("settings-side"), Motion::Jump)
            .reveal(Key::of("active-page"), s.turn.wrapping_mul(64) + s.tab as u32, false)
    } else {
        col(tabs)
    };
    col([
        row([text(t!("Cài đặt", "Settings"), 16.0, 600)]).h(Len::Px(TITLE_H)).pad(11.0, 0.0, 0.0, 0.0),
        row([find_box]).h(Len::Px(FIND_H)).align(Align::Start),
        nav,
    ])
    .pad(12.0, 0.0, 12.0, 0.0)
    .w(Len::Px(SIDE_W))
    .h(Len::Px(win_h))
    .bg(BLACK.alpha(0.22))
}

fn head(cx: &Cx, s: &Settings, changed: bool) -> N {
    let round = |name: &'static str, label: &str, a: Action| {
        row([icon(name, 14.0)]).size(28.0, 28.0).center().radius(14.0).bg(CHIP).hover(CHIP_HOVER).button(label, a)
    };
    let mut kids = vec![];
    let name = if !s.find.trim().is_empty() {
        t!("Tìm cài đặt", "Find settings").to_string()
    } else if s.tab == Tab::Look && s.catalog_open {
        kids.push(round("f-chevron-left", t!("Quay lại", "Back"), act(Do::CatalogOpen(false))));
        t!("Kho chủ đề", "Theme gallery").to_string()
    } else {
        match s.plugin {
            Some(id) => {
                kids.push(round("f-chevron-left", t!("Quay lại", "Back"), act(Do::Plugin(None))));
                cx.app.cluster_name(id).to_string()
            }
            None => {
                if let Some(tab) = s.tab.page().parent {
                    kids.push(round("f-chevron-left", tab.name(), act(Do::Open(tab))));
                }
                s.tab.name().to_string()
            }
        }
    };
    if s.find.trim().is_empty() && s.tab != Tab::Hello {
        let category = s.tab.page().category;
        let single = category.name() == s.tab.name();
        let crumb = |label: &str, tab, size| {
            // One short syllable, such as 바, still needs a target of 28 px.
            let side = if label.chars().count() == 1 { 8. } else { 6. };
            row([text(label, size, 600)]).pad(side, 0., side, 0.).h(Len::Px(28.)).radius(6.).hover(HOVER).button(label, act(Do::Open(tab)))
        };
        let arrow = || icon("f-chevron-right", 12.).color(MUTED);
        let mut parts = vec![crumb(category.name(), category.first(), if single { 14. } else { 13. })];
        if !single {
            parts.extend([arrow(), crumb(s.tab.name(), s.tab, 14.)]);
        }
        let detail = s.catalog_open || s.plugin.is_some();
        if detail {
            parts.extend([arrow(), ellipsis(&name, 15., 600).grow().tip(&name)]);
        }
        kids.push(overview::miniature(cx, s.tab.page().area));
        let path = row(parts).gap(3.);
        let hint = s.highlight.as_deref().unwrap_or_else(|| s.tab.about());
        let color = if s.highlight.is_some() { cx.theme().accent } else { MUTED };
        kids.push(if detail { path.grow() } else { col([path, ellipsis(hint, 12., 500).color(color).tip(hint)]).grow() });
    } else {
        let mut title = vec![ellipsis(name, 20., 600)];
        if s.find.trim().is_empty() && s.tab == Tab::Hello {
            title.push(ellipsis(s.tab.about(), 13., 500).color(MUTED));
        }
        kids.push(col(title).grow());
    }
    if s.find.trim().is_empty() && s.mail.step == MailStep::List && !s.catalog_open {
        let compact = s.tab.path().chars().count() > 40;
        if s.page_undo.is_some() {
            kids.push(button(if compact { t!("Hoàn tác", "Undo") } else { t!("Hoàn tác", "Undo reset") }, act(Do::UndoPage)));
        } else if changed {
            kids.push(button(if compact { t!("Đặt lại", "Reset") } else { t!("Đặt lại mục này", "Reset this page") }, act(Do::ResetPage)).tip(t!(
                "Chỉ đặt lại tuỳ chọn trên trang này. Có thể hoàn tác trước khi rời trang.",
                "Reset this page’s preferences. Undo before leaving this page."
            )));
        }
    }
    kids.push(round("f-subtract", t!("Thu nhỏ", "Minimize"), act(Do::Minimize)));
    kids.push(round("f-arrow-maximize", t!("Phóng to hoặc khôi phục", "Maximize or restore"), act(Do::Maximize)));
    kids.push(round("f-dismiss", t!("Đóng", "Close"), act(Do::Close)));
    row(kids).gap(8.0).h(Len::Px(HEAD_H)).pad(side_pad(), 0.0, 16.0, 0.0).w(Len::Px(page_w()))
}

struct SettingHit {
    tab: Tab,
    name: String,
    sub: String,
}

/// Lấy `(tên, mô tả phụ)` của một dòng cài đặt ngay trong cây giao diện của từng trang.
fn row_title(n: &N) -> Option<(&str, &str)> {
    let Kind::Row(kids) = &n.kind else { return None };
    if let Some(label) = n.label.as_deref()
        && n.on.iter().any(|(_, action)| matches!(action,
            Action::Settings(Do::Reset(Some(false)) | Do::ToggleSpacing | Do::Edit(Some(Slot::Calendar | Slot::Append(..)))) ))
    {
        return Some((label, ""));
    }
    if !n.on.is_empty() || kids.len() < 2 {
        return None;
    }
    if let Kind::Text(title, st) = &kids[0].kind
        && (st.size - 14.0).abs() < 0.1
        && st.weight == 600
    {
        return Some((title.as_str(), ""));
    }
    for kid in kids.iter().take(2) {
        if let Kind::Col(wk) = &kid.kind
            && let Some(Kind::Text(title, st)) = wk.first().map(|c| &c.kind)
            && (st.size - 14.0).abs() < 0.1
            && st.weight == 600
        {
            let sub = wk
                .get(1)
                .and_then(|c| match &c.kind {
                    Kind::Text(s, _) => Some(s.as_str()),
                    _ => None,
                })
                .unwrap_or("");
            return Some((title.as_str(), sub));
        }
    }
    None
}

fn ranked_hits(_cx: &Cx, query: &str) -> Vec<SettingHit> {
    settings::rows::search(query).into_iter().map(|entry| SettingHit {
        tab:entry.tab, name:(entry.title)().into(),
        sub: if entry.advanced { t!("Nâng cao","Advanced").into() } else {String::new()},
    }).collect()
}

pub fn search_index_hits(cx: &Cx, query: &str) -> Vec<(Tab, String)> {
    ranked_hits(cx, query).into_iter().map(|h| (h.tab, h.name)).collect()
}

fn search_results(cx: &Cx, query: &str) -> Vec<N> {
    let hits = ranked_hits(cx, query);
    if hits.is_empty() {
        return vec![note(t!("Thử từ ngắn hơn như “màu”, “nhạc” hoặc “ẩn thanh”.", "Try a shorter term like “color”, “music” or “hide bar”."))];
    }
    let rows: Vec<N> = hits
        .into_iter()
        .map(|h| {
            let path = h.tab.path();
            let page_tag = row([ellipsis(&path, 11.5, 600).max_w(300.).color(MUTED).tip(&path)])
                .h(Len::Px(26.0))
                .pad(10.0, 0.0, 10.0, 0.0)
                .center()
                .radius(8.0)
                .bg(WHITE.alpha(0.08));
            let height = if h.sub.is_empty() { 44.0 } else { 54.0 };
            let label = format!("{} ({path})", h.name);
            line(vec![words(&h.name, &h.sub), page_tag])
                .h(Len::Px(height))
                .radius(11.0)
                .hover(HOVER)
                .button(label, act(Do::Jump { tab:h.tab,row:h.name }))
        })
        .collect();
    vec![group("", rows)]
}

/// Tô sáng dòng cài đặt vừa nhảy tới từ kết quả tìm và gắn khoá để khung cuộn tự cuộn tới nó.
fn apply_highlight(nodes: &mut [N], target: &str, accent: Color) -> bool {
    let alias = if target == t!("Kính mờ", "Frosted glass") { Some(t!("Chất liệu nền", "Background")) } else { None };
    let plain = target.split_once(" (").map(|(head, _)| head);
    for n in nodes {
        if row_title(n).is_some_and(|(name, _)| name == target || alias == Some(name) || plain == Some(name))
            || matches!(&n.kind, Kind::Text(name, _) if name == target)
            || n.label.as_deref() == Some(target)
        {
            n.fill = Some(Fill::Color(accent.alpha(0.24)));
            n.radius = n.radius.max(12.0);
            n.key = Some(Key::of("settings-highlight"));
            n.motion = Motion::Slide;
            return true;
        }
        match &mut n.kind {
            Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => {
                if apply_highlight(k, target, accent) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn changed(n: &N, changes: &[pilune_core::config::page::Field]) -> bool {
    n.on.iter().any(|(_, action)| match action {
        Action::Settings(Do::Put(section, key, _) | Do::Edit(Some(Slot::Text(section, key)))) => changes.contains(&(section.as_str(), key.as_str())),
        Action::Settings(Do::ToggleLanguageMenu) => changes.contains(&("appearance", "language")),
        Action::Settings(Do::ToggleMaterialMenu) => changes.contains(&("appearance", "material")),
        Action::Settings(Do::ToggleBlankMenu(middle)) => changes.contains(&("bar", if *middle { "middle_click" } else { "double_click" })),
        _ => false,
    }) || (n.key == Some(Key::of("background_opacity")) && changes.contains(&("bar", "background_opacity")))
        || (n.key == Some(Key::of("app_position")) && changes.contains(&("bar", "app_alignment")))
        || (n.key == Some(Key::of("icon_spacing")) && changes.contains(&("bar", "icon_spacing")))
        || (n.key == Some(Key::at("switch-slider", true)) && changes.contains(&("start", "alt_tab_dim")))
        || (n.key == Some(Key::at("switch-slider", false)) && changes.contains(&("start", "alt_tab_size")))
        || [("bar-radius", "bar", "radius"), ("bar-side", "bar", "side_gap"), ("bar-spacing", "bar", "gap"), ("bar-spacing", "bar", "side_gap")].iter().any(|(id, section, key)| n.key == Some(Key::of(id)) && changes.contains(&(section, key)))
        || [("bar-size", "height", "icon_size"), ("bar-style", "gap", "shadow")].iter().any(|(id, a, b)| {
            n.key == Some(Key::at(id, true)) && changes.contains(&("bar", a)) || n.key == Some(Key::at(id, false)) && changes.contains(&("bar", b))
        })
        || match &n.kind {
            Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => kids.iter().any(|k| changed(k, changes)),
            _ => false,
        }
}

fn mark_changes(nodes: &mut [N], changes: &[pilune_core::config::page::Field], accent: Color) {
    for node in nodes {
        if row_title(node).is_some() && changed(node, changes) {
            if let Kind::Row(kids) = &mut node.kind {
                kids.insert(0, blank(Len::Px(6.), 6.).radius(3.).bg(accent)
                    .tip(t!("Đã thay đổi", "Changed from default")));
            }
        } else if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &mut node.kind {
            mark_changes(kids, changes, accent);
        }
    }
}

fn advanced(s: &Settings, rows: &mut Vec<N>, extra: impl FnOnce() -> Vec<N>) {
    let name = t!("Nâng cao", "Advanced");
    let bar = row([icon(if s.advanced { "f-chevron-down" } else { "f-chevron-right" }, 14.), text(name, 14., 600)])
        .gap(10.).pad(14., 0., 14., 0.).size(full_w(), 40.).radius(10.).bg(CHIP).hover(CHIP_HOVER)
        .button(name, act(Do::Advanced));
    rows.push(col([bar]).pad(0., 0., 0., if s.advanced { 16. } else { 20. }));
    if s.advanced {
        rows.extend(extra());
    }
}

fn body(cx: &Cx, s: &Settings) -> Vec<N> {
    match s.tab {
        Tab::Hello => overview::hello(cx, s),
        Tab::Widgets => match picked(cx, s) {
            Some(id) => std::iter::once(on_the_bar(cx, id)).chain(widget_options(cx, s, id)).collect(),
            None => bar(cx, s),
        },
        Tab::Desktop => desktop_gallery(cx),
        Tab::Tiles => vec![],
        Tab::Bar => bar_style(cx, s),
        Tab::Look => look(cx, s),
        Tab::Walls => walls(cx, s),
        Tab::Pill => pill(cx, s),
        Tab::Music => music(cx, s),
        Tab::Alerts => alerts(cx, s),
        Tab::Plugins => match s.plugin.and_then(|id| cx.app.widgets.plugins.iter().chain(&cx.app.widgets.integrations).find(|p| p.id == id)) {
            Some(p) => plugin(cx, s, p),
            None => plugins(cx),
        },
        Tab::Apps => apps(cx, s),
        Tab::Start => start(cx, s),
        Tab::Ai => ai(cx, s),
        Tab::Clock => clock(cx, s),
        Tab::Memory => memory(cx, s),
        Tab::Sort => vec![],
        Tab::Language => vec![language_group(cx, s)],
        Tab::Displays => vec![corners(cx, s), monitor_options(cx, s).unwrap_or_else(|| {
            let msg = t!(
                "Các tuỳ chọn cho nhiều màn hình sẽ hiện khi bạn nối thêm màn hình.",
                "Options for multiple displays appear when you connect another screen."
            );
            let body = Node::new(Kind::Text(msg.into(), TextStyle { lines: 2, line: 1.4, ..TextStyle::new(13.5, 500) }))
                .color(MUTED)
                .grow();
            group(t!("Nhiều màn hình", "Multiple displays"), vec![line(vec![body]).h(Len::Px(46.0))])
        })],
        Tab::Switch => switch_group(cx, s),
        Tab::Status => status(cx, s),
        Tab::Glass => glass(cx, s),
        Tab::Text => text_motion(cx, s),
        Tab::Focus => focus(cx, s),
        Tab::Keys => keys(cx, s),
        Tab::Capture => capture(cx, s),
        Tab::Terminal => terminal(cx, s),
        Tab::Calendar => calendar(cx, s),
        Tab::Mail => mail_page(cx, s),
        Tab::Weather => weather(cx, s),
        Tab::Downloads => downloads(cx, s),
        Tab::Chat => chat(cx, s),
        Tab::Developer => developer(cx, s),
        Tab::Startup => startup(cx, s),
        Tab::Backup => backup(cx, s),
        Tab::Privacy => privacy(cx),
        Tab::About => about(cx, s),
    }
}

// ---- Mảnh dùng chung ----

/// Một nhóm dòng trong cùng một ô bo góc, có tên ở trên.
fn desktop_gallery(cx: &Cx) -> Vec<N> {
    use pilune_core::desktop::{Backing, CORNERS, Do as D, Hover, Ink, Set, Size, ZOOM, faces};
    use super::desktop::preview;
    let app = cx.app;
    let accent = cx.theme().accent;
    let action = |d| act(Do::Desktop(d));
    let set = |s| act(Do::Desktop(D::Set(s)));
    let look = app.saved.desktop_look;
    let edited = app.desktop_edited();
    let style = edited.map_or(look.style, |id| app.desktop_style(id));
    // Everyday widgets first, the ones for developers last.
    let mut own: Vec<_> = pilune_core::widget::PILL_ONLY.iter().chain(pilune_core::widget::ALL.iter()).collect();
    own.sort_by_key(|i| i.group == pilune_core::widget::Group::Code);
    let ids = own.iter().map(|i| i.id).chain(app.widgets.plugins.iter().map(|p| p.id)).filter_map(|id| app.desktop_id(id));
    let (placed, rest): (Vec<_>, Vec<_>) = ids.partition(|id| app.saved.desktop.contains_key(*id));
    let wall = |id, size| preview(cx, "desktop-add", id, size, [40., 40.], [1280., 720.]);

    // The stage: a part of the wallpaper with the widgets being dressed.
    let stage_h = 228.;
    let shown: Vec<_> = match edited {
        Some(id) => vec![(id, app.saved.desktop[id].size)],
        None => placed.iter().copied().chain(["weather", "clock", "music"].into_iter().filter(|id| !placed.contains(id)))
            .take(2).zip([Size::Medium, Size::Small]).collect(),
    };
    let wide: f32 = shown.iter().map(|(_, s)| s.dimensions()[0] as f32 + 20.).sum::<f32>() - 20.;
    let screen = [full_w(), full_w() * cx.screen_h() / cx.screen_w().max(1.)];
    let mut x = (full_w() - wide) / 2.;
    let mut kids = vec![];
    if let Some(thumb) = &cx.theme().thumb {
        kids.push(space().size(full_w(), stage_h).radius(18.).fill(Fill::Mica(thumb.clone(), [0., (stage_h - screen[1]) / 2., screen[0], screen[1]])));
    } else {
        kids.push(space().size(full_w(), stage_h).radius(18.).fill(Fill::Fade(vec![(0., cx.theme().top), (1., cx.theme().deep)])));
    }
    for (id, size) in shown {
        let [w, h] = size.dimensions().map(|v| v as f32);
        let fit = ((stage_h - 36.) / h).min(1.);
        let y = (stage_h - h * fit) / 2.;
        let at = [x + w * (1. - fit) / 2., y + (screen[1] - stage_h).max(0.) / 2.];
        let node = preview(cx, "desktop-stage", id, size, at.map(|v| v / fit), screen.map(|v| v / fit)).shrink(fit);
        kids.push(row([node]).pad(at[0], y, 0., 0.));
        x += w + 20.;
    }
    let mut out = vec![stack(kids).size(full_w(), stage_h), space().h(Len::Px(14.))];

    let drag = t!("Kéo tiện ích đến mọi nơi", "Drag widgets anywhere");
    out.push(group("", vec![setting(drag, t!("Giữa thanh, pill và màn hình nền", "Between the bar, pill and desktop"),
        onoff(cx, drag, !app.saved.disable_widget_drag, action(D::ToggleDrag)))]));

    // Which widget the page is about.
    let tab = |name: &str, on: bool, a| {
        row([text(name, 13., 600)]).h(Len::Px(32.)).pad(14., 0., 14., 0.).center().radius(16.)
            .bg(if on { accent } else { CHIP }).color(if on { BLACK } else { WHITE }).hover(CHIP_HOVER).button(name, a)
    };
    if !placed.is_empty() {
        let mut tabs = vec![tab(t!("Mọi tiện ích", "All widgets"), edited.is_none(), action(D::Edit(None)))];
        tabs.extend(placed.iter().map(|&id| tab(app.cluster_name(id), edited == Some(id), action(D::Edit(Some(id))))));
        out.push(wrapped_row(cx, tabs, full_w()).pad(0., 0., 0., 16.));
    } else {
        let add = tab(t!("Thêm Đồng hồ, Thời tiết và Nhạc", "Add Clock, Weather and Music"), true, action(D::Starter));
        out.push(row([add]).w(Len::Px(full_w())).center().pad(0., 0., 0., 16.));
    }

    if edited == Some("photo") || (edited.is_none() && app.tile_page("photo").is_some()) {
        let mut picks=vec![
            button(t!("Chọn ảnh", "Choose picture"), action(D::PickPhoto(false))),
            button(t!("Chọn thư mục", "Choose folder"), action(D::PickPhoto(true))),
        ];
        if app.saved.photo.is_some() { picks.push(button(t!("Bỏ", "Remove"),action(D::ClearPhoto))); }
        let mut choices=vec![wrapped_row(cx,picks,full_w()-24.).pad(12.,10.,12.,10.)];
        if let Some(source)=app.saved.photo.as_ref().filter(|s|s.folder) {
            let min=t!("phút","min");
            let labels=[format!("5 {min}"),format!("30 {min}"),t!("1 giờ","1 hour").into(),t!("24 giờ","24 hr").into()];
            let options=pilune_core::photo::INTERVALS.into_iter().zip(&labels).map(|(m,label)|
                (label.as_str(),m==source.minutes,action(D::PhotoInterval(m)))).collect::<Vec<_>>();
            choices.push(setting(t!("Đổi ảnh sau", "Change picture every"), "", segments(cx, "photo-time", &options)));
        }
        out.push(group(t!("Ảnh","Photos"),choices));
    }
    use pilune_core::desktop::{Preset, Typeface};
    let width = ((full_w() - 40.) / 6.).floor();
    let presets = Preset::ALL.map(|p| {
        let sample = super::desktop::preset_picture(cx, p, width, 80., style == p.style());
        col([sample, ellipsis(p.name(), 13., 600)]).gap(5.).align(Align::Center).w(Len::Px(width))
            .button(p.name(), set(Set::Preset(p)))
    });
    out.push(row(presets).gap(8.).pad(0., 0., 0., 14.));
    if let Some(id) = edited {
        let size = app.saved.desktop[id].size;
        let sizes = [(t!("Nhỏ", "Small"), Size::Small), (t!("Vừa", "Medium"), Size::Medium), (t!("Lớn", "Large"), Size::Large)]
            .map(|(name, s)| (name, s == size, action(D::Resize(id, s))));
        let mut rows = vec![setting(t!("Cỡ", "Size"), "", segments(cx, "desktop-size", &sizes))];
        let all = faces(id);
        if !all.is_empty() && (id != "music" || size != Size::Small) && (id != "machine" || size != Size::Large) {
            let face = app.saved.desktop[id].face;
            let all: Vec<_> = all.into_iter().enumerate().map(|(i, name)| (name, i == usize::from(face), set(Set::Face(id, i as u8)))).collect();
            rows.push(setting(t!("Mặt", "Face"), "", segments(cx, "desktop-face", &all)));
        }
        rows.push(line(vec![row(super::desktop::actions(id).into_iter().skip(4).filter(|(_,d)| !matches!(d,D::Bar("photo"))).map(|(name, d)| button(name, action(d))).collect::<Vec<_>>()).gap(8.)]).h(Len::Px(50.)));
        out.push(group(app.cluster_name(id), rows));
    }

    // Backgrounds as pictures of the same clock.
    let card_w = ((full_w() - 24. - 5. * 8.) / 6.).floor();
    let cards = Backing::ALL.map(|b| {
        let mut one = pilune_core::desktop::Style { backing: b, ..style };
        one.corners = 14;
        let on = b == style.backing;
        let (plate_w, plate_h) = (card_w - 20., 46.);
        let (fill, dark, bare) = super::desktop::surface(cx, "clock", &one, [50. / 300., 42. / 170., plate_w / 300., plate_h / 170.], [plate_w, plate_h]);
        let mut kids = vec![];
        if let Some(thumb) = &cx.theme().thumb {
            kids.push(space().size(card_w, 70.).radius(12.).fill(Fill::Mica(thumb.clone(), [-40., -30., 300., 170.])));
        }
        let mut words = text("14:05", 19., 600).color(if dark { pilune_core::color::LIGHT_INK } else { WHITE });
        words.outline = bare && !dark;
        kids.push(row([row([words]).size(plate_w, plate_h).center().radius(14.).fill(fill)]).pad(10., 12., 0., 0.));
        let rim = shape(Shape::Edge { width: 2., value: 1., color: if on { accent } else { WHITE.alpha(0.) } }, Len::Px(card_w), Len::Px(70.)).radius(12.);
        kids.push(rim);
        col([stack(kids).size(card_w, 70.), row([ellipsis(b.name(), 12.5, 600).color(if on { WHITE } else { MUTED })]).w(Len::Px(card_w)).center()])
            .gap(6.).button(b.name(), set(Set::Backing(b)))
    });
    let mut rows = vec![row(cards).gap(8.).pad(12., 8., 12., 10.)];
    rows.push(setting(t!("Màu nhấn", "Accent"), "", super::desktop::accents(cx, style, |c| set(Set::Accent(c)))));
    let fonts = Typeface::ALL.map(|f| tab(f.name(), style.typeface == f, set(Set::Typeface(f))));
    rows.push(setting(t!("Phông chữ", "Font"), "", row(fonts).gap(4.)));
    let glass = style.backing.glass().is_some();
    let tinted = glass || style.backing == Backing::Solid;
    if tinted {
        let swatch = |c: Option<u32>| {
            let on = style.color == c;
            let fill = c.map_or(Fill::Fade(vec![(0., cx.theme().top), (1., cx.theme().deep)]), |c| Fill::Color(Color::rgb(c)));
            let rim = if on { accent } else { WHITE.alpha(0.22) };
            let name = c.map_or(t!("Tự động", "Automatic").into(), |c| format!("#{c:06x}"));
            stack([
                row([space().size(20., 20.).radius(10.).fill(fill)]).pad(4., 4., 0., 0.),
                shape(Shape::Edge { width: if on { 2. } else { 1. }, value: 1., color: rim }, Len::Px(28.), Len::Px(28.)).radius(14.),
            ]).size(28., 28.).button(name, set(Set::Color(c)))
        };
        let colors = [0xffffff, 0x101216, 0x2f6fde, 0x6a4be0, 0xc2458f, 0xd1483f, 0xd9822b, 0x2f9461];
        let all: Vec<_> = std::iter::once(swatch(None)).chain(colors.map(|c| swatch(Some(c)))).collect();
        rows.push(setting(t!("Màu", "Color"), "", row(all).gap(6.)));
    }
    if glass {
        rows.push(setting(t!("Độ mờ kính", "Glass blur"), "", desktop_slider(71, t!("Độ mờ kính", "Glass blur"), style.blur, (0, 100), "%", accent, |_, f| {
            act(Do::Desktop(D::Set(Set::Blur((f * 100.).round() as u8))))
        })));
        rows.push(setting(t!("Độ phủ màu", "Opacity"), t!("Tự tăng khi chữ khó đọc", "Rises by itself when text is hard to read"),
            desktop_slider(72, t!("Độ phủ màu", "Opacity"), style.tint, (0, 100), "%", accent, |_, f| act(Do::Desktop(D::Set(Set::Tint((f * 100.).round() as u8)))))));
    }
    let inks = [(t!("Tự động", "Automatic"), Ink::Auto), (t!("Sáng", "Light"), Ink::Light), (t!("Tối", "Dark"), Ink::Dark)]
        .map(|(name, i)| (name, i == style.ink, set(Set::Ink(i))));
    if style.backing != Backing::Theme {
        rows.push(setting(t!("Màu chữ", "Text color"), "", segments(cx, "desktop-ink", &inks)));
    }
    if style.backing != Backing::Clear {
        rows.push(setting(t!("Bo góc", "Corners"), "", desktop_slider(73, t!("Bo góc", "Corners"), style.corners, (0, CORNERS), " px", accent, |_, f| {
            act(Do::Desktop(D::Set(Set::Corners((f * f32::from(CORNERS)).round() as u8))))
        })));
        let flip = |name: &str, sub: &str, on, s| setting(name, sub, onoff(cx, name, on, set(s)));
        if style.backing != Backing::Liquid {
            rows.push(flip(t!("Viền mảnh", "Thin border"), "", style.border, Set::Border));
        }
        rows.push(flip(t!("Bóng đổ", "Shadow"), "", style.shadow, Set::Shadow));
        if edited.is_none_or(|id| matches!(id, "weather" | "music")) {
            rows.push(flip(t!("Màu theo nội dung", "Colors from the content"),
                t!("Bầu trời cho thời tiết, bìa nhạc cho bài đang phát", "The sky for weather, the cover for music"), style.scene, Set::Scene));
        }
    }
    let first_look = match edited {
        Some(id) => app.saved.desktop[id].style.is_some().then_some(t!("Dùng kiểu chung", "Use the shared look")),
        None => (look.style != Default::default()).then_some(t!("Về mặc định", "Reset")),
    };
    if let Some(name) = first_look {
        rows.push(line(vec![row([button(name, set(Set::Reset))])]).h(Len::Px(48.)));
    }
    out.push(group(t!("Nền", "Background"), rows));

    if edited.is_none() {
        let hovers = [(t!("Tắt", "Off"), Hover::Off), (t!("Nổi lên", "Lift"), Hover::Lift), (t!("Nghiêng theo chuột", "Tilt"), Hover::Tilt)]
            .map(|(name, h)| (name, h == look.hover, set(Set::Hover(h))));
        let titles = t!("Hiện tên tiện ích", "Show widget names");
        let lock = t!("Khoá vị trí", "Lock positions");
        out.push(group(t!("Mọi tiện ích", "All widgets"), vec![
            setting(t!("Khi rê chuột", "Under the pointer"), "", segments(cx, "desktop-hover", &hovers)),
            setting(t!("Cỡ", "Size"), "", desktop_slider(74, t!("Cỡ", "Size"), look.zoom, ZOOM, "%", accent, |_, f| {
                let (low, high) = (f32::from(ZOOM.0), f32::from(ZOOM.1));
                act(Do::Desktop(D::Set(Set::Zoom(((low + f * (high - low)) / 5.).round() as u8 * 5))))
            })),
            setting(titles, "", onoff(cx, titles, look.titles, set(Set::Titles))),
            setting(lock, "", onoff(cx, lock, look.locked, set(Set::Locked))),
        ]));
    }

    // A wall of previews: a click puts one on the desktop.
    let [w, _] = Size::Small.dimensions().map(|v| v as f32);
    let columns = ((full_w() + 16.) / (w + 16.)).floor().max(1.) as usize;
    let rows = rest.chunks(columns).map(|ids| row(ids.iter().map(|&id| {
        let name = app.cluster_name(id);
        let card = col([wall(id, Size::Small), row([ellipsis(name, 14., 500)]).w(Len::Px(w)).center()]).gap(8.)
            .button(name, action(D::Add(id))).tip(t!("Đặt trên màn hình nền", "Put on desktop"));
        if app.saved.disable_widget_drag || app.config.bar.locked { card } else {
            card.sort_in(3, settings::code(id), Some(|id, step| act(Do::Desktop(D::Gallery(id, step))))).sort_source()
        }
    }).collect::<Vec<_>>()).gap(16.).w(Len::Px(full_w())).center());
    out.push(col([title(t!("Thêm tiện ích", "Add widget")).pad(4., 0., 0., 10.), col(rows.collect::<Vec<_>>()).gap(18.)]));
    out
}

fn desktop_slider(slot: u64, name: &str, value: u8, (min, max): (u8, u8), unit: &str, accent: Color, moved: fn(u64, f32) -> Action) -> N {
    let value = value.clamp(min, max);
    let bar = track(name, value, min, max, accent).drag(slot, 10., moved);
    row([bar, row([text(format!("{value}{unit}"), 12.5, 600).color(MUTED)]).w(Len::Px(44.)).justify(Align::End)]).gap(6.).align(Align::Center)
}

/// Chips in a row, on the next line when the row is full.
fn wrapped_row(cx: &Cx, items: Vec<N>, width: f32) -> N {
    let mut rows: Vec<Vec<N>> = vec![vec![]];
    let mut used = 0.;
    for n in items {
        let w = pilune_ui::layout(cx.ink, &n, width, 100.).rect.w;
        if used > 0. && used + 8. + w > width { rows.push(vec![]); used = 0.; }
        used += w + 8.;
        rows.last_mut().unwrap().push(n);
    }
    col(rows.into_iter().map(|r| row(r).gap(8.)).collect::<Vec<_>>()).gap(8.)
}

pub(super) fn group(name: &str, rows: Vec<N>) -> N {
    let boxed = col(rows).pad(0.0, 5.0, 0.0, 5.0).bg(TILE).radius(15.0).w(Len::Px(full_w()));
    let mut kids = vec![];
    if !name.is_empty() {
        kids.push(title(name).pad(4.0, 0.0, 0.0, 8.0));
    }
    kids.push(boxed);
    col(kids).pad(0.0, 0.0, 0.0, 20.0)
}

pub(super) fn note(s: impl Into<String>) -> N {
    let style = TextStyle { lines: 6, line: 1.4, ..TextStyle::new(13.0, 500) };
    Node::new(Kind::Text(s.into(), style)).color(MUTED).w(Len::Px(full_w() - 8.0)).pad(4.0, 0.0, 4.0, 0.0)
}

/// Ghi chú nằm trong ô, thẳng hàng với tên cài đặt.
pub(super) fn card_note(s: impl Into<String>) -> N {
    note(s).w(Len::Px(full_w())).pad(15.0, 2.0, 15.0, 10.0)
}

fn words(name: &str, sub: &str) -> N {
    let mut kids = vec![ellipsis(name, 14.0, 600)];
    if !sub.is_empty() {
        kids.push(ellipsis(sub, 13.0, 500).color(MUTED));
    }
    col(kids).grow()
}

fn line(kids: Vec<N>) -> N {
    row(kids).gap(12.0).pad(15.0, 7.0, 13.0, 7.0).w(Len::Px(full_w()))
}

pub(super) fn setting(name: &str, sub: &str, right: N) -> N {
    let h = if sub.is_empty() { 44.0 } else { 54.0 };
    line(vec![words(name, sub), right]).h(Len::Px(h))
}

/// Một công tắc quyền quản trị, hiện ở những trang có việc cần nó.
fn admin_switch(cx: &Cx) -> N {
    let on = cx.app.config.permissions.admin;
    if on && cx.app.admin_keys_failed {
        // Bật lại khi đang bật là cài đè bản mới, Windows chỉ hỏi một lần.
        return setting(
            t!("Quyền quản trị", "Administrator rights"),
            t!("Trợ thủ chưa chạy được hoặc đã cũ", "The helper is outdated or did not start"),
            button(t!("Cập nhật", "Update"), put("permissions", "admin", Value::Bool(true))),
        );
    }
    toggle(
        cx,
        t!("Quyền quản trị", "Administrator rights"),
        t!(
            "Dùng phím tắt trong game, đóng app quản trị, dọn RAM sâu. Windows hỏi một lần",
            "Shortcuts in elevated games, closing elevated apps, deep RAM cleanup. Windows asks once",
        ),
        on,
        "permissions",
        "admin",
    )
}

pub(super) fn onoff(cx: &Cx, name: &str, on: bool, a: Action) -> N {
    row([switch(cx, &format!("settings/{name}"), on)]).center().size(46.0, 30.0).radius(15.0).button(name, a).control(pilune_ui::node::Control::Toggle(on))
}

fn corners(cx: &Cx, s: &Settings) -> N {
    use pilune_core::config::BlankAction;
    let mon = s.display.min(cx.app.monitors.len().saturating_sub(1));
    let selected = s.corner.min(3);
    let current = cx.app.corner_action(mon, selected);
    let accent = cx.theme().accent;
    let labels = [t!("Trên trái", "Top left"), t!("Trên phải", "Top right"),
        t!("Dưới trái", "Bottom left"), t!("Dưới phải", "Bottom right")];
    let point = |index: usize| {
        let a = cx.app.corner_action(mon, index);
        let active = selected == index;
        row([icon(blank_icon(a), 16.).color(if active { BLACK } else { WHITE })])
            .size(34., 34.).center().radius(9.).bg(if active { accent } else { CHIP }).hover(HOVER)
            .button(format!("{} · {}", labels[index], a.name()), act(Do::Corner(index)))
    };
    let screen = col([
        row([point(0), blank(Len::Fill(1.), 1.), point(1)]),
        row([text(tf!("Màn hình {}", "Display {}", mon + 1), 13., 600)]).h(Len::Px(26.)).center(),
        row([point(2), blank(Len::Fill(1.), 1.), point(3)]),
    ]).pad(6., 6., 6., 6.).w(Len::Px(186.)).bg(CHIP).radius(14.);
    let mut items = vec![text(labels[selected], 14., 600)];
    for a in BlankAction::ALL {
        let choice = put("bar", "screen_corners", Value::List(cx.app.with_corner(mon, selected, a)));
        let color = if a == current { accent } else { MUTED };
        items.push(row([icon(blank_icon(a), 15.).color(color), ellipsis(a.name(), 13., 500).grow()])
            .gap(10.).pad(10., 0., 10., 0.).h(Len::Px(32.)).radius(8.).hover(HOVER)
            .bg(if a == current { accent.alpha(0.16) } else { WHITE.alpha(0.) }).button(a.name(), choice));
    }
    let mut rows = vec![line(vec![screen, col(items).gap(2.).grow()]).gap(20.).h(Len::Px(280.))];
    if cx.app.corner_rect(mon, selected).is_none() {
        rows.push(line(vec![words(t!("Góc này không khả dụng", "This corner is unavailable"), "")]).h(Len::Px(44.)));
    }
    group(t!("Góc màn hình", "Screen corners"), rows)
}

fn monitor_options(cx: &Cx, s: &Settings) -> Option<N> {
    use pilune_core::config::NoticeScreen;
    let monitors = &cx.app.monitors;
    if monitors.len() < 2 {
        return None;
    }
    let b = &cx.app.config.bar;
    let i = s.display.min(monitors.len() - 1);
    let shown: Vec<usize> = (0..monitors.len()).filter(|&j| cx.app.has_bar(j)).collect();
    let label = (spec(181).title)();
    let only: Vec<String> = (1..=monitors.len()).map(|n| tf!("Chỉ {}", "Only {}", n)).collect();
    let mut choices = vec![(t!("Tất cả", "All"), !b.follow_display && shown.len() == monitors.len(), act(Do::BarScreens((0..monitors.len()).collect())))];
    choices.extend(only.iter().enumerate().map(|(j, name)| (name.as_str(), shown == [j], act(Do::BarScreens(vec![j])))));
    choices.push((t!("Đang dùng", "In use"), b.follow_display && shown.len() > 1, act(Do::BarFollow)));
    let mut rows = vec![setting(label, "", segments(cx, label, &choices))];
    let left = monitors.iter().map(|m| m.rect.x).min()?;
    let top = monitors.iter().map(|m| m.rect.y).min()?;
    let width = (monitors.iter().map(|m| m.rect.x + m.rect.w).max()? - left).max(1) as f32;
    let height = (monitors.iter().map(|m| m.rect.y + m.rect.h).max()? - top).max(1) as f32;
    let k = (100. / height).min((full_w() - 48.) / width).min(0.06);
    let mut screens = vec![];
    for (j, m) in monitors.iter().enumerate() {
        let r = m.rect;
        let (w, h) = ((r.w as f32 * k - 4.).max(1.), (r.h as f32 * k - 4.).max(1.));
        let mut layers = vec![row([text((j + 1).to_string(), 14., 600)]).center().size(w, h)];
        if cx.app.has_bar(j) {
            let edge = cx.app.bar_edge(j);
            let (bw, bh) = if edge.vertical() { (3., h * 0.6) } else { (w * 0.6, 3.) };
            let (x, y) = match edge {
                Edge::Top => ((w - bw) / 2., 4.),
                Edge::Bottom => ((w - bw) / 2., h - bh - 4.),
                Edge::Left => (4., (h - bh) / 2.),
                Edge::Right => (w - bw - 4., (h - bh) / 2.),
            };
            layers.push(row([blank(Len::Px(bw), bh).bg(WHITE.alpha(0.85)).radius(1.5)]).pad(x, y, 0., 0.));
        }
        let tile = stack(layers)
            .size(w, h)
            .radius(7.)
            .bg(if i == j { cx.theme().accent.alpha(0.6) } else { CHIP })
            .hover(HOVER)
            .button(tf!("Màn hình {}", "Display {}", j + 1), act(Do::Display(j)));
        screens.push(row([tile]).pad((r.x - left) as f32 * k, (r.y - top) as f32 * k, 0., 0.));
    }
    rows.push(row([stack(screens).size(width * k, height * k)]).center().size(full_w(), height * k + 16.));
    let toggle_item = |key: &str, items: &[String], suffix: &str| {
        let old = format!("{}{suffix}", i + 1);
        let stable = cx.app.monitor_key(i);
        let id = if stable.is_empty() { old.clone() } else { format!("{stable}{suffix}") };
        let mut next = items.to_vec();
        next.retain(|v| *v != id && *v != old);
        let on = next.len() == items.len();
        if on {
            next.push(id);
        }
        (on, put("bar", key, Value::List(next)))
    };
    // With two displays the choice above already covers every case.
    if monitors.len() > 2 {
        // Luôn còn ít nhất một thanh, nên màn hình cuối cùng có thanh thì hiện Bật và không tắt được.
        let last = shown == [i];
        let on = shown.contains(&i);
        let title = tf!("Màn hình {} có thanh", "Bar on display {}", i + 1);
        let note = if last { t!("Cần ít nhất một màn hình có thanh", "Keep the bar on at least one display") } else { "" };
        let next = (0..monitors.len()).filter(|j| shown.contains(j) != (*j == i)).collect::<Vec<_>>();
        let change = if last { act(Do::Display(i)) } else { act(Do::BarScreens(next)) };
        rows.push(setting(&title, note, onoff(cx, &title, on, change)));
    }
    if cx.app.has_bar(i) {
        let stable = cx.app.monitor_key(i);
        let selected = b.override_for(i, stable).unwrap_or("");
        let number = (i + 1).to_string();
        let id = if stable.is_empty() { number.as_str() } else { stable };
        let option = |label, key: &str| {
            let mut next = b.screen_edges.clone();
            next.retain(|s| !s.rsplit_once(':').is_some_and(|(k, _)| k == id || k == number));
            if !key.is_empty() { next.push(format!("{id}:{key}")); }
            (label, selected == key, put("bar", "screen_edges", Value::List(next)))
        };
        let mut choices = vec![option(t!("Mặc định", "Default"), "")];
        choices.extend(edges().map(|(label, _, key)| option(label, key)));
        let label = t!("Vị trí thanh", "Bar position");
        rows.push(setting(label, "", segments(cx, label, &choices)));
        let mut chips = vec![];
        for id in b.zones().into_iter().flatten() {
            if matches!(id.as_str(), "apps" | "workspaces" | "status") {
                continue;
            }
            let label = cx.app.cluster_name(id);
            let (on, action) = toggle_item("hidden_clusters", &b.hidden_clusters, &format!(":{id}"));
            chips.push(
                row([cluster_icon(cx, id, 16.), ellipsis(label, 13., 500).grow()])
                    .size((full_w() - 44.) / 3., 32.)
                    .gap(7.)
                    .pad(9., 0., 9., 0.)
                    .radius(9.)
                    .bg(if on { cx.theme().accent.alpha(0.28) } else { CHIP })
                    .hover(HOVER)
                    .button(label, action),
            );
        }
        for line in chips.chunks(3) {
            rows.push(row(line.to_vec()).gap(7.).pad(15., 3., 15., 3.));
        }
    }
    let mode = |name, value, key| (name, b.notices_on == value, choose("bar", "notices_on", key));
    rows.push(toggle(cx, (spec(184).title)(), "", b.apps_per_screen, "bar", "apps_per_screen"));
    rows.push(setting(
        (spec(185).title)(),
        "",
        segments(
            cx,
            (spec(185).title)(),
            &[
                mode(t!("Tất cả", "All"), NoticeScreen::All, "all"),
                mode(t!("Chính", "Main"), NoticeScreen::Main, "main"),
                mode(t!("Đang dùng", "In use"), NoticeScreen::Active, "active"),
            ],
        ),
    ));
    Some(group(t!("Nhiều màn hình", "Multiple displays"), rows))
}
fn toggle(cx: &Cx, name: &str, sub: &str, on: bool, section: &str, key: &str) -> N {
    setting(name, sub, onoff(cx, name, on, put(section, key, Value::Bool(!on))))
}

/// Tổ hợp phím vẽ như phím thật. Nhãn để ô tìm cài đặt tìm được theo tên phím.
fn caps(keys: &[&str]) -> N {
    let cap = |k: &&str| {
        // Phím một chữ thì vuông như phím thật.
        let cap = row([text(*k, 12.0, 600)]).h(Len::Px(24.0));
        let cap = if k.chars().count() == 1 { cap.w(Len::Px(24.0)) } else { cap.pad(8.0, 0.0, 8.0, 0.0) };
        cap.center()
            .radius(7.0)
            .fill(Fill::Fade(vec![(0.0, WHITE.alpha(0.18)), (1.0, WHITE.alpha(0.10))]))
    };
    let mut n = row(keys.iter().map(cap).collect::<Vec<_>>()).gap(4.0);
    n.label = Some(keys.join("+"));
    n
}

fn key_row(cx: &Cx, keys: &[&str], name: &str, sub: &str, on: bool, section: &str, key: &str) -> N {
    let flip = onoff(cx, name, on, put(section, key, Value::Bool(!on)));
    line(vec![words(name, sub), caps(keys).opacity(if on { 1.0 } else { 0.65 }), flip]).h(Len::Px(54.0))
}

/// Chọn một trong vài lựa chọn. Nền của mục đang chọn trượt tới mục mới.
fn segments(cx: &Cx, name: &str, options: &[(&str, bool, Action)]) -> N {
    const H: f32 = 30.0;
    let wide = options
        .iter()
        .map(|o| pilune_ui::layout(cx.ink, &text::<Action>(o.0, 13.0, 600), 400.0, 40.0).rect.w)
        .fold(0.0, f32::max)
        .ceil()
        + 24.0;
    let at = options.iter().position(|o| o.1);
    let mark = at.map(|i| {
        let mark = blank(Len::Px(wide), H - 4.0).bg(WHITE.alpha(0.22)).radius(8.0).key(Key::at("segment", name), Motion::Stretch);
        row([mark]).pad(2.0 + i as f32 * wide, 2.0, 0.0, 0.0)
    });
    let cells = options.iter().map(|(label, on, a)| {
        row([text(*label, 13.0, 600).color(if *on { WHITE } else { MUTED })])
            .size(wide, H)
            .center()
            .radius(8.0)
            .button(format!("{name}: {label}"), a.clone())
    });
    let cells = row(cells.collect::<Vec<_>>()).pad(2.0, 0.0, 2.0, 0.0);
    stack(mark.into_iter().chain([cells]).collect::<Vec<_>>())
        .bg(WHITE.alpha(0.08))
        .radius(10.0)
        .size(wide * options.len() as f32 + 4.0, H)
}

fn button(label: &str, a: Action) -> N {
    small_button(label, a)
}

/// Ô gõ đang mở, kèm nút Lưu (hoặc nhãn tuỳ chọn như "Tiếp").
fn typing(cx: &Cx, s: &Settings, hint: &str, secret: bool) -> N {
    typing_with(cx, s, hint, secret, t!("Lưu", "Save"))
}

fn typing_with(cx: &Cx, s: &Settings, hint: &str, secret: bool, save_label: &str) -> N {
    let field = Node::new(Kind::Input {
        hint: hint.into(),
        style: TextStyle::new(14.0, 500),
        make: |t| act(Do::Typed(t)),
        live: Some(Live { value: s.text.clone(), turn: s.turn, typed: |t| act(Do::Typing(t)), nav: |_| None }),
        secret,
    })
    .grow()
    .key(Key::of("settings-field"), Motion::Slide);
    let field = row([field]).h(Len::Px(34.0)).pad(11.0, 0.0, 11.0, 0.0).bg(BLACK.alpha(0.35)).radius(10.0).grow();
    let save = row([text(save_label, 13.0, 600).color(BLACK)])
        .h(Len::Px(30.0))
        .pad(13.0, 0.0, 13.0, 0.0)
        .center()
        .bg(cx.theme().accent)
        .hover(WHITE.alpha(0.15))
        .radius(9.0)
        .button(save_label, act(Do::Save));
    line(vec![field, save, button(t!("Thôi", "Cancel"), act(Do::Edit(None)))]).gap(8.0).h(Len::Px(50.0))
}

/// Dòng có chữ sửa được: bấm Sửa thì chính dòng đó thành ô gõ.
fn editable(cx: &Cx, s: &Settings, name: &str, value: &str, hint: &str, slot: Slot) -> N {
    if s.editing.as_ref() == Some(&slot) {
        return typing(cx, s, hint, false);
    }
    let shown = if value.is_empty() { hint } else { value };
    setting(name, shown, button(t!("Sửa", "Edit"), act(Do::Edit(Some(slot)))))
}

/// A folder, chosen in the dialog of Windows. `usual` says where files go until one is chosen.
fn folder_row(name: &str, value: &str, usual: &str, section: &'static str) -> N {
    let mut buttons = vec![];
    // A chat without a folder uses a new temporary one each time.
    if section != "chat" || !value.is_empty() {
        buttons.push(button(t!("Mở", "Open"), act(Do::OpenFolder(section))));
    }
    if !value.is_empty() {
        buttons.push(button(t!("Mặc định", "Default"), choose(section, "folder", "")));
    }
    buttons.push(button(t!("Chọn…", "Choose…"), act(Do::PickFolder(section, "folder"))));
    let shown = if value.is_empty() { usual } else { value };
    setting(name, shown, row(buttons).gap(6.0)).tip(shown)
}

/// Danh sách có nút bỏ từng dòng và một dòng để thêm.
fn list(cx: &Cx, s: &Settings, items: &[(String, String, Action)], add: &str, hint: &str, slot: Slot) -> Vec<N> {
    let mut rows = list_rows(items);
    rows.push(if s.editing.as_ref() == Some(&slot) { typing(cx, s, hint, false) } else { add_row(add, act(Do::Edit(Some(slot)))) });
    rows
}

fn list_rows(items: &[(String, String, Action)]) -> Vec<N> {
    items
        .iter()
        .map(|(name, sub, remove)| {
            let drop = row([icon("f-dismiss", 12.0).color(MUTED)])
                .size(30.0, 30.0)
                .center()
                .radius(9.0)
                .hover(CHIP)
                .button(tf!("Bỏ {name}", "Remove {name}"), remove.clone());
            setting(name, sub, drop)
        })
        .collect()
}

pub(super) fn add_row(add: &str, action: Action) -> N {
    row([row([icon("f-add", 14.0), text(add, 13.0, 600)]).gap(8.0)])
        .h(Len::Px(40.0))
        .pad(15.0, 0.0, 15.0, 0.0)
        .w(Len::Px(full_w()))
        .radius(10.0)
        .hover(HOVER)
        .button(add, action)
}

fn plain_items(items: &[String], section: &str, key: &str) -> Vec<(String, String, Action)> {
    items.iter().map(|x| (x.clone(), String::new(), act(Do::Remove(section.into(), key.into(), x.clone())))).collect()
}

/// Danh sách chữ nằm thẳng trong file cấu hình.
fn plain_list(cx: &Cx, s: &Settings, items: &[String], section: &str, key: &str, add: &str, hint: &str) -> Vec<N> {
    list(cx, s, &plain_items(items, section, key), add, hint, Slot::Append(section.into(), key.into()))
}

/// The same for folders, which the dialog of Windows adds.
fn folder_list(items: &[String], section: &'static str, key: &'static str) -> Vec<N> {
    let mut rows = list_rows(&plain_items(items, section, key));
    rows.push(add_row(t!("Thêm thư mục", "Add folder"), act(Do::PickFolder(section, key))));
    rows
}

fn cluster_icon(cx: &Cx, id: &str, size: f32) -> N {
    if id == settings::STATUS_ID {
        return icon("f-wifi-1", size);
    }
    super::widget::badge(cx, id, size)
}

/// Ô nơi xem thời tiết, dùng chung cho trang Tổng quan và trang Lịch và thời tiết.
fn weather_rows(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let st = &cx.app.widgets.online;
    let mut rows = vec![toggle(cx, t!("Vị trí tự động", "Automatic location"),
        t!("Gửi vị trí gần đúng tới Open-Meteo. Không lấy được thì dùng thành phố đã lưu.", "Send approximate Windows location to Open-Meteo. Fall back to your saved city."),
        c.weather.auto_location, "weather", "auto_location")];
    if s.editing == Some(Slot::City) {
        rows.push(typing(cx, s, t!("Gõ tên thành phố, ví dụ Hà Nội", "Enter a city, e.g. Hanoi"), false));
    } else if c.weather.place.is_empty() {
        rows.push(setting(
            (spec(135).title)(),
            t!("Nhập thành phố một lần cho thời tiết, không khí và giờ mặt trời", "Choose a city once for weather, air quality and sunrise"),
            button(t!("Chọn", "Choose"), act(Do::Edit(Some(Slot::City)))),
        ));
    } else {
        rows.push(setting(
            (spec(135).title)(),
            &c.weather.place,
            row([button(t!("Chọn lại", "Change"), act(Do::Edit(Some(Slot::City)))), button(t!("Xoá", "Delete"), choose("weather", "place", ""))])
                .gap(8.0),
        ));
    }
    if st.city_searching {
        rows.push(line(vec![text(t!("Đang tìm thành phố…", "Finding cities…"), 13.0, 500).color(MUTED)]).h(Len::Px(36.0)));
    } else if let Some(err) = &st.city_err {
        rows.push(line(vec![ellipsis(tf!("Không tìm được: {err}", "Search failed: {err}"), 13.0, 500).color(WARN)]).h(Len::Px(36.0)));
    } else if !st.city_hits.is_empty() {
        for (i, h) in st.city_hits.iter().enumerate() {
            let sub = match (h.region.is_empty() || h.region == h.name, h.country.is_empty()) {
                (false, false) => format!("{}, {}", h.region, h.country),
                (false, true) => h.region.clone(),
                (true, false) => h.country.clone(),
                (true, true) => format!("{:.2}, {:.2}", h.lat, h.lon),
            };
            rows.push(setting(
                &h.name,
                &sub,
                button(t!("Chọn", "Choose"), Action::Widget(pilune_core::widget::Do::Online(pilune_core::widget::online::Do::CityPick(i)))),
            ));
        }
    } else if st.city_searched {
        rows.push(line(vec![text(t!("Không tìm thấy nơi nào khớp.", "No places found."), 13.0, 500).color(MUTED)]).h(Len::Px(36.0)));
    }
    rows
}

// ---- Thanh ----

const MODEL_H: f32 = 148.0;
const GAP: f32 = 10.0;

/// Mô hình thu nhỏ của thanh thật: kéo để đổi chỗ, kéo ra ngoài để bỏ, bấm để chọn.
fn model(cx: &Cx, s: &Settings) -> N {
    const PILL: f32 = 58.0;
    const STATUS: f32 = 74.0;
    use pilune_core::config::PillAlignment;
    let mut zones = cx.app.bar_order();
    let shared = !cx.apart() && !cx.edge.vertical();
    let ordered = shared && cx.app.config.bar.has(settings::PILL_ID);
    if !shared { zones.iter_mut().for_each(|z| z.retain(|id| *id != settings::PILL_ID)); }
    let fixed = !ordered;
    let align = cx.app.config.pill.alignment;
    let walls = zones.iter().flatten().any(|id| *id == "wallpaper");
    zones.iter_mut().for_each(|z| z.retain(|id| *id != "wallpaper"));
    // While something is dragged, every empty place shows where it can go.
    const SLOT: f32 = 34.0;
    let status_in_corner = cx.app.side_of(settings::STATUS_ID).is_none();
    let slot = |zone: Zone| cx.app.sorting.is_some() && zones[zone as usize].is_empty() && (zone != Zone::RightEdge || status_in_corner);
    // Đang kéo ra ngoài thì vẫn tính chỗ của nó, để các ô khác không phình ra.
    let out = usize::from(cx.app.sorting.as_ref().is_some_and(|x| x.away));
    // The pill stands in the middle as on the bar, so each half has its own room.
    let inner = full_w() - 16.0;
    let half = (inner - PILL) * 0.5;
    let load = |a: Zone, b: Zone| {
        let slots = [a, b].into_iter().filter(|z| slot(*z)).count() as f32 * SLOT;
        ((zones[a as usize].len() + zones[b as usize].len() + out) as f32, slots)
    };
    let ((n_left, slots_left), (n_right, slots_right)) = (load(Zone::LeftEdge, Zone::Left), load(Zone::Right, Zone::RightEdge));
    let n_left = n_left + f32::from(u8::from(walls));
    let fit = ((half - slots_left) / n_left.max(1.0)).min((half - STATUS - slots_right) / n_right.max(1.0));
    let centered = fixed && align == PillAlignment::Center && fit >= 32.0;
    let cell = if centered { fit } else { (inner - PILL - STATUS - slots_left - slots_right) / (n_left + n_right).max(1.0) }.clamp(32.0, 84.0);
    let missing = missing(cx, &zones);

    let chip = |id: WidgetId| {
        let name = cx.app.cluster_name(id).to_string();
        let on = s.picked == Some(id);
        let carried = cx.app.sorting.as_ref().is_some_and(|x| x.id == id);
        let hidden = missing.iter().any(|m| m.0 == id);
        let icon_size = if id == "apps" { cx.app.bar_icon().min(28.) } else { 20. };
        let mut kids = vec![cluster_icon(cx, id, icon_size)];
        if cell >= 52.0 {
            kids.push(ellipsis(&name, 11.0, 500).color(if on { WHITE } else { MUTED }).max_w(cell - 6.0));
        }
        let n = col(kids)
            .gap(5.0)
            .center()
            .size(cell - 4.0, if cell >= 52.0 { 54.0 + (cx.app.bar_height() - 34.) * 0.5 } else { 36.0 })
            .radius(12.0)
            .hover(HOVER)
            .opacity(if carried { 0.3 } else if hidden { 0.45 } else { 1.0 })
            .button(&name, act(Do::Pick(if on { None } else { Some(id) })))
            .key(Key::at("order", id), Motion::Slide);
        let n = if on { n.bg(cx.theme().accent.alpha(0.24)) } else { n.bg(WHITE.alpha(0.07)) };
        if cell >= 52.0 { n } else { n.tip(name) }
    };
    let drag = |id: WidgetId| {
        chip(id).sort(settings::code(id), Some(|id, step| act(Do::Sort { id, step, bar: false })))
    };

    let label = s.wheel_preview.filter(|_| cx.app.config.bar.wheel)
        .map_or_else(|| "Pill".to_string(), |v| format!("{v}%"));
    let pill = || {
        let w = if ordered { cell } else { PILL };
        let n = row([text(label.clone(), 12.0, 600).color(MUTED)]).size(w - 8.0, 30.0).center().radius(15.0).bg(BLACK.alpha(0.55)).hover(CHIP_HOVER)
            .button(Tab::Pill.name(), act(Do::Open(Tab::Pill))).tip(Tab::Pill.name()).key(Key::of("order-pill"), Motion::Slide);
        let n = if shared { n.sort(settings::code(settings::PILL_ID), Some(|id, step| act(Do::Sort { id, step, bar: false }))) } else { n };
        row([n]).size(w, 54.0).center()
    };
    let time = cx.app.config.clock.hm(cx.app.clock.hour, cx.app.clock.minute);
    let corner_slot = if status_in_corner {
        let on = s.picked == Some(settings::STATUS_ID);
        let carried = cx.app.sorting.as_ref().is_some_and(|x| x.id == settings::STATUS_ID);
        let n = row([icon("f-wifi-1", 14.0).color(if on { WHITE } else { MUTED }), text(time, 12.0, 600).color(if on { WHITE } else { MUTED })])
            .gap(6.0)
            .size(STATUS - 4.0, 54.0)
            .center()
            .radius(12.0)
            .hover(HOVER)
            .opacity(if carried { 0.3 } else { 1.0 })
            .button(t!("Trạng thái", "Status"), act(Do::Pick(if on { None } else { Some(settings::STATUS_ID) })))
            .key(Key::at("order", settings::STATUS_ID), Motion::Slide)
            .sort(settings::code(settings::STATUS_ID), Some(|id, step| act(Do::Sort { id, step, bar: false })));
        if on { n.bg(cx.theme().accent.alpha(0.24)) } else { n.bg(WHITE.alpha(0.07)) }
    } else {
        row([text(if cx.edge.vertical() { t!("Góc dưới", "Bottom corner") } else { t!("Góc phải", "Right corner") }, 11.0, 500).color(MUTED)])
            .size(STATUS - 4.0, 54.0)
            .center()
            .radius(12.0)
            .bg(WHITE.alpha(0.04))
            .sort(zone_mark(Zone::RightEdge), None)
    };
    // The same four places as on the bar itself.
    let place = |zone: Zone| {
        let mut n: Vec<N> = zones[zone as usize].iter().map(|&id| if id == settings::PILL_ID { pill() } else { drag(id) }).collect();
        if slot(zone) {
            let ring = shape(Shape::Edge { width: 1.5, value: 1.0, color: cx.theme().accent.alpha(0.8) }, Len::Fill(1.0), Len::Fill(1.0)).radius(12.0);
            let box_ = stack([ring]).size(SLOT - 6.0, 54.0).radius(12.0).bg(BLACK.alpha(0.25)).sort(zone_mark(zone), None).tip(place_name(cx, zone));
            n.push(row([box_]).size(SLOT, 54.0).center());
        }
        n
    };
    let mut kids: Vec<N> = vec![];
    if fixed && align == PillAlignment::Left { kids.push(pill()); }
    kids.extend(walls.then(|| chip("wallpaper")));
    kids.extend(place(Zone::LeftEdge));
    kids.push(blank(Len::Fill(1.0), 1.0));
    kids.extend(place(Zone::Left));
    if centered {
        kids = vec![row(kids).w(Len::Px(half)).align(Align::Center)];
    }
    if fixed && align == PillAlignment::Center { kids.push(pill()); }
    let left_half = kids.len();
    kids.extend(place(Zone::Right));
    kids.push(blank(Len::Fill(1.0), 1.0));
    kids.extend(place(Zone::RightEdge));
    kids.push(corner_slot);
    if fixed && align == PillAlignment::Right { kids.push(pill()); }
    if centered {
        let right = kids.split_off(left_half);
        kids.push(row(right).w(Len::Px(half)).align(Align::Center));
    }
    let strip = row(kids).gap(0.0).align(Align::Center).size(full_w(), 74.0).pad(8.0, 0.0, 8.0, 0.0).radius(18.0).bg(TILE);
    let strip = if cx.app.config.bar.wheel {
        strip.wheel(|n| act(Do::PreviewWheel(n)))
    } else { strip };
    col([strip, about_picked(cx, s, &missing)]).pad(side_pad(), 2.0, side_pad(), 0.0).w(Len::Px(page_w())).h(Len::Px(MODEL_H))
}

/// Các cụm có trong hàng mà thanh không hiện, kèm lý do.
fn missing(cx: &Cx, zones: &[Vec<WidgetId>; 4]) -> Vec<(WidgetId, &'static str)> {
    let shown = super::bar(cx, cx.screen_w(), pilune_ui::layout(cx.ink, &super::pill(cx), cx.screen_w(), 100.0).rect.w);
    zones.iter()
        .flatten()
        .filter(|&&id| id != settings::PILL_ID)
        .map(|&id| (id, Cluster::of(id)))
        .filter(|(_, c)| !shown.iter().any(|x| x.0 == *c))
        .map(|(id, c)| (id, if c.shows(cx) { t!("đang ẩn vì thanh hết chỗ", "hidden because the bar is full") } else { t!("chưa có gì để hiện", "nothing to show yet") }))
        .collect()
}

/// Dòng dưới mô hình: việc làm được với cụm đang chọn, cụm nào đang ẩn, hoặc cách dùng.
fn about_picked(cx: &Cx, s: &Settings, missing: &[(WidgetId, &'static str)]) -> N {
    let base = |kids: Vec<N>| row(kids).gap(8.0).align(Align::Center).h(Len::Px(52.0)).pad(4.0, 0.0, 0.0, 0.0).w(Len::Px(full_w()));
    let picked_side = s.picked.and_then(|id| cx.app.zone_of(id).map(|zone| (id, zone)));
    let Some((id, zone)) = picked_side else {
        let full: Vec<&str> =
            missing.iter().filter(|m| Cluster::of(m.0).shows(cx)).map(|m| cx.app.cluster_name(m.0)).collect();
        let who = if full.len() > 2 { tf!("{} cụm mờ ở trên", "{} dimmed clusters above", full.len()) } else { full.join(t!(" và ", " and ")) };
        return base(vec![if full.is_empty() {
            ellipsis(t!("Kéo tới mép, cạnh pill hoặc cạnh cụm trạng thái. Kéo ra ngoài để bỏ. Kéo trên thanh thật cũng được.", "Drag to an edge, the pill or the status icons. Drag out to remove. Works on the bar too."), 13.0, 500).color(MUTED)
        } else {
            ellipsis(tf!("Thanh hết chỗ nên đang ẩn {who}. Bỏ bớt, hoặc kéo lại gần pill.", "Bar full. Remove some items or move {who} closer to the pill."), 13.0, 500).color(WARN)
        }]);
    };
    let why = missing.iter().find(|m| m.0 == id).map(|m| m.1);
    let mut kids = vec![col([
        ellipsis(cx.app.cluster_name(id), 14.0, 600),
        ellipsis(why.unwrap_or(place_name(cx, zone)), 13.0, 500).color(if why.is_some() { WARN } else { MUTED }),
    ])
    .grow()];
    if id != settings::STATUS_ID {
        kids.push(button(t!("Bỏ khỏi thanh", "Remove from bar"), act(Do::Place(id, None))));
    }
    base(kids)
}

// ---- Each widget's own settings ----

/// The four places, as they lie on this bar.
fn place_name(cx: &Cx, zone: Zone) -> &'static str {
    if !cx.edge.vertical() {
        return settings::zone_name(zone);
    }
    match zone {
        Zone::LeftEdge => t!("Trên cùng", "Top"),
        Zone::Left => t!("Phần trên", "Upper part"),
        Zone::Right => t!("Phần dưới", "Lower part"),
        Zone::RightEdge => t!("Dưới cùng", "Bottom"),
    }
}

/// Opens another page.
fn link(tab: Tab) -> N {
    let row = line(vec![icon(tab.page().icon, 17.), words(tab.name(), tab.about()), icon("f-chevron-right", 14.)]);
    group("", vec![row.h(Len::Px(54.)).radius(10.).hover(HOVER).button(tab.name(), act(Do::Open(tab)))])
}

/// Where a widget is and which of its parts show.
fn on_the_bar(cx: &Cx, id: WidgetId) -> N {
    let mut rows = vec![];
    if let Some(zone) = cx.app.zone_of(id).filter(|_| id != "wallpaper") {
        let to = Zone::ALL.map(|z| (place_name(cx, z), z == zone, act(Do::Zone(id, z))));
        rows.push(setting(t!("Chỗ trên thanh", "Place on the bar"), "", segments(cx, t!("Chỗ trên thanh", "Place on the bar"), &to)));
    }
    let parts = cx.app.bar_parts(id);
    if parts.len() > 1 {
        rows.extend(parts.into_iter().map(|(part, on)| {
            let name = super::cards::part_name(part);
            setting(name, "", onoff(cx, name, on, act(Do::Part(id, part))))
        }));
    }
    if rows.is_empty() { row([]) } else { group(t!("Trên thanh", "On the bar"), rows) }
}

/// The settings of one widget on the bar. The page of their subject shows the same groups.
fn widget_options(cx: &Cx, s: &Settings, id: WidgetId) -> Vec<N> {
    let c = &cx.app.config;
    match id {
        "clock" => vec![clock_options(cx)],
        settings::STATUS_ID => std::iter::once(clock_options(cx)).chain(status(cx, s)).collect(),
        "apps" => apps(cx, s),
        "workspaces" => vec![note(t!("Chỉ đọc từ GlazeWM trên máy này. Khi mất kết nối, danh sách tạm ẩn.", "Reads from GlazeWM on this PC. The list is hidden while disconnected."))],
        "machine" => vec![meters_group(cx, s), ram_group(cx), link(Tab::Memory)],
        "quota" => ai(cx, s),
        "github" => vec![github_group(cx)],
        "server" => vec![sites_group(cx, s)],
        "quick_commands" => vec![commands_group(cx, s)],
        "dev_ports" => vec![ports_group(cx, s)],
        "coding_time" => vec![group(t!("Thời gian", "Time"), coding_rows(cx, s))],
        "screen_time" => vec![screen_time_group(cx)],
        "battery" => {
            use pilune_core::widget::machine::charge;
            let kept = cx.app.saved.widgets.machine.charge_at;
            let levels = charge::LEVELS.map(|level| (charge::name(level), level == kept, charge::action(level)));
            let levels = levels.each_ref().map(|(name, on, action)| (name.as_str(), *on, action.clone()));
            vec![group("", vec![setting(charge::label(), "", segments(cx, charge::label(), &levels))])]
        }
        "cleanup" => vec![sweep_group(cx), kept_folders(cx)],
        "calendar" => calendar(cx, s),
        "world_clock" => vec![group(t!("Giờ thế giới", "World clock"), world_rows(cx, s))],
        "weather" | "air_quality" | "sun" => vec![group(t!("Thời tiết", "Weather"), weather_rows(cx, s))],
        "news" => vec![news_group(cx, s)],
        "mail" => vec![link(Tab::Mail)],
        "focus" => vec![focus_rules(cx, s)],
        "downloads" => downloads(cx, s),
        "screenshot" => capture(cx, s),
        "file_sort" => vec![link(Tab::Sort)],
        "wallpaper" => vec![link(Tab::Walls)],
        "clipboard" => vec![group("", vec![toggle(cx, (spec(42).title)(), "", c.clipboard.enabled, "clipboard", "enabled")])],
        _ if cx.app.widgets.plugins.iter().any(|p| p.id == id) => {
            vec![group("", vec![setting("Plugin", "", button(t!("Mở cài đặt plugin", "Open plugin settings"), act(Do::Plugin(Some(id)))))])]
        }
        _ => vec![note(t!("Tiện ích này chưa có tuỳ chọn riêng.", "This widget has no options of its own."))],
    }
}

/// The name of the widget being set up, in place of the gallery's head. Also gives its height.
fn widget_head(cx: &Cx, id: WidgetId) -> (N, f32) {
    const H: f32 = 50.0;
    let name = tf!("Cài đặt {}", "{} settings", cx.app.cluster_name(id));
    let head = row([cluster_icon(cx, id, 20.0), ellipsis(name, 16.0, 600).grow(), button(t!("Kho tiện ích", "Widget gallery"), act(Do::Pick(None)))]);
    let head = head.gap(10.0).align(Align::Center).size(full_w(), 40.0).pad(4.0, 0.0, 0.0, 0.0);
    (col([head]).pad(side_pad(), 0.0, side_pad(), 0.0).w(Len::Px(page_w())).h(Len::Px(H)), H)
}

/// Tên kho, ô tìm và các nhóm. Đứng yên dưới mô hình của thanh, chỉ danh sách bên dưới cuộn. Trả về cả chiều cao.
fn store_head(s: &Settings) -> (N, f32) {
    let field = Node::new(Kind::Input {
        hint: t!("Tìm tiện ích", "Find widgets").into(),
        style: TextStyle::new(14.0, 500),
        make: |t| act(Do::Query(t)),
        live: Some(Live { value: s.query.clone(), turn: s.turn, typed: |t| act(Do::Query(t)), nav: |_| None }),
        secret: false,
    })
    .grow()
    .key(Key::of("settings-search"), Motion::Slide);
    let field = row([icon("f-search", 15.0).color(MUTED), field])
        .gap(8.0)
        .align(Align::Center)
        .size(236.0, 34.0)
        .pad(11.0, 0.0, 11.0, 0.0)
        .bg(BLACK.alpha(0.35))
        .radius(10.0);
    let mut kids = vec![row([text(t!("Kho tiện ích", "Widget gallery"), 16.0, 600).grow(), field]).align(Align::Center).size(full_w(), 40.0).pad(4.0, 0.0, 0.0, 0.0)];
    let mut h = 40.0 + 10.0;
    if s.query.trim().is_empty() {
        let chip = |label: &str, g: Option<Group>| {
            let on = s.group == g;
            let n = row([text(label, 13.0, 600).color(if on { WHITE } else { MUTED })])
                .h(Len::Px(30.0))
                .pad(12.0, 0.0, 12.0, 0.0)
                .center()
                .radius(15.0)
                .hover(HOVER)
                .key(Key::at("group", label), Motion::Stretch);
            (if on { n.bg(WHITE.alpha(0.16)) } else { n }).button(label, act(Do::Group(g)))
        };
        let mut chips = vec![chip(t!("Tất cả", "All"), None)];
        chips.extend(Group::ALL.map(|g| chip(g.name(), Some(g))));
        kids.push(row(chips).gap(4.0).pad(0.0, 6.0, 0.0, 0.0).h(Len::Px(36.0)));
        h += 36.0;
    }
    (col(kids).pad(side_pad(), 0.0, side_pad(), 0.0).w(Len::Px(page_w())).h(Len::Px(h)), h)
}

fn bar(cx: &Cx, s: &Settings) -> Vec<N> {
    let side = roomier(cx);
    let in_pill = |id| cx.app.tile_page(id).is_some();
    let mut out = vec![];
    if s.query.trim().is_empty() {
        let held = ALL.iter().filter(|i| in_pill(i.id) && s.group.is_none_or(|g| g == i.group)).count();
        if held > 0 {
            let words = text(tf!("{held} tiện ích đã nằm sẵn trong pill nên không lặp lại ở đây.", "{held} widgets already in the pill are hidden here." | "{held} widget already in the pill is hidden here." if held == 1), 13.0, 500).color(MUTED).grow();
            out.push(
                row([words, button(t!("Tuỳ chỉnh pill", "Customize pill"), act(Do::Tiles(None)))])
                    .gap(12.0)
                    .align(Align::Center)
                    .size(full_w(), 46.0)
                    .pad(14.0, 0.0, 8.0, 0.0)
                    .radius(13.0)
                    .bg(WHITE.alpha(0.04)),
            );
            out.push(blank(Len::Px(1.0), 14.0));
        }
        // Plugins the user installed belong here too. The bundled ones that need a key stay behind "More plugins".
        let mine: Vec<N> = cx.app.widgets.plugins.iter()
            .filter(|p| !p.bundled && s.group.is_none_or(|g| p.group == g.localized(false) || p.group == g.localized(true)))
            .map(|p| tile(cx, side, p.id, &p.name, &p.about)).collect();
        if !mine.is_empty() {
            out.push(title(t!("Plugin đã cài", "Installed plugins")).pad(4.0, 0.0, 0.0, 8.0));
            out.push(tiles(mine));
        }
        let mut remaining = if s.group.is_none() && !s.advanced { 4 } else { usize::MAX };
        for g in Group::ALL.into_iter().filter(|g| s.group.is_none_or(|x| x == *g)) {
            let list: Vec<N> = ALL
                .iter()
                .filter(|i| i.group == g && !in_pill(i.id))
                .take(remaining)
                .map(|i| tile(cx, side, i.id, i.name, i.about))
                .collect();
            if !list.is_empty() {
                remaining -= list.len();
                out.push(title(g.name()).pad(4.0, 0.0, 0.0, 8.0));
                out.push(tiles(list));
            }
        }
        if s.group.is_none() {
            let name = if s.advanced { t!("Thu gọn", "Show fewer") } else { t!("Xem tất cả tiện ích", "Show all widgets") };
            out.push(button(name, act(Do::Advanced)));
            out.push(blank(Len::Px(1.), 12.));
        }
        let plus = row([icon("f-plug-connected", 15.0), text(t!("Xem thêm plugin", "More plugins"), 13.0, 600)]).gap(8.0);
        out.push(
            col([plus
                .h(Len::Px(34.0))
                .pad(13.0, 0.0, 13.0, 0.0)
                .align(Align::Center)
                .radius(10.0)
                .bg(CHIP)
                .hover(HOVER)
                .button(t!("Xem thêm plugin", "More plugins"), act(Do::Open(Tab::Plugins)))])
            .pad(0.0, 0.0, 0.0, 20.0),
        );
        return out;
    }
    let plugins = cx.app.widgets.plugins.iter().filter(|p| settings::fits(&s.query, &p.name, &p.about).is_some() || settings::fits(&s.query, &p.group, "").is_some());
    let mut found: Vec<N> = settings::search(&s.query).into_iter().map(|i| tile(cx, side, i.id, i.name, i.about)).collect();
    found.extend(plugins.map(|p| tile(cx, side, p.id, &p.name, &p.about)));
    out.push(blank(Len::Px(1.0), 8.0));
    out.push(if found.is_empty() {
        note(t!("Không có tiện ích nào như vậy.", "No widgets found.")).pad(4.0, 0.0, 4.0, 20.0)
    } else {
        tiles(found)
    });
    out
}

/// Các ô xếp hai cột.
fn tiles(list: Vec<N>) -> N {
    let mut rows = vec![];
    let mut list = list.into_iter().peekable();
    while list.peek().is_some() {
        rows.push(row(list.by_ref().take(2).collect::<Vec<_>>()).gap(GAP).align(Align::Start));
    }
    col(rows).gap(GAP).pad(0.0, 0.0, 0.0, 20.0)
}

/// Một tiện ích trong kho: bấm là đặt lên thanh hoặc bỏ xuống. Thứ đã ở trong pill thì dẫn sang trang Pill.
fn tile(cx: &Cx, side: Side, id: WidgetId, name: &str, about: &str) -> N {
    let on = cx.app.side_of(id).is_some();
    let in_pill = !on && cx.app.tile_page(id).is_some();
    let plugin = cx.app.widgets.plugins.iter().find(|p| p.id == id);
    let about = if in_pill { t!("Đang ở trong pill", "In pill") } else { plugin.map(plugin_level).unwrap_or(about) };
    let accent = cx.theme().accent;
    let image = if on { "f-checkmark" } else if in_pill { "f-chevron-right" } else { "f-add" };
    let mark = row([icon(image, 13.0).color(if on { BLACK } else { WHITE })])
        .size(24.0, 24.0)
        .center()
        .radius(12.0)
        .bg(if on { accent } else { CHIP });
    let style = TextStyle { lines: 2, line: 1.3, ..TextStyle::new(12.5, 500) };
    let words = col([ellipsis(name, 14.0, 600), Node::new(Kind::Text(about.into(), style)).color(MUTED)]).gap(1.0).grow();
    // Plugin còn thiếu khoá thì mở trang của nó để điền trước.
    let setup = plugin.is_some_and(|p| p.state == PluginState::NeedsSetup);
    let click = match (on, setup) {
        (true, _) => Do::Place(id, None),
        _ if in_pill => Do::Tiles(Some(id)),
        (false, true) => Do::Plugin(Some(id)),
        (false, false) => Do::Place(id, Some(side)),
    };
    let label = if on {
        tf!("Bỏ {name} khỏi thanh", "Remove {name} from bar")
    } else if in_pill {
        tf!("{name} trong pill", "{name} in pill")
    } else {
        tf!("Đặt {name} lên thanh", "Add {name} to bar")
    };
    row([cluster_icon(cx, id, 25.0), words, mark])
        .gap(12.0)
        .align(Align::Center)
        .size((full_w() - GAP) * 0.5, 72.0)
        .pad(14.0, 0.0, 12.0, 0.0)
        .radius(15.0)
        .bg(if on { accent.alpha(0.15) } else { TILE })
        .hover(HOVER)
        .button(label, act(click))
}

/// Bên còn nhiều chỗ trống hơn, để tiện ích mới thêm không bị ẩn ngay. Phải đo cả thanh nên mỗi trang chỉ hỏi một lần.
fn roomier(cx: &Cx) -> Side {
    let w = cx.screen_w();
    let pill = pilune_ui::layout(cx.ink, &super::pill(cx), w, 100.0).rect.w;
    let shown = super::bar(cx, w, pill);
    if cx.edge.vertical() {
        let height = |side| shown.iter().filter(|(c, _)| cx.app.side_of(c.id()) == side).map(|p| p.1.h).sum::<f32>();
        return if height(Some(Side::Left)) <= height(Some(Side::Right)) { Side::Left } else { Side::Right };
    }
    let (left, right) = super::free_sides(cx, &shown, w, pill * 0.5 + 14.0);
    if left > right { Side::Left } else { Side::Right }
}

// ---- Giao diện ----

/// Đã bật kính mờ mà Windows chưa cho hiện: nói vì sao và mở đúng trang để bật.
fn glass_help(why: GlassBlock) -> N {
    let open = |page| button(t!("Mở cài đặt Windows", "Windows settings"), Action::Sys(page));
    let (name, sub, right) = match why {
        GlassBlock::Unsupported => (
            t!("Windows này không hỗ trợ kính mờ.", "Frosted glass is unavailable."),
            t!("Pilune đang dùng Theo hình nền.", "Pilune uses wallpaper colors."),
            row([]),
        ),
        GlassBlock::Transparency => (
            t!("Windows đang tắt hiệu ứng trong suốt", "Windows transparency is off"),
            t!("Bật Transparency effects, kính mờ sẽ chạy ngay", "Enable transparency effects for frosted glass"),
            open(Sys::SettingsColors),
        ),
        GlassBlock::Saver => (
            t!("Windows đang tiết kiệm pin", "Battery saver is on"),
            t!("Cắm sạc hoặc tắt tiết kiệm pin, kính mờ sẽ chạy lại", "Plug in or disable battery saver to restore frosted glass"),
            open(Sys::SettingsPower),
        ),
        GlassBlock::Remote => (
            t!("Đang dùng máy qua Remote Desktop", "Remote Desktop active"),
            t!("Kính mờ tự chạy lại khi bạn ngồi ở chính máy này", "Frosted glass resumes when you return to this PC"),
            row([]),
        ),
    };
    let words = col([ellipsis(name, 14.0, 600).color(WARN), ellipsis(sub, 13.0, 500).color(MUTED)]).align(Align::Start).grow();
    line(vec![words, right]).h(Len::Px(54.0))
}

fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        let rem = s.len() - i;
        if i > 0 && rem.is_multiple_of(3) {
            out.push_str(pilune_core::lang::thousands());
        }
        out.push(ch);
    }
    out
}

/// Chiều cao thẻ trong Kho chủ đề: đủ cho hình xem trước, tên và tác giả.
const CATALOG_CARD_H: f32 = 104.0;

/// Một thẻ xem trước chủ đề dạng thanh Pilune thu nhỏ: chỉ vài `Node` tô màu, không ảnh, không cửa sổ phụ.
#[allow(clippy::too_many_arguments)]
fn theme_card(
    cx: &Cx,
    id: String,
    name: &str,
    author: Option<&str>,
    top: Color,
    deep: Color,
    accent: Color,
    is_wallpaper: bool,
    active: bool,
    card_w: f32,
) -> N {
    let (top, deep, accent) = if cx.theme().surface.light {
        pilune_core::color::light_palette(top, deep, accent)
    } else if is_wallpaper {
        (top, deep, accent)
    } else {
        let (t, _) = look::clamp_bg(top);
        let (d, _) = look::clamp_bg(deep);
        (t, d, look::clamp_accent(accent, t, d))
    };
    let preview_w = (card_w - 14.0).max(80.0);
    let preview_h = 52.0;
    let canvas_fill = if is_wallpaper {
        match &cx.theme().backdrop {
            Some(p) => Fill::Pic(p.clone()),
            None => Fill::Down(vec![(0.0, mix_color(top, WHITE, 0.08)), (preview_h, deep)]),
        }
    } else {
        Fill::Down(vec![
            (0.0, mix_color(deep, Color::rgb(0x3a3f4b), 0.34)),
            (preview_h, mix_color(deep, Color::rgb(0x1f222a), 0.28)),
        ])
    };
    let dot = |sz: f32, col: Color| blank(Len::Px(sz), sz).bg(col).radius(sz * 0.5);
    let island_fill = Fill::Fade(vec![(0.0, top), (1.0, deep)]);
    let left_island = row([dot(4.5, WHITE.alpha(0.85)), dot(4.5, WHITE.alpha(0.5))])
        .gap(3.5)
        .h(Len::Px(12.0))
        .pad(5.0, 0.0, 5.0, 0.0)
        .center()
        .fill(island_fill.clone())
        .radius(6.0);
    let mini_pill = row([
        dot(5.0, accent),
        blank(Len::Px(22.0), 2.5).bg(WHITE.alpha(0.82)).radius(1.25),
    ])
    .gap(4.0)
    .size(48.0, 12.0)
    .center()
    .fill(Fill::Down(vec![(0.0, top), (12.0, deep)]))
    .radius(6.0);
    let right_island = row([dot(4.5, WHITE.alpha(0.7)), dot(4.5, WHITE.alpha(0.85))])
        .gap(3.5)
        .h(Len::Px(12.0))
        .pad(5.0, 0.0, 5.0, 0.0)
        .center()
        .fill(island_fill)
        .radius(6.0);
    let bar_strip = row([left_island, mini_pill, right_island]).gap(4.0).justify(Align::Center).w(Len::Px(preview_w));
    let mini_card = row([
        blank(Len::Px(24.0), 6.0).bg(WHITE.alpha(0.14)).radius(3.0),
        space(),
        blank(Len::Px(18.0), 4.0).bg(accent).radius(2.0),
    ])
    .size(preview_w - 22.0, 16.0)
    .pad(6.0, 0.0, 6.0, 0.0)
    .fill(Fill::Down(vec![(0.0, top), (16.0, deep)]))
    .radius(6.0);
    let preview = stack([
        blank(Len::Px(preview_w), preview_h).fill(canvas_fill).radius(9.0),
        col([bar_strip, row([mini_card]).justify(Align::Center).w(Len::Px(preview_w))])
            .gap(6.0)
            .pad(0.0, 8.0, 0.0, 0.0)
            .w(Len::Px(preview_w)),
    ])
    .size(preview_w, preview_h)
    .radius(9.0);

    let mut label_kids = vec![ellipsis(name, 12.5, 600).color(if active { WHITE } else { WHITE.alpha(0.88) })];
    if let Some(a) = author {
        label_kids.push(ellipsis(a, 11.0, 500).color(MUTED));
    }
    let card_h = if author.is_some() { CATALOG_CARD_H } else { 88.0 };
    let body = col([preview, col(label_kids).gap(1.0).pad(2.0, 0.0, 2.0, 0.0)])
        .gap(5.0)
        .size(card_w, card_h)
        .pad(7.0, 7.0, 7.0, 5.0)
        .bg(if active { accent.alpha(0.14) } else { WHITE.alpha(0.05) })
        .radius(12.0);
    let card = if active {
        let ring = shape(
            Shape::Edge { width: 1.75, value: 1.0, color: accent },
            Len::Px(card_w),
            Len::Px(card_h),
        )
        .radius(12.0);
        stack([body, ring]).size(card_w, card_h).radius(12.0)
    } else {
        body
    };
    card.hover(HOVER).button(tf!("Chủ đề {name}", "{name} theme"), act(Do::PickTheme(id)))
}

fn blank_icon(action: pilune_core::config::BlankAction) -> &'static str {
    use pilune_core::config::BlankAction::*;
    match action {
        None => "f-subtract",
        Desktop => "f-desktop",
        TaskManager => "f-desktop-pulse",
        Mute => "f-speaker-mute",
        Screenshot => "f-screenshot",
        Start => "f-grid",
        HideBar => "f-eye-off",
    }
}

fn push_blank_choice(
    cx: &Cx,
    s: &Settings,
    name: &str,
    middle: bool,
    value: pilune_core::config::BlankAction,
    rows: &mut Vec<N>,
) {
    use pilune_core::config::BlankAction;
    let open = s.blank_menu == Some(middle);
    let accent = cx.theme().accent;
    let trigger = row([
        icon(blank_icon(value), 14.0).color(if value == BlankAction::None { MUTED } else { WHITE }),
        text(value.name(), 13.0, 600),
        icon(if open { "f-chevron-up" } else { "f-chevron-down" }, 13.0).color(MUTED),
    ])
    .gap(8.0)
    .h(Len::Px(32.0))
    .pad(12.0, 0.0, 10.0, 0.0)
    .center()
    .bg(CHIP)
    .hover(CHIP_HOVER)
    .radius(10.0)
    .button(format!("{name}: {}", value.name()), act(Do::ToggleBlankMenu(middle)));

    rows.push(line(vec![words(name, ""), trigger]).h(Len::Px(46.0)));

    if open {
        let items: Vec<N> = BlankAction::ALL
            .into_iter()
            .map(|a| {
                let on = value == a;
                let mut kids = vec![
                    row([icon(blank_icon(a), 15.0).color(if on { accent } else { MUTED })])
                        .size(20.0, 20.0)
                        .center(),
                    ellipsis(a.name(), 13.5, 600).color(if on { WHITE } else { WHITE.alpha(0.9) }).grow(),
                ];
                if on {
                    kids.push(icon("f-checkmark", 15.0).color(accent));
                }
                row(kids)
                    .gap(10.0)
                    .h(Len::Px(38.0))
                    .pad(12.0, 0.0, 12.0, 0.0)
                    .radius(10.0)
                    .bg(if on { WHITE.alpha(0.10) } else { WHITE.alpha(0.0) })
                    .hover(HOVER)
                    .button(format!("{name}: {}", a.name()), act(Do::SetBlank(middle, a)))
            })
            .collect();
        rows.push(col(items).gap(2.0).pad(12.0, 4.0, 12.0, 8.0).w(Len::Px(full_w())));
    }
}

fn opacity_slider(cx: &Cx) -> N {
    let value = cx.app.background_opacity();
    let name = t!("Độ đục nền thanh", "Bar background opacity");
    let bar = track(name, value, 0, 100, cx.theme().accent)
        .drag(0, 10., |_, f| act(Do::BackgroundOpacity((f * 100.).round() as u8)))
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::of("background_opacity"), Motion::Slide);
    let num = row([text(format!("{value}%"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, t!("0% để nền trong suốt", "Set to 0% for a transparent bar"), row([bar, num]).gap(6.).align(Align::Center))
}

fn style_slider(cx: &Cx, gap: bool) -> N {
    let value = cx.app.bar_style(gap);
    let (name, max, unit) =
        if gap { (t!("Khoảng hở tới mép", "Edge gap"), 24, " px") } else { (t!("Độ đậm bóng", "Shadow"), 100, "%") };
    let bar = track(name, value, 0, max, cx.theme().accent)
        .drag(u64::from(gap), 10., |slot, f| act(Do::BarStyle(slot == 1, (f * if slot == 1 { 24. } else { 100. }).round() as u8)))
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::at("bar-style", gap), Motion::Slide);
    let num = row([text(format!("{value}{unit}"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

fn spacing_slider(cx: &Cx) -> N {
    use pilune_core::config::MAX_ICON_SPACING;
    let value = cx.app.icon_spacing();
    let min = cx.app.min_icon_spacing();
    let name = t!("Khoảng cách biểu tượng", "Icon spacing");
    let bar = track(name, value, min, MAX_ICON_SPACING, cx.theme().accent)
        .drag(u64::from(min), 10., |slot, f| {
            let min = slot as u8;
            act(Do::IconSpacing(min + (f * f32::from(MAX_ICON_SPACING - min)).round() as u8))
        })
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::of("icon_spacing"), Motion::Slide);
    let num = row([text(format!("{value} px"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

enum BarSize { Icon, Height, Width }

fn size_slider(cx: &Cx, size: BarSize) -> N {
    let (slot, value, name, min, max) = match size {
        BarSize::Icon => (0, cx.app.bar_size(false), t!("Cỡ biểu tượng ứng dụng", "App icon size"), 16, 32),
        BarSize::Height => (1, cx.app.bar_size(true), t!("Chiều cao thanh", "Bar height"), 30, 50),
        BarSize::Width => (2, cx.app.side_width(), t!("Chiều rộng thanh", "Bar width"), 40, 64),
    };
    let bar = track(name, value, min, max, cx.theme().accent)
        .drag(slot, 10., |slot, f| {
            if slot == 2 { return act(Do::SideWidth(40 + (f * 24.).round() as u8)); }
            let (min, range) = if slot == 1 { (30, 20.) } else { (16, 16.) };
            act(Do::BarSize(slot == 1, min + (f * range).round() as u8))
        })
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::at("bar-size", slot), Motion::Slide);
    let num = row([text(format!("{value} px"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

fn radius_slider(cx: &Cx) -> N {
    // The far end is saved as the largest value, so it stays fully round when the bar gets higher.
    const ROUND: u8 = 25;
    let (value, most) = (cx.app.bar_radius(), cx.app.bar_height() * 0.5);
    let name = t!("Độ bo góc", "Corner radius");
    let bar = track(name, (value.round() as u8).min(most as u8), 0, most as u8, cx.theme().accent)
        .drag(most as u64, 10., |most, f| {
            let px = (f * most as f32).round() as u8;
            act(Do::BarRadius(if u64::from(px) >= most { ROUND } else { px }))
        })
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::of("bar-radius"), Motion::Slide);
    let num = row([text(format!("{} px", value.round()), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

/// One row that opens to the two gaps around the bar.
fn push_spacing(cx: &Cx, s: &Settings, rows: &mut Vec<N>) {
    let name = settings::spacing_name();
    let arrow = icon(if s.spacing { "f-chevron-up" } else { "f-chevron-down" }, 14.0).color(MUTED);
    rows.push(line(vec![words(name, ""), arrow]).h(Len::Px(46.0)).radius(11.0).hover(HOVER)
        .key(Key::of("bar-spacing"), Motion::Slide).button(name, act(Do::ToggleSpacing)));
    if s.spacing {
        // The side gap is for the ends of a horizontal bar.
        const INDENT: f32 = 14.0;
        let side = (!cx.edge.vertical()).then(|| side_slider(cx));
        let inner = std::iter::once(style_slider(cx, true)).chain(side).map(|n| n.w(Len::Px(full_w() - INDENT)));
        rows.push(col(inner.collect::<Vec<_>>()).pad(INDENT, 0.0, 0.0, 6.0));
    }
}

fn side_slider(cx: &Cx) -> N {
    let value = cx.app.bar_side_gap();
    let name = t!("Hai bên", "Left and right");
    let bar = track(name, value.round() as u8, 0, settings::MAX_SIDE_GAP, cx.theme().accent)
        .drag(0, 10., |_, f| act(Do::BarSide((f * f32::from(settings::MAX_SIDE_GAP)).round() as u8)))
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::of("bar-side"), Motion::Slide);
    let num = row([text(format!("{value} px"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

fn track(name: &str, value: u8, min: u8, max: u8, accent: Color) -> N {
    let fraction = f32::from(value - min) / f32::from(max - min);
    const TRACK_W: f32 = 188.0;
    let at = 10.0 + (TRACK_W - 20.0) * fraction;
    let mut bar = stack([
        row([blank(Len::Px(TRACK_W), 6.0).bg(WHITE.alpha(0.18)).radius(3.0)]).pad(0.0, 11.0, 0.0, 0.0),
        row([blank(Len::Px(at), 6.0).bg(accent).radius(3.0)]).pad(0.0, 11.0, 0.0, 0.0),
        row([blank(Len::Px(16.0), 16.0).bg(WHITE).color(WHITE).radius(8.0)]).pad(at - 8.0, 6.0, 0.0, 0.0),
    ])
    .size(TRACK_W, 28.0)
    .control(pilune_ui::node::Control::Slider { min, max, value });
    bar.label = Some(name.into());
    bar
}

fn glass_slider(name: &str, value: u8, slot: u64, accent: Color) -> N {
    let clamped = value.min(100);
    let bar = track(name, clamped, 0, 100, accent)
    .drag(slot, 10.0, |slot, f| {
        let v = (f * 100.0).round().clamp(0.0, 100.0) as u8;
        match slot {
            0 => act(Do::SetGlass { blur: Some(v), opacity: None, tint: None }),
            1 => act(Do::SetGlass { blur: None, opacity: Some(v), tint: None }),
            _ => act(Do::SetGlass { blur: None, opacity: None, tint: Some(v) }),
        }
    });
    let num = row([text(format!("{clamped}%"), 12.5, 600).color(MUTED)]).w(Len::Px(38.0)).justify(Align::End);
    row([bar, num]).gap(6.0).align(Align::Center)
}

/// Nhóm "Chủ đề" ở đầu trang Giao diện: lưới 4 cột 16 bộ có sẵn + nút Hoàn tác 10 giây + nút mở Kho chủ đề.
fn theme_presets_group(cx: &Cx) -> N {
    let cur = cx.app.config.appearance.theme.as_str();
    let cur = if cur.is_empty() { WALLPAPER_ID } else { cur };
    let live = cx.theme();
    let raw = cx.app.raw_theme(cx.monitor).unwrap_or(live);
    const INNER_PAD: f32 = 12.0;
    const CARD_GAP: f32 = 8.0;
    let card_w = ((full_w() - 2.0 * INNER_PAD - 3.0 * CARD_GAP) / 4.0).floor();

    let cards: Vec<N> = PRESETS
        .iter()
        .map(|p| {
            let is_wall = p.id == WALLPAPER_ID;
            let (top, deep, accent) = if is_wall {
                (raw.top, raw.deep, raw.accent)
            } else {
                (p.top.unwrap_or(raw.top), p.deep.unwrap_or(raw.deep), p.accent.unwrap_or(raw.accent))
            };
            theme_card(cx, p.id.into(), p.name, None, top, deep, accent, is_wall, cur == p.id, card_w)
        })
        .collect();
    let grid_rows: Vec<N> = cards.chunks(4).map(|r| row(r.to_vec()).gap(CARD_GAP)).collect();
    let grid = col(grid_rows).gap(CARD_GAP).pad(INNER_PAD, 8.0, INNER_PAD, 8.0);

    let active_in_catalog = cur.strip_prefix(CATALOG_PREFIX).and_then(look::find_catalog);
    let total_str = fmt_count(look::catalog_count());
    let catalog_sub = match &active_in_catalog {
        Some(e) => tf!("Đang dùng: {} ({})", "In use: {} ({})", e.name, e.author),
        None => t!(
            "Catppuccin, Nord, Dracula, Tokyo Night và nhiều bộ khác, có sẵn trong máy",
            "Catppuccin, Nord, Dracula, Tokyo Night and more, all built in"
        )
        .into(),
    };
    let more = tf!("Xem thêm {total_str} chủ đề", "Browse {total_str} themes");
    let open_catalog = row([words(&more, &catalog_sub), icon("f-chevron-right", 14.0).color(MUTED)])
        .gap(10.0)
        .h(Len::Px(54.0))
        .pad(15.0, 0.0, 15.0, 0.0)
        .w(Len::Px(full_w()))
        .radius(12.0)
        .hover(HOVER)
        .button(more.as_str(), act(Do::CatalogOpen(true)));

    let mut head_kids = vec![title((spec(49).title)()).grow()];
    if cx.app.theme_undo.is_some() {
        head_kids.push(
            row([icon("f-arrow-clockwise", 13.0), text(t!("Hoàn tác", "Undo"), 12.5, 600)])
                .gap(6.0)
                .h(Len::Px(28.0))
                .pad(11.0, 0.0, 11.0, 0.0)
                .center()
                .bg(cx.theme().accent.alpha(0.24))
                .hover(cx.theme().accent.alpha(0.34))
                .radius(9.0)
                .button(t!("Hoàn tác chủ đề", "Undo theme"), act(Do::UndoTheme)),
        );
    }
    let header = row(head_kids).align(Align::Center).pad(4.0, 0.0, 0.0, 8.0).w(Len::Px(full_w()));
    let boxed = col([grid, open_catalog]).pad(0.0, 4.0, 0.0, 6.0).bg(TILE).radius(15.0).w(Len::Px(full_w()));
    col([header, boxed]).pad(0.0, 0.0, 0.0, 20.0)
}

fn material_preview(cx: &Cx, material: Material) -> N {
    let raw = cx.app.raw_theme(cx.monitor).unwrap_or(cx.theme());
    let mut look = cx.app.look();
    look.material = material;
    let theme = raw.with(&look);
    let swatch = || space().size(56., 32.).radius(7.);
    let gradient = Fill::Fade(vec![(0., theme.top), (1., theme.deep)]);
    let source = raw.thumb.as_ref().or(raw.backdrop.as_ref());
    match material {
        Material::Mica | Material::MicaDark => source.map_or_else(|| swatch().fill(gradient), |p| {
            swatch().fill(Fill::Pic(pilune_ui::paint::material_sample(p, material, look.light)))
        }),
        Material::FrostedGlass | Material::LiquidGlass | Material::Acrylic => {
            let base = source.map_or_else(|| swatch().bg(theme.accent), |p| {
                swatch().fill(Fill::Pic(pilune_ui::paint::material_sample(p, material, look.light)))
            });
            stack([base, swatch().fill(crate::frames::glass_tint(&theme, gradient, None))]).size(56., 32.)
        }
        _ => swatch().fill(gradient),
    }
}

/// Nhóm "Chất liệu nền" (độc lập với chủ đề).
fn material_group(cx: &Cx, s: &Settings) -> N {
    let mat = cx.app.material();
    let g = &cx.app.config.appearance;
    let accent = cx.theme().accent;

    let trigger = row([text(mat.name(), 13.0, 600), icon(if s.material_menu { "f-chevron-up" } else { "f-chevron-down" }, 13.0).color(MUTED)])
        .gap(8.0)
        .h(Len::Px(32.0))
        .pad(12.0, 0.0, 10.0, 0.0)
        .center()
        .bg(CHIP)
        .hover(CHIP_HOVER)
        .radius(10.0)
        .button(tf!("Chất liệu nền: {}", "Background: {}", mat.name()), act(Do::ToggleMaterialMenu));

    let mut rows = vec![
        line(vec![
            row([icon("f-layer", 18.0).color(MUTED)]).size(24.0, 24.0).center(),
            words(t!("Chất liệu nền", "Background"), mat.about()),
            trigger,
        ])
        .h(Len::Px(56.0)),
    ];

    if s.material_menu {
        let items: Vec<N> = Material::VISIBLE
            .into_iter()
            .map(|m| {
                let on = mat == m;
                let mut kids = vec![
                    material_preview(cx, m),
                    col([
                        ellipsis(m.name(), 13.5, 600).color(if on { WHITE } else { WHITE.alpha(0.9) }),
                        ellipsis(m.about(), 12.0, 500).color(MUTED),
                    ])
                    .grow(),
                ];
                if on {
                    kids.push(icon("f-checkmark", 15.0).color(accent));
                }
                row(kids)
                    .gap(10.0)
                    .h(Len::Px(46.0))
                    .pad(12.0, 0.0, 12.0, 0.0)
                    .radius(10.0)
                    .bg(if on { WHITE.alpha(0.10) } else { WHITE.alpha(0.0) })
                    .hover(HOVER)
                    .button(tf!("Chọn chất liệu {}", "Select {}", m.name()), act(Do::SetMaterial(m)))
            })
            .collect();
        rows.push(col(items).gap(2.0).pad(12.0, 4.0, 12.0, 8.0).w(Len::Px(full_w())));
    }

    if mat.is_glass() {
        rows.extend(cx.app.glass_block.map(glass_help));
        rows.push(
            line(vec![
                row([icon("f-sparkle", 16.0).color(accent)]).size(22.0, 22.0).center(),
                words(
                    t!("Tuỳ chỉnh kính", "Adjust glass"),
                    t!("Thay đổi hiển thị ngay trên thanh, bảng, thẻ và Start", "Preview live on the bar, panels, cards and Start"),
                ),
                button(t!("Về mặc định", "Reset"), act(Do::ResetGlass)),
            ])
            .h(Len::Px(52.0)),
        );
        rows.push(setting(
            (spec(60).title)(),
            t!("Mức làm mờ hình phía sau lớp kính", "Blur the image behind the glass"),
            glass_slider((spec(60).title)(), g.glass_blur, 0, accent),
        ));
        rows.push(setting(
            t!("Độ phủ màu kính", "Glass tint"),
            t!("Độ đậm của màu nền giúp chữ dễ đọc", "Adjust the tint to keep text readable"),
            glass_slider(t!("Độ phủ màu", "Opacity"), g.glass_tint, 1, accent),
        ));
        rows.push(setting(
            (spec(62).title)(),
            t!("Độ rực sắc màu chủ đề pha lên lớp kính", "Theme color intensity on glass"),
            glass_slider((spec(62).title)(), g.glass_saturation, 2, accent),
        ));
    }
    group(t!("Chất liệu nền", "Background"), rows)
}

/// Dòng chỉnh một màu (nền trên / nền dưới): ô màu thật, mã hex, nút Sửa và nút lấy màu trên màn hình.
fn bg_color_row(cx: &Cx, s: &Settings, name: &str, key: &str, raw_hex: &str, live: Color, slot_kind: ThemeColorSlot) -> N {
    let slot = Slot::Text("appearance".into(), key.into());
    if s.editing.as_ref() == Some(&slot) {
        return typing(cx, s, t!("Ví dụ #1a202c (để trống là theo chủ đề)", "E.g. #1a202c (blank for theme color)"), false);
    }
    let shown = if raw_hex.trim().is_empty() {
        tf!("{} (theo chủ đề)", "{} (theme)", look::hex_string(live))
    } else {
        raw_hex.trim().to_lowercase()
    };
    let swatch = stack([
        blank(Len::Px(26.0), 26.0).bg(live).radius(7.0),
        shape(Shape::Edge { width: 1.0, value: 1.0, color: WHITE.alpha(0.24) }, Len::Px(26.0), Len::Px(26.0)).radius(7.0),
    ])
    .size(26.0, 26.0);
    let drop = row([icon("f-eyedropper", 14.0)])
        .size(30.0, 28.0)
        .center()
        .bg(CHIP)
        .hover(CHIP_HOVER)
        .radius(9.0)
        .button(tf!("Lấy {name} trên màn hình", "Pick {name} on screen"), act(Do::PickThemeColor(slot_kind)))
        .tip(t!("Lấy màu trên màn hình", "Pick screen color"));
    let right = row([swatch, button(t!("Sửa", "Edit"), act(Do::Edit(Some(slot)))), drop]).gap(8.0);
    setting(name, &shown, right)
}

/// Nhóm "Chỉnh thêm": màu nhấn, màu nền trên và dưới, bo góc, viền mảnh.
fn tweak_group(cx: &Cx, s: &Settings, extra: bool) -> N {
    let colors = [
        (t!("Xanh dương", "Blue"), "#8ab4ff"),
        (t!("Xanh ngọc", "Teal"), "#5fd3c4"),
        (t!("Xanh lá", "Green"), "#8fd98a"),
        (t!("Vàng", "Yellow"), "#f2cf63"),
        (t!("Cam", "Orange"), "#f0a36b"),
        (t!("Hồng", "Pink"), "#f191b2"),
        (t!("Tím", "Purple"), "#b9a0f5"),
    ];
    let c = &cx.app.config;
    let g = &c.appearance;
    let theme = cx.theme();
    let now = c.color.accent.to_lowercase();
    let dot = |name: &str, fill: Fill, on: bool, value: &str| {
        let inside = Node::new(Kind::Space).size(22.0, 22.0).fill(fill).radius(11.0);
        let ring = row([inside]).size(30.0, 30.0).center().radius(15.0);
        let ring = if on { ring.bg(WHITE.alpha(0.55)) } else { ring.hover(CHIP) };
        ring.button(name, choose("color", "accent", value))
    };
    let own = [theme.accent, theme.accent_light];
    let mut dots = vec![dot(t!("Theo chủ đề", "Use theme"), Fill::Down(vec![(0.0, own[1]), (22.0, own[0])]), now.is_empty(), "")];
    dots.extend(colors.map(|(name, hex)| {
        let col = pilune_core::color::hex(hex).unwrap_or(WHITE);
        dot(name, Fill::Color(col), now == hex, hex)
    }));
    dots.push(
        row([icon("f-eyedropper", 14.0)])
            .size(30.0, 30.0)
            .center()
            .bg(CHIP)
            .hover(CHIP_HOVER)
            .radius(15.0)
            .button(t!("Lấy màu nhấn trên màn hình", "Pick screen accent"), act(Do::PickThemeColor(ThemeColorSlot::Accent)))
            .tip(t!("Lấy màu nhấn trên màn hình", "Pick screen accent")),
    );
    let accent_name = if now.is_empty() {
        t!("Theo chủ đề", "Use theme").to_string()
    } else {
        colors.iter().find(|x| x.1 == now).map_or(now.clone(), |x| x.0.to_string())
    };

    let mut rows = vec![
        editable(cx, s, t!("Mã màu nhấn riêng", "Custom accent"), &c.color.accent, t!("Ví dụ #ff8800", "E.g. #ff8800"), Slot::Text("color".into(), "accent".into())),
        bg_color_row(cx, s, t!("Màu nền trên", "Top color"), "background_top", &g.background_top, theme.top, ThemeColorSlot::Top),
        bg_color_row(cx, s, t!("Màu nền dưới", "Bottom color"), "background_bottom", &g.background_bottom, theme.deep, ThemeColorSlot::Deep),
    ];
    if !g.background_top.trim().is_empty() || !g.background_bottom.trim().is_empty() {
        rows.push(setting(t!("Màu nền đã chỉnh riêng", "Custom background"), t!("Trả nền trên và dưới về đúng màu của chủ đề", "Restore both theme background colors"), button(t!("Đặt lại nền", "Reset colors"), act(Do::ResetThemeColors))));
    }
    if theme.surface.darkened {
        rows.push(
            line(vec![
                icon("f-info", 15.0).color(WARN),
                ellipsis(t!("Đã làm tối bớt để đọc được chữ", "Darkened for contrast"), 13.0, 600).color(WARN),
            ])
            .h(Len::Px(34.0)),
        );
    }
    if extra { group(t!("Chỉnh thêm", "More options"), rows) } else {
        group("",vec![        setting(t!("Màu nhấn", "Accent"), &accent_name, row(dots).gap(3.0)),
])
    }
}
fn glass(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let g = &c.appearance;
    let corner = |c: Corners| (c.name(), g.corners == c, act(Do::SetCorners(c)));
    let rows = vec![
        setting(
            t!("Bo góc", "Corners"),
            t!("Đổi độ cong khung; hình tròn và Pill luôn giữ tròn", "Adjust corners. Circles and pills stay rounded"),
            segments(cx, t!("Bo góc", "Corners"), &[corner(Corners::Square), corner(Corners::Medium), corner(Corners::Round)]),
        ),
        setting(
            t!("Viền mảnh", "Outline"),
            t!("Kẻ viền 1 px quanh thanh, pill, bảng, thẻ và menu", "Add a 1 px border to bars, pills, panels, cards and menus"),
            onoff(cx, t!("Viền mảnh", "Outline"), g.thin_border, act(Do::SetThinBorder(!g.thin_border))),
        ),
    ];
    vec![material_group(cx, s), group("", rows)]
}
fn auto_dark_rows(cx: &Cx) -> Vec<N> {
    use pilune_core::config::AutoDark;
    let look = &cx.app.config.appearance;
    let title = (spec(215).title)();
    let pick = |label, mode, key| (label, look.auto_dark == mode, choose("appearance", "auto_dark", key));
    let mut rows = vec![setting(
        title,
        t!("Cho Windows và các ứng dụng", "For Windows and apps"),
        segments(cx, title, &[
            pick(t!("Tắt", "Off"), AutoDark::Off, "off"),
            pick(t!("Theo mặt trời", "By the sun"), AutoDark::Sun, "sun"),
            pick(t!("Theo giờ", "By the clock"), AutoDark::Hours, "hours"),
        ]),
    )];
    let place = pilune_core::widget::online::weather_place(cx.app);
    let hour = |title: &str, key: &str, now: u8| {
        let step = |label: &str, name: &str, next: u8| {
            row([text(label, 15.0, 600)]).size(30.0, 30.0).center().bg(WHITE.alpha(0.12)).radius(8.0).hover(WHITE.alpha(0.18))
                .button(format!("{title}: {name}"), put("appearance", key, Value::Int(next.into())))
        };
        setting(title, "", row([
            step("−", t!("Sớm hơn", "Earlier"), (now + 23) % 24),
            row([text(cx.app.config.clock.hm(now, 0), 13.5, 600)]).w(Len::Px(if cx.app.config.clock.twelve_hour { 80. } else { 56. })).center(),
            step("+", t!("Muộn hơn", "Later"), (now + 1) % 24),
        ]).gap(4.0))
    };
    match look.auto_dark {
        AutoDark::Off => {}
        AutoDark::Sun => rows.push(setting(
            t!("Nơi tính giờ mặt trời", "Place for sunrise and sunset"),
            if place.is_empty() { t!("Chưa chọn thì Windows giữ nguyên", "Nothing changes until you choose one") } else { place },
            button(if place.is_empty() { t!("Chọn", "Choose") } else { t!("Chọn lại", "Change") }, act(Do::Open(Tab::Weather))),
        )),
        AutoDark::Hours => {
            rows.push(hour(t!("Bật nền tối lúc", "Dark from"), "dark_from", look.dark_from));
            rows.push(hour(t!("Tắt nền tối lúc", "Light from"), "dark_to", look.dark_to));
        }
    }
    if look.auto_dark != AutoDark::Off && look.brightness != pilune_core::look::Brightness::System {
        rows.push(note(t!("Pilune giữ màu riêng. Chọn Theo Windows ở trên để đổi cùng.", "Pilune keeps its own look. Choose Follow Windows above to change it too.")).pad(15.0, 2.0, 15.0, 10.0));
    }
    rows
}
fn look(cx: &Cx, s: &Settings) -> Vec<N> {
    use pilune_core::look::Brightness::{Dark, Light, System};
    let brightness = (spec(207).title)();
    let choice = |label, mode| (label, cx.app.config.appearance.brightness == mode, act(Do::SetBrightness(mode)));
    let brightness_row =
        line(vec![
            text(brightness, 13.5, 600).grow(),
            segments(cx, brightness, &[
                choice(t!("Tối", "Dark"), Dark),
                choice(t!("Sáng", "Light"), Light),
                choice(t!("Theo Windows", "Follow Windows"), System),
            ]),
        ]).h(Len::Px(52.0));
    let mut out = vec![
        group("", vec![brightness_row]),
        group("", auto_dark_rows(cx)),
        theme_presets_group(cx),
        group(
            "",
            vec![toggle(
                cx,
                (spec(50).title)(),
                t!("Thanh lấy màu từ icon của app đang mở", "Use the active app icon color for the bar"),
                cx.app.config.color.follow_app,
                "color",
                "follow_app",
            )],
        ),
        tweak_group(cx, s, false),
        my_themes_group(cx, s),
    ];

    advanced(s, &mut out, || vec![tweak_group(cx, s, true), share_group(cx, s)]);
    out
}
pub(super) fn language_options(current: pilune_core::config::Language) -> Vec<(&'static str, &'static str, bool)> {
    use pilune_core::config::Language;
    let mut out = vec![
        (t!("Theo Windows", "Match Windows"), "auto", current == Language::Auto),
        ("Tiếng Việt", "vi", current == Language::Vi),
        ("English", "en", current == Language::En),
    ];
    for (i, &(code, name)) in pilune_core::lang::LANGUAGES.iter().enumerate() {
        out.push((name, code, current == Language::Other(i as u8 + 2)));
    }
    out
}

pub(super) fn language_trigger(label: &str, current: pilune_core::config::Language, open: bool) -> N {
    let options = language_options(current);
    let active = options.iter().find(|o| o.2).map_or("English", |o| o.0);
    row([
        text(active, 13.0, 600),
        icon(if open { "f-chevron-up" } else { "f-chevron-down" }, 13.0).color(MUTED),
    ])
    .gap(8.0)
    .h(Len::Px(32.0))
    .pad(12.0, 0.0, 10.0, 0.0)
    .center()
    .bg(CHIP)
    .hover(CHIP_HOVER)
    .radius(10.0)
    .button(format!("{label}: {active}"), act(Do::ToggleLanguageMenu))
}

pub(super) fn language_menu_items(cx: &Cx, label: &str, current: pilune_core::config::Language) -> N {
    let accent = cx.theme().accent;
    let mut items = language_options(current)
        .into_iter()
        .map(|(name, code, on)| {
            let mut kids = vec![
                ellipsis(name, 13.5, 600).color(if on { WHITE } else { WHITE.alpha(0.9) }).grow(),
            ];
            if on {
                kids.push(icon("f-checkmark", 15.0).color(accent));
            }
            row(kids)
                .gap(10.0)
                .h(Len::Px(38.0))
                .pad(12.0, 0.0, 12.0, 0.0)
                .radius(10.0)
                .bg(if on { WHITE.alpha(0.10) } else { WHITE.alpha(0.0) })
                .hover(HOVER)
                .button(format!("{label}: {name}"), choose("appearance", "language", code))
        });
    // Two columns, so the list stays short enough for the page.
    let mut rows = Vec::new();
    while let Some(first) = items.next() {
        let second = items.next().unwrap_or_else(|| row([]));
        rows.push(row([col([first]).grow(), col([second]).grow()]).gap(4.0));
    }
    col(rows).gap(2.0)
}

fn language_group(cx: &Cx, s: &Settings) -> N {
    let current = cx.app.config.appearance.language;
    let label = t!("Ngôn ngữ", "Language");
    let mut rows = vec![setting(
        label,
        t!("Theo Windows thì chọn theo danh sách ngôn ngữ của máy", "Windows follows your PC's language list"),
        language_trigger(label, current, s.language_menu),
    )];
    if s.language_menu {
        rows.push(language_menu_items(cx, label, current).pad(12.0, 4.0, 12.0, 8.0).w(Len::Px(full_w())));
    }
    group("", rows)
}
fn text_motion(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let g = &c.appearance;
    let size = |name, v: UiSize, key| (name, g.size == v, choose("appearance", "size", key));
    let weight = |name, v: FontWeight, key| (name, g.font_weight == v, choose("appearance", "font_weight", key));
    let feel = |name, v: MotionFeel, key| (name, g.motion == v, choose("appearance", "motion", key));
    let speed = |name, v: MotionSpeed, key| (name, g.motion_speed == v, choose("appearance", "motion_speed", key));
    let expanded = s.motion_pulse_until.is_some();
    let (pw, ph, prad) = if expanded { (168.0, 22.0, 11.0) } else { (60.0, 16.0, 8.0) };
    let demo_pill = Node::new(Kind::Space).size(pw, ph).bg(cx.theme().accent).radius(prad).key(Key::of("motion-preview-pill"), Motion::Stretch);
    let demo_box = row([demo_pill])
        .size(210.0, 36.0)
        .center()
        .bg(BLACK.alpha(0.35))
        .hover(WHITE.alpha(0.06))
        .radius(12.0)
        .button(t!("Xem thử chuyển động", "Preview motion"), act(Do::PreviewMotion));
    vec![
        group(
            t!("Cỡ và chữ", "Size and text"),
            vec![
                setting(
                    (spec(65).title)(),
                    t!("Đổi cỡ thanh, bảng, thẻ và vùng làm việc", "Resize the bar and panels"),
                    segments(
                        cx,
                        t!("Cỡ", "Size"),
                        &[
                            size(t!("Nhỏ", "Small"), UiSize::Small, "small"),
                            size(t!("Vừa", "Medium"), UiSize::Medium, "medium"),
                            size(t!("Lớn", "Large"), UiSize::Large, "large"),
                            size(t!("Rất lớn", "Extra large"), UiSize::ExtraLarge, "extra_large"),
                        ],
                    ),
                ),
                setting(
                    t!("Độ đậm chữ", "Text weight"),
                    "",
                    segments(
                        cx,
                        t!("Chữ", "Text"),
                        &[
                            weight(t!("Mảnh", "Light weight"), FontWeight::Light, "light"),
                            weight(t!("Thường", "Regular"), FontWeight::Regular, "regular"),
                            weight(t!("Đậm", "Bold"), FontWeight::Bold, "bold"),
                        ],
                    ),
                ),
            ],
        ),
        group(
            t!("Chuyển động", "Motion"),
            vec![
                setting(
                    t!("Kiểu chuyển động", "Motion style"),
                    t!("Nảy theo lò xo, hoặc Êm không vượt quá đích", "Bounce like a spring or stop smoothly at the target"),
                    segments(
                        cx,
                        t!("Chuyển động", "Motion"),
                        &[feel(t!("Nảy", "Bounce"), MotionFeel::Bouncy, "bouncy"), feel(t!("Êm", "Smooth"), MotionFeel::Smooth, "smooth")],
                    ),
                ),
                setting(
                    (spec(68).title)(),
                    "",
                    segments(
                        cx,
                        (spec(68).title)(),
                        &[
                            speed(t!("Chậm", "Slow"), MotionSpeed::Slow, "slow"),
                            speed(t!("Vừa", "Medium"), MotionSpeed::Normal, "normal"),
                            speed(t!("Nhanh", "Fast"), MotionSpeed::Fast, "fast"),
                        ],
                    ),
                ),
                setting((spec(69).title)(), t!("Bấm để chạy lại", "Click to replay"), demo_box),
            ],
        ),
        note(t!(
            "Hiệu ứng động theo cài đặt của Windows: Trợ năng, Hiệu ứng hình ảnh, Hiệu ứng hoạt hình.",
            "Follows Windows Settings > Accessibility > Visual effects > Animation effects."
        ))
        .pad(4.0, 0.0, 4.0, 20.0),
    ]
}

/// Nhóm "Chủ đề của tôi": lưu, áp dụng, đổi tên, nhân bản và xoá (bấm hai lần).
fn my_themes_group(cx: &Cx, s: &Settings) -> N {
    let cur = cx.app.config.appearance.theme.as_str();
    let accent = cx.theme().accent;
    let mut rows = vec![];
    if s.editing == Some(Slot::ThemeSaveName) {
        rows.push(typing_with(cx, s, t!("Tên chủ đề của bạn", "Theme name"), false, t!("Lưu", "Save")));
    } else {
        rows.push(setting(
            t!("Lưu chủ đề hiện tại", "Save current theme"),
            t!("Giữ lại bộ màu đang dùng để chọn lại sau", "Keep these colors for later"),
            button(t!("Lưu thành chủ đề", "Save as theme"), act(Do::Edit(Some(Slot::ThemeSaveName)))),
        ));
    }
    for t in &cx.app.custom_themes {
        if s.editing == Some(Slot::ThemeRename(t.id.clone())) {
            rows.push(typing_with(cx, s, t!("Tên mới cho chủ đề", "New theme name"), false, t!("Đổi tên", "Rename")));
            continue;
        }
        let full_id = format!("{CUSTOM_PREFIX}{}", t.id);
        let active = cur == full_id;
        let top = t.top.unwrap_or(cx.theme().top);
        let deep = t.deep.unwrap_or(cx.theme().deep);
        let ac = t.accent.unwrap_or(accent);
        let swatches = row([
            blank(Len::Px(14.0), 14.0).bg(deep).radius(4.0),
            blank(Len::Px(14.0), 14.0).bg(top).radius(4.0),
            blank(Len::Px(14.0), 14.0).bg(ac).radius(7.0),
        ])
        .gap(3.0)
        .pad(4.0, 4.0, 4.0, 4.0)
        .bg(BLACK.alpha(0.32))
        .radius(7.0);
        let confirm_del = s.delete_theme_confirm.as_ref().is_some_and(|(id, _)| id == &t.id);
        let del_btn = if confirm_del {
            row([text(t!("Bấm nữa để xoá", "Press again to delete"), 12.5, 600).color(BAD)])
                .h(Len::Px(28.0))
                .pad(10.0, 0.0, 10.0, 0.0)
                .center()
                .bg(BAD.alpha(0.20))
                .hover(BAD.alpha(0.28))
                .radius(9.0)
                .button(tf!("Xác nhận xoá {}", "Confirm delete {}", t.name), act(Do::DeleteTheme(t.id.clone())))
        } else {
            button(t!("Xoá", "Delete"), act(Do::DeleteTheme(t.id.clone())))
        };
        let sub = if active { t!("Đang dùng", "In use") } else { t.corners.name() };
        let apply = row([swatches, words(&t.name, sub)])
            .gap(10.0)
            .grow()
            .h(Len::Px(42.0))
            .pad(6.0, 0.0, 6.0, 0.0)
            .radius(10.0)
            .bg(if active { accent.alpha(0.16) } else { WHITE.alpha(0.0) })
            .hover(HOVER)
            .button(tf!("Dùng chủ đề {}", "Use {} theme", t.name), act(Do::PickTheme(full_id)));
        rows.push(
            line(vec![
                apply,
                button(t!("Đổi tên", "Rename"), act(Do::Edit(Some(Slot::ThemeRename(t.id.clone()))))),
                button(t!("Nhân bản", "Duplicate"), act(Do::DuplicateTheme(t.id.clone()))),
                del_btn,
            ])
            .gap(6.0)
            .h(Len::Px(54.0)),
        );
    }
    group(t!("Chủ đề của tôi", "My themes"), rows)
}

/// Nhóm "Chia sẻ": chép mã `pilune-1:…` hoặc dán mã của người khác.
fn share_group(cx: &Cx, s: &Settings) -> N {
    let mut rows = vec![setting(
        t!("Chia sẻ chủ đề", "Share theme"),
        t!("Mã ngắn pilune-1:… chỉ chứa màu và số", "pilune-1:… only stores colors and numbers"),
        row([
            button(t!("Chép mã", "Copy code"), act(Do::CopyThemeCode)),
            button(t!("Dán mã", "Paste code"), act(Do::PasteThemeCode)),
            button(t!("Nhập mã", "Enter code"), act(Do::Edit(Some(Slot::ThemePasteCode)))),
        ])
        .gap(6.0),
    )];
    if s.editing == Some(Slot::ThemePasteCode) {
        rows.push(typing_with(cx, s, t!("Dán mã pilune-1:… rồi bấm Áp dụng", "Paste pilune-1:… and click Apply"), false, t!("Áp dụng", "Apply")));
    }
    if let Some((msg, is_err)) = &s.share_note {
        let style = TextStyle { lines: 3, line: 1.35, ..TextStyle::new(12.5, 600) };
        rows.push(
            line(vec![
                Node::new(Kind::Text(msg.clone(), style)).color(if *is_err { WARN } else { MUTED }).grow(),
            ])
            .h(Len::Px(36.0)),
        );
    }
    group(t!("Chia sẻ", "Share"), rows)
}

/// Trang "Kho chủ đề" ảo hoá: chỉ dựng các hàng đang thấy trong khung nhìn, cuộn mượt qua 1.300+ bộ.
fn theme_catalog_page(cx: &Cx, s: &Settings, avail_h: f32) -> N {
    const CARD_H: f32 = CATALOG_CARD_H;
    const ROW_GAP: f32 = 8.0;
    const SCROLLBAR_W: f32 = 10.0;
    const GRID_GAP: f32 = 8.0;

    let accent = cx.theme().accent;
    let total = s.catalog.as_ref().map_or(0, Vec::len);
    let shown = s.catalog_hits.len();
    let cur = cx.app.config.appearance.theme.as_str();

    let search_input = Node::new(Kind::Input {
        hint: t!("Tìm theo tên chủ đề hoặc tác giả…", "Find a theme or author…").into(),
        style: TextStyle::new(14.0, 500),
        make: |t| act(Do::CatalogQuery(t)),
        live: Some(Live {
            value: s.catalog_query.clone(),
            turn: s.turn,
            typed: |t| act(Do::CatalogQuery(t)),
            nav: |_| None,
        }),
        secret: false,
    })
    .grow()
    .key(Key::of("catalog-search"), Motion::Slide);
    let mut search_kids = vec![icon("f-search", 15.0).color(MUTED), search_input];
    if !s.catalog_query.is_empty() {
        search_kids.push(
            row([icon("f-dismiss", 12.0).color(MUTED)])
                .size(28.0, 28.0)
                .center()
                .radius(8.0)
                .hover(HOVER)
                .button(t!("Xoá tìm kiếm", "Clear search"), act(Do::CatalogQuery(String::new()))),
        );
    }
    let search_box = row(search_kids)
        .gap(8.0)
        .h(Len::Px(36.0))
        .pad(11.0, 0.0, 5.0, 0.0)
        .bg(BLACK.alpha(0.35))
        .radius(10.0)
        .grow();
    let count_lbl = text(format!("{}/{}", fmt_count(shown), fmt_count(total)), 12.5, 600).color(MUTED);
    let top_row = row([search_box, count_lbl]).gap(10.0).h(Len::Px(38.0)).w(Len::Px(full_w()));

    // Hàng lọc nhanh chia 2 hàng gọn gàng để không tràn bề rộng full_w().
    let filter_chip = |label: &str, q: &str| {
        let on = s.catalog_query.eq_ignore_ascii_case(q) || (q.is_empty() && s.catalog_query.trim().is_empty());
        row([text(label, 12.0, 600).color(if on { WHITE } else { MUTED })])
            .h(Len::Px(28.0))
            .pad(10.0, 0.0, 10.0, 0.0)
            .center()
            .radius(14.0)
            .bg(if on { accent.alpha(0.28) } else { WHITE.alpha(0.08) })
            .hover(HOVER)
            .button(tf!("Lọc {label}", "Filter {label}"), act(Do::CatalogQuery(q.into())))
    };
    let mut r1 = vec![filter_chip(t!("Tất cả", "All"), "")];
    r1.extend(CATALOG_FILTERS[..6].iter().map(|&f| filter_chip(f, f)));
    let r2: Vec<N> = CATALOG_FILTERS[6..].iter().map(|&f| filter_chip(f, f)).collect();
    let filters = col([row(r1).gap(5.0), row(r2).gap(5.0)]).gap(5.0).w(Len::Px(full_w()));

    let grid_h = (avail_h - 38.0 - 66.0 - 24.0).max(200.0);
    let vis_rows = ((grid_h + ROW_GAP) / (CARD_H + ROW_GAP)).floor().max(2.0) as usize;
    let total_rows = shown.div_ceil(3);
    let start_row = s.catalog_scroll.min(total_rows.saturating_sub(vis_rows));
    let end_row = (start_row + vis_rows).min(total_rows);
    let grid_w = full_w() - SCROLLBAR_W - 8.0;
    let card_w = ((grid_w - 2.0 * GRID_GAP) / 3.0).floor();

    let grid_body = if let Some(list) = &s.catalog {
        if shown == 0 {
            row([text(t!("Không tìm thấy chủ đề nào khớp.", "No matching themes."), 13.5, 500).color(MUTED)])
                .size(grid_w, grid_h)
                .center()
        } else {
            let mut rows_ui = Vec::with_capacity(end_row - start_row);
            for r in start_row..end_row {
                let mut cells = Vec::with_capacity(3);
                for c in 0..3 {
                    let pos = r * 3 + c;
                    if let Some(&idx) = s.catalog_hits.get(pos)
                        && let Some(e) = list.get(idx)
                    {
                        let full_id = format!("{CATALOG_PREFIX}{}", e.id);
                        cells.push(theme_card(
                            cx,
                            full_id.clone(),
                            &e.name,
                            Some(&e.author),
                            e.top,
                            e.deep,
                            e.accent,
                            false,
                            cur == full_id,
                            card_w,
                        ));
                    }
                }
                rows_ui.push(row(cells).gap(GRID_GAP).align(Align::Start));
            }
            col(rows_ui).gap(ROW_GAP).size(grid_w, grid_h)
        }
    } else {
        row([text(t!("Đang tải kho chủ đề…", "Loading themes…"), 13.5, 500).color(MUTED)]).size(grid_w, grid_h).center()
    };

    // Thanh cuộn ảo bên phải: kéo hoặc bấm để nhảy nhanh qua 400+ hàng.
    let thumb_h = if total_rows <= vis_rows {
        grid_h
    } else {
        ((vis_rows as f32 / total_rows as f32) * grid_h).clamp(28.0, grid_h)
    };
    let max_scroll = total_rows.saturating_sub(vis_rows);
    let thumb_y = if max_scroll == 0 {
        0.0
    } else {
        (start_row as f32 / max_scroll as f32) * (grid_h - thumb_h)
    };
    let scrollbar = stack([
        blank(Len::Px(6.0), grid_h).bg(WHITE.alpha(0.08)).radius(3.0),
        col([blank(Len::Px(6.0), thumb_h).bg(WHITE.alpha(0.32)).radius(3.0)]).pad(0.0, thumb_y, 0.0, 0.0),
    ])
    .size(SCROLLBAR_W, grid_h)
    .align(Align::Center);
    let body_row = row([grid_body, scrollbar])
        .gap(8.0)
        .size(full_w(), grid_h)
        .wheel(|delta| act(Do::CatalogScroll(delta * 2)));

    col([top_row, filters, body_row])
        .gap(10.0)
        .pad(side_pad(), 4.0, side_pad(), 14.0)
        .size(page_w(), avail_h)
}

fn edges() -> [(&'static str, Edge, &'static str); 4] {
    [
        (t!("Ở trên", "Top"), Edge::Top, "top"),
        (t!("Ở dưới", "Bottom"), Edge::Bottom, "bottom"),
        (t!("Trái", "Left"), Edge::Left, "left"),
        (t!("Phải", "Right"), Edge::Right, "right"),
    ]
}

fn edge_choices(cx: &Cx) -> [(&'static str, bool, Action); 4] {
    edges().map(|(name, e, key)| (name, cx.app.config.bar.position == e, choose("bar", "position", key)))
}

fn bar_position(cx: &Cx) -> N {
    let name = t!("Vị trí thanh", "Bar position");
    setting(name, "", segments(cx, t!("Vị trí", "Position"), &edge_choices(cx)))
}

fn app_alignment(cx: &Cx) -> N {
    use pilune_core::config::AppAlignment;
    let name = t!("Vị trí ứng dụng", "App alignment");
    let option = |label, value, key| (label, cx.app.app_alignment() == Some(value), choose("bar", "app_alignment", key));
    setting(name, "", segments(cx, name, &[
        option(t!("Đầu", "At start"), AppAlignment::Start, "start"),
        option(t!("Giữa", "Center"), AppAlignment::Center, "center"),
        option(t!("Cuối", "At end"), AppAlignment::End, "end"),
    ]))
}

fn app_position_slider(cx: &Cx) -> N {
    use pilune_core::config::AppAlignment;
    let value = match cx.app.app_alignment() {
        Some(AppAlignment::Start) => 0,
        Some(AppAlignment::Center) => 50,
        Some(AppAlignment::End) => 100,
        Some(AppAlignment::At(percent)) => percent,
        None => {
            let bar = &cx.app.config.bar;
            if bar.right.iter().chain(&bar.right_edge).any(|id| id == "apps") { 100 } else { 0 }
        }
    };
    let name = t!("Chỉnh vị trí ứng dụng", "Fine-tune app position");
    let bar = track(name, value, 0, 100, cx.theme().accent)
        .drag(0, 10., |_, f| act(Do::AppPosition((f * 100.).round() as u8)))
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::of("app_position"), Motion::Slide);
    let num = row([text(format!("{value}%"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, t!("Đặt ở bất kỳ chỗ trống nào trên thanh", "Anywhere in the free space of the bar"), row([bar, num]).gap(6.).align(Align::Center))
}

/// Trang Thanh, phần "Kiểu dáng": mọi thứ của thanh trừ tiện ích nằm trên nó.
fn bar_style(cx: &Cx, s: &Settings) -> Vec<N> {
    use pilune_core::config::AutoHide;
    let c = &cx.app.config;
    let bar = &c.bar;
    let fs_mode = |name, m: FullscreenBar, key| (name, c.bar.fullscreen == m, choose("bar", "fullscreen", key));
    let hide_mode = |label, value, key| (label, bar.auto_hide == value, choose("bar", "auto_hide", key));
    let slide_speed = |label, v| (label, bar.slide == v, put("bar", "slide", Value::Int(i64::from(v))));
    let show_delay = |label, v| (label, bar.reveal_delay == v, put("bar", "reveal_delay", Value::Int(v as i64)));
    let mut out = vec![
        group(
            t!("Vị trí và kích cỡ", "Position and size"),
            {
                let mut rows = vec![bar_position(cx)];
                let has_axis = |vertical| bar.position.vertical() == vertical
                    || (0..cx.app.monitors.len()).any(|i| cx.app.has_bar(i) && cx.app.bar_edge(i).vertical() == vertical);
                if has_axis(false) { rows.push(size_slider(cx, BarSize::Height)); }
                if has_axis(true) { rows.push(size_slider(cx, BarSize::Width)); }
                rows.push(radius_slider(cx));
                push_spacing(cx, s, &mut rows);
                rows.extend([app_alignment(cx), app_position_slider(cx), opacity_slider(cx)]);
                rows.push(toggle(cx, t!("Bo góc cạnh thanh nổi", "Round corners by the floating bar"),
                    t!("Phủ đen hai góc cửa sổ phóng to.", "Mask two maximized window corners in black."),
                    bar.round_window_corners, "bar", "round_window_corners"));
                rows.push(toggle(cx, t!("Thanh đặc khi cửa sổ phóng to", "Solid behind maximized windows"),
                    t!("Bỏ kính mờ trên thanh khi một cửa sổ phủ kín màn hình đó", "The bar loses its glass while a window fills that display"),
                    bar.solid_maximized, "bar", "solid_maximized"));
                rows
            },
        ),
        group(
            t!("Tự ẩn", "Auto-hide"),
            vec![
                setting(
                    t!("Tự ẩn thanh", "Auto-hide bar"),
                    t!("Xét riêng từng màn hình", "Per display"),
                    segments(
                        cx,
                        t!("Tự ẩn", "Auto-hide"),
                        &[
                            hide_mode(t!("Không", "Off"), AutoHide::Never, "never"),
                            hide_mode(t!("Luôn", "Always"), AutoHide::Always, "always"),
                            hide_mode(t!("Phóng to", "Maximized"), AutoHide::Maximized, "maximized"),
                            hide_mode(t!("Chạm thanh", "Overlap"), AutoHide::Touching, "touching"),
                        ],
                    ),
                ),
                setting(
                    (spec(5).title)(),
                    t!(
                        "Chạm mép 0,3 giây để trượt thanh ra, không cướp chuột của game",
                        "Touch the edge for 0.3 s to reveal the bar without taking game input"
                    ),
                    segments(
                        cx,
                        t!("Toàn màn hình", "Fullscreen"),
                        &[
                            fs_mode(t!("Ẩn", "Hide"), FullscreenBar::Hidden, "hidden"),
                            fs_mode(t!("Chạm mép", "Edge"), FullscreenBar::EdgeTouch, "edge_touch"),
                        ],
                    ),
                ),
            ],
        ),
        {
            let mut mouse_rows = vec![toggle(
                cx,
                t!("Lăn chuột chỉnh âm lượng", "Scroll for volume"),
                t!(
                    "Trên app đang phát, chỉ chỉnh app đó. Ctrl chỉnh độ sáng, Shift đổi 1%.",
                    "Scroll over a playing app for its volume. Ctrl for brightness, Shift for 1% steps."
                ),
                bar.wheel,
                "bar",
                "wheel",
            )];
            if bar.wheel {
                let name = t!("Đảo chiều con lăn", "Reverse the wheel");
                mouse_rows.push(toggle(cx, name, t!("Cuộn lên để giảm âm lượng hoặc độ sáng", "Scroll up to lower volume or brightness"),
                    bar.wheel_reverse, "bar", "wheel_reverse"));
                mouse_rows.push(toggle(cx, t!("Đảo chiều touchpad", "Reverse the touchpad"), "", bar.touchpad_reverse, "bar", "touchpad_reverse"));
            }
            mouse_rows.push(toggle(
                cx,
                t!("Bấm icon mở đúng mục", "Icons open their own page"),
                t!("Wi-Fi, âm thanh, pin và ngày giờ, thay vì mở bảng điều khiển", "Wi-Fi, sound, battery and the clock, instead of the control center"),
                bar.direct_status,
                "bar",
                "direct_status",
            ));
            push_blank_choice(cx, s, t!("Bấm đôi vào chỗ trống", "Double-click empty space"), false, bar.double_click, &mut mouse_rows);
            push_blank_choice(cx, s, (spec(8).title)(), true, bar.middle_click, &mut mouse_rows);
            mouse_rows.push(toggle(
                cx,
                if cx.edge.vertical() { t!("Bấm góc dưới để hiện màn hình nền", "Bottom corner shows desktop") } else { (spec(9).title)() },
                t!("Bấm lần nữa để trả lại cửa sổ", "Press again to restore windows"),
                bar.desktop_corner,
                "bar",
                "desktop_corner",
            ));
            mouse_rows.push(toggle(
                cx,
                t!("Khoá vị trí tiện ích", "Lock widgets in place"),
                t!("Không kéo nhầm tiện ích trên thanh được nữa", "Widgets on the bar can no longer be dragged by accident"),
                bar.locked,
                "bar",
                "locked",
            ));
            group(t!("Chuột trên thanh", "Bar mouse actions"), mouse_rows)
        },
        group("Control Center", vec![
            toggle(cx, t!("Hiện phần trăm trên thanh kéo", "Percentages on sliders"), t!("Âm lượng và độ sáng", "Volume and brightness"),
                bar.slider_numbers, "bar", "slider_numbers"),
            toggle(cx, t!("Chỉnh độ sáng mọi màn hình cùng lúc", "Change brightness on all displays"), t!("Một thanh kéo thay vì mỗi màn hình một thanh", "One slider instead of one per display"),
                bar.one_brightness, "bar", "one_brightness"),
        ]),
    ];

    advanced(s, &mut out, || {
        vec![group(
            t!("Bóng và tốc độ", "Shadow and speed"),
            vec![
                style_slider(cx, false),
                setting(
                    t!("Tốc độ trượt", "Slide speed"),
                    "",
                    segments(
                        cx,
                        t!("Trượt", "Slide"),
                        &[
                            slide_speed(t!("Tức thì", "Instant"), 0),
                            slide_speed(t!("Nhanh", "Fast"), 60),
                            slide_speed(t!("Vừa", "Medium"), 100),
                            slide_speed(t!("Chậm", "Slow"), 150),
                        ],
                    ),
                ),
                setting(
                    t!("Chờ trước khi hiện", "Show delay"),
                    "",
                    segments(
                        cx,
                        t!("Chờ", "Delay"),
                        &[show_delay("0 ms", 0), show_delay("100 ms", 100), show_delay("200 ms", 200), show_delay("500 ms", 500)],
                    ),
                ),
            ],
        )]
    });
    out
}
fn status(cx: &Cx, _s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let bell = toggle(
        cx,
        t!("Chuông thông báo", "Notification bell"),
        t!("Tắt thì thông báo hiện trên pill", "When off, notifications show on the pill"),
        c.pill.notice_icon,
        "pill",
        "notice_icon",
    );
    let status_icons = std::iter::once(bell).chain(
        settings::STATUS_ICONS.into_iter().map(|(id, name)| setting(name, "", onoff(cx, name, c.bar.shows(id), act(Do::StatusIcon(id)))))).collect();
    let mut out = vec![group(t!("Biểu tượng trạng thái", "Status icons"), status_icons)];
    let order = c.bar.status_parts();
    let rows = order.iter().enumerate().map(|(i, &id)| {
        let name = match id {
            "bell" => t!("Chuông thông báo", "Notification bell"),
            "clock" => t!("Ngày và giờ", "Date and time"),
            _ => settings::STATUS_ICONS.into_iter().find(|s| s.0 == id).map_or("", |s| s.1),
        };
        let mut tools = vec![];
        if i > 0 { tools.push(button("↑", act(Do::StatusMove(id, false)))); }
        if i + 1 < order.len() { tools.push(button("↓", act(Do::StatusMove(id, true)))); }
        setting(name, "", row(tools).gap(4.).align(Align::Center))
    });
    out.push(group(t!("Thứ tự trên thanh", "Order on the bar"), rows.collect()));

    let mut rows = Vec::new();
    for (place, list) in [Some(true), Some(false), None].into_iter().zip(cx.app.tray_lists()) {
        for (i, key) in list.iter().enumerate() {
            let pick = |target, by| Action::TrayPlace(key.clone(), target, by);
            let options = segments(cx, key, &[
                (t!("Trên thanh", "On the bar"), place == Some(true), pick(Some(true), 0)),
                (t!("Trong bảng", "In the panel"), place == Some(false), pick(Some(false), 0)),
                (t!("Ẩn", "Hidden"), place.is_none(), pick(None, 0)),
            ]);
            let mut tools = vec![options];
            if i > 0 { tools.push(button("↑", pick(place, -1))); }
            if i + 1 < list.len() { tools.push(button("↓", pick(place, 1))); }
            rows.push(setting(cx.app.tray_name(key), "", row(tools).gap(4.).align(Align::Center)));
        }
    }
    if !rows.is_empty() { out.push(group(t!("Biểu tượng khay", "Tray icons"), rows)); }
    out
}
pub(crate) fn workspace_group(cx: &Cx) -> N {
    let c = &cx.app.config;
    let mut rows = vec![
        toggle(cx, t!("Workspace của Pilune (thử nghiệm)", "Pilune workspaces (experimental)"),
            t!("Pilune ẩn cửa sổ ở không gian khác. Dùng nút bên dưới để hiện lại tất cả.", "Pilune hides windows on other workspaces. Use the button below to show them all."),
            c.dock.workspaces, "dock", "workspaces"),
        setting("Pilune", match cx.app.workspace_rest {
            Some(pilune_core::data::WorkspaceRest::Glazewm) => t!("Đang tạm dừng vì GlazeWM đang chạy.", "Paused while GlazeWM is running."),
            Some(pilune_core::data::WorkspaceRest::Broken) => t!("Không thể quản lý cửa sổ an toàn.", "Window management is unavailable."),
            None => t!("Nhấp để chuyển, nhấp phải để gửi cửa sổ.", "Click to switch, right-click to send a window."),
        }, button(t!("Hiện tất cả cửa sổ đã ẩn", "Show all hidden windows"), Action::ShowAllWindows)),
    ];
    if c.dock.workspaces {
        let layout = t!("Bố cục không gian làm việc", "Layout of workspaces");
        let choice = |label, key, value, selected| (label, selected == value, put("dock", key, Value::Bool(value)));
        rows.push(setting(layout, t!("Mỗi ứng dụng chờ ở mép màn hình.", "Waiting apps appear at the screen edge."), segments(cx, layout, &[
            choice(t!("Tắt", "Off"), "stage", false, c.dock.stage),
            choice(t!("Stage (thử nghiệm)", "Stage (experimental)"), "stage", true, c.dock.stage),
        ])));
        if c.dock.stage {
            let side = t!("Vị trí thẻ", "Card position");
            rows.push(setting(side, t!("Thẻ tránh mép có thanh.", "Cards move to avoid the bar."), segments(cx, side, &[
                choice(t!("Trái", "Left"), "stage_right", false, c.dock.stage_right),
                choice(t!("Phải", "Right"), "stage_right", true, c.dock.stage_right),
            ])));
            rows.push(toggle(cx, t!("Nhấp vào vùng trống trên màn hình nền", "Click empty desktop"),
                t!("Đưa mọi ứng dụng trên màn hình này vào cột thẻ.", "Send all apps on this display to the column."),
                c.dock.stage_desktop, "dock", "stage_desktop"));
        }
    }
    group(t!("Không gian làm việc", "Workspaces"), rows)
}

fn apps(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let zoom = |name, v: Magnify, key| (name, c.dock.magnify == v, choose("dock", "magnify", key));
    let app_row = |id: &str, action_label: &str, action: Action| {
        let img = match cx.app.app_icon(id) {
            Some(p) => pic(p, 20.0, 20.0),
            None => blank(Len::Px(20.0), 20.0),
        };
        line(vec![img, words(&cx.app.app_display_name(id), ""), button(action_label, action)]).h(Len::Px(46.0))
    };
    let mut out = vec![group("", vec![size_slider(cx, BarSize::Icon), spacing_slider(cx)])];
    out.push(workspace_group(cx));
    let mut import = vec![setting("GlazeWM",
        t!("Chỉ đọc cấu hình khi xem trước. Bỏ qua lệnh shell.", "Reads settings on preview only. Shell commands are skipped."),
        button(t!("Xem trước", "Preview"), act(Do::PreviewGlaze)))];
    if let Some(result) = &s.glaze {
        if let Some(plan) = result {
            for (section, key, value) in &plan.puts {
                let value = match value {
                    Value::Text(t) => t.clone(),
                    Value::List(list) => list.join(", "),
                    Value::Int(i) => i.to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Number(n) => n.to_string(),
                };
                import.push(note(format!("{section}.{key} = {value}")));
            }
            import.push(setting(&tf!("Bỏ qua {} mục", "Skipped {} entries" | "Skipped {} entry" if plan.skipped.len() == 1, plan.skipped.len()), "",
                button(t!("Áp dụng", "Apply"), act(Do::FinishGlaze(true)))));
        } else {
            import.push(note(t!("Không đọc được cấu hình GlazeWM.", "Could not read GlazeWM settings.")));
        }
        import.push(line(vec![button(t!("Hủy", "Cancel"), act(Do::FinishGlaze(false)))]));
    }
    out.push(group("GlazeWM", import));
    if c.dock.workspaces {
        use pilune_core::config::WorkspaceKeys;
        let key = |label, value, name| (label, c.dock.workspace_keys == value, choose("dock", "workspace_keys", name));
        let keys = t!("Phím chuyển không gian (1–9)", "Workspace shortcuts (1–9)");
        out.push(group(t!("Xếp cửa sổ (thử nghiệm)", "Tiling (experimental)"), vec![
            toggle(cx, t!("Tự động xếp cửa sổ", "Tile windows automatically"),
                t!("Xếp thủ công sẽ tạm dừng xếp tự động.", "Manual layouts pause automatic tiling."),
                c.tiling.enabled, "tiling", "enabled"),
            setting(keys, t!("Thêm Shift để gửi cửa sổ.", "Add Shift to send a window."), segments(cx, keys, &[
                key(t!("Tắt", "Off"), WorkspaceKeys::Off, "off"), key("Alt", WorkspaceKeys::Alt, "alt"),
                key("Ctrl+Alt", WorkspaceKeys::CtrlAlt, "ctrl_alt"),
            ])),
            toggle(cx, t!("Alt+Tab trong không gian hiện tại", "Alt+Tab on the current workspace"), "",
                c.start.alt_tab_this_workspace, "start", "alt_tab_this_workspace"),
        ]));
    }

    out.push(group(
        t!("Hàng app trên thanh", "Bar apps"),
        vec![
            setting(
                (spec(16).title)(),
                "",
                segments(
                    cx,
                    t!("Phóng to", "Maximized"),
                    &[
                        zoom(t!("Lớn", "Large"), Magnify::Large, "large"),
                        zoom(t!("Vừa", "Medium"), Magnify::Medium, "medium"),
                        zoom(t!("Chỉ icon này", "Only this icon"), Magnify::Single, "single"),
                        zoom(t!("Tắt", "Off"), Magnify::Off, "off"),
                    ],
                ),
            ),
            if cx.edge.vertical() {
                note(t!("Tên ứng dụng chỉ hiện trên thanh ngang.", "App names are only shown on horizontal bars."))
            } else {
                toggle(cx, (spec(17).title)(), t!("Tự ẩn tên khi thiếu chỗ", "Hide labels if space is tight"), c.dock.labels, "dock", "labels")
            },
            toggle(cx, t!("Hiện hồ sơ trình duyệt trên biểu tượng", "Show browser profiles on icons"), "", c.dock.browser_profiles, "dock", "browser_profiles"),
            toggle(cx, (spec(18).title)(), t!("Mỗi cửa sổ một icon", "One icon per window"), c.dock.split_windows, "dock", "split_windows"),
            toggle(
                cx,
                t!("Xem trước cửa sổ", "Window previews"),
                t!("Dừng chuột trên app đang mở", "Hover over a running app"),
                c.dock.previews,
                "dock",
                "previews",
            ),
            toggle(cx, t!("Xem cả cửa sổ", "Show the whole window"), t!("Dừng chuột trên ảnh xem trước để thấy cửa sổ đúng chỗ của nó", "Rest on a preview to see the window in its own place"),
                c.dock.peek, "dock", "peek"),
            setting(
                t!("Bấm app có nhiều cửa sổ", "Click an app with several windows"),
                t!("App có một cửa sổ luôn thu nhỏ hoặc mở lại khi bấm", "An app with one window always minimizes or restores"),
                segments(
                    cx,
                    t!("Bấm app có nhiều cửa sổ", "Click an app with several windows"),
                    &[
                        (t!("Xem trước", "Previews"), !c.dock.click_minimizes, put("dock", "click_minimizes", Value::Bool(false))),
                        (t!("Thu nhỏ", "Minimize"), c.dock.click_minimizes, put("dock", "click_minimizes", Value::Bool(true))),
                    ],
                ),
            ),
            setting(
                (spec(20).title)(),
                t!("Đóng cửa sổ dùng gần nhất nếu có nhiều", "Close the last active window"),
                segments(
                    cx,
                    t!("Bấm giữa", "Middle-click"),
                    &[
                        (t!("Mở thêm", "New"), !c.dock.middle_click_closes, put("dock", "middle_click_closes", Value::Bool(false))),
                        (t!("Đóng", "Close"), c.dock.middle_click_closes, put("dock", "middle_click_closes", Value::Bool(true))),
                    ],
                ),
            ),
        ],
    ));

    out.insert(
        0,
        note(t!("Để ghim hoặc bỏ ghim, bấm phải vào biểu tượng ứng dụng trên thanh.", "Right-click an app on the bar to pin or unpin it."))
            .pad(4., 0., 4., 14.),
    );
    let mut folders = vec![setting(
        t!("Thư mục", "Folder"), "",
        button(t!("Thêm thư mục", "Add folder"), Action::PickBarFolder),
    )];
    for (i, path) in c.apps.folders.iter().enumerate() {
        folders.push(line(vec![
            super::bar::folder_icon(cx, path, 20.),
            words(pilune_core::folders::name(path), path),
            button(t!("Bỏ ghim", "Unpin"), Action::UnpinFolder(i)),
        ]).h(Len::Px(54.)));
    }
    out.push(group(t!("Thư mục đã ghim", "Pinned folders"), folders));
    if !c.apps.groups.is_empty() {
        for (idx, g) in c.apps.groups.iter().enumerate() {
            let heading = if g.name.trim().is_empty() { tf!("Nhóm {}", "Group {}", idx + 1) } else { tf!("Nhóm: {}", "Group: {}", g.name) };
            let mut rows: Vec<N> = g
                .apps
                .iter()
                .map(|id| {
                    let img = match cx.app.app_icon(id) {
                        Some(p) => pic(p, 20.0, 20.0),
                        None => blank(Len::Px(20.0), 20.0),
                    };
                    let sub = if cx.app.is_app_present(id) { "" } else { t!("Đã gỡ cài đặt", "Uninstalled") };
                    line(vec![img, words(&cx.app.app_display_name(id), sub), button(t!("Bỏ ra", "Remove"), Action::GroupRemoveApp(idx, id.clone()))])
                        .h(Len::Px(if sub.is_empty() { 46.0 } else { 54.0 }))
                })
                .collect();
            rows.push(setting(
                t!("Tách nhóm", "Ungroup"),
                t!("Đưa các app trở lại hàng chính", "Return apps to main row"),
                button(t!("Tách nhóm", "Ungroup"), Action::GroupUngroup(idx)),
            ));
            out.push(group(&heading, rows));
        }
    }
    if !c.apps.hidden.is_empty() {
        let rows = c.apps.hidden.iter().map(|id| app_row(id, t!("Hiện lại", "Restore"), Action::AppHide(id.clone(), false))).collect();
        out.push(group((spec(22).title)(), rows));
    }
    if !c.apps.icons.is_empty() {
        advanced(s, &mut out, || {
            let mut out = Vec::new();
            let rows = c.apps.icons.keys().map(|id| app_row(id, t!("Về icon gốc", "Reset icon"), Action::AppResetIcon(id.clone()))).collect();
            out.push(group((spec(23).title)(), rows));
            out
        });
    }
    out
}
/// What counts as time at the PC.
fn screen_time_group(cx: &Cx) -> N {
    use pilune_core::widget::machine::limits;
    let c = &cx.app.config;
    let mut rows = vec![toggle(
            cx,
            t!("Đếm thời gian dùng máy", "Track PC use"),
            t!("Chỉ lưu tên app và số phút trên máy này", "Save only app names and minutes locally"),
            c.screen_time.enabled,
            "screen_time",
            "enabled",
        )];
    if c.screen_time.enabled {
        let saved = &cx.app.saved.widgets.machine;
        let names: std::collections::BTreeSet<_> = saved.limits.keys()
            .chain(saved.usage.iter().flat_map(|d| d.apps.iter().map(|a| &a.0))).collect();
        for name in names {
            let (value, controls) = limits::controls(cx.app, name);
            let buttons = row(controls.into_iter().map(|b| button(&b.label, b.action)).collect::<Vec<_>>()).gap(4.);
            rows.push(setting(name, &format!("{} · {value}", limits::label()), buttons));
        }
    }
    group("", rows)
}

/// What counts as time spent coding.
fn coding_rows(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let mut rows = vec![toggle(
        cx,
        t!("Đếm thời gian code", "Track coding time"),
        t!("Chỉ tính app viết code và app bạn thêm", "Count editors and apps you add"),
        c.coding_time.enabled,
        "coding_time",
        "enabled",
    )];
    rows.extend(plain_list(
        cx,
        s,
        &c.coding_time.apps,
        "coding_time",
        "apps",
        (spec(82).title)(),
        t!("Tên app, ví dụ Figma", "App name, e.g. Figma"),
    ));
    rows
}

fn focus(cx: &Cx, s: &Settings) -> Vec<N> {
    let mut out = modes::groups(cx, s);
    out.extend([focus_rules(cx, s), screen_time_group(cx)]);
    advanced(s, &mut out, || vec![group(t!("Thời gian", "Time"), coding_rows(cx, s))]);
    out
}

/// Trang Hình nền: chọn màn hình nhận ảnh ở trên, kho ảnh ở dưới.
fn walls(cx: &Cx, s: &Settings) -> Vec<N> {
    let target = segments(cx, "wall-target", &[
        (t!("Màn hình nền", "Desktop"), !s.wall_start, act(Do::StartWalls(false))),
        (t!("Nền Start", "Start background"), s.wall_start, act(Do::StartWalls(true))),
    ]);
    vec![row([target]).center(), wall_screens(cx, s), wall_store(cx, s)]
}

/// Các màn hình xếp đúng như ngoài bàn. Bấm vào màn hình nào thì ảnh chọn bên dưới chỉ đặt cho màn hình đó.
fn wall_screens(cx: &Cx, s: &Settings) -> N {
    let monitors = &cx.app.monitors;
    let many = monitors.len() > 1;
    let on = s.wall_on.filter(|&i| many && i < monitors.len());
    let left = monitors.iter().map(|m| m.rect.x).min().unwrap_or(0);
    let top = monitors.iter().map(|m| m.rect.y).min().unwrap_or(0);
    let width = (monitors.iter().map(|m| m.rect.x + m.rect.w).max().unwrap_or(1) - left).max(1) as f32;
    let height = (monitors.iter().map(|m| m.rect.y + m.rect.h).max().unwrap_or(1) - top).max(1) as f32;
    let k = (150.0 / height).min((full_w() - 30.0) / width);
    let screens: Vec<N> = monitors.iter().enumerate().map(|(i, m)| {
        let r = m.rect;
        let (w, h) = ((r.w as f32 * k - 10.0).max(28.0), (r.h as f32 * k - 10.0).max(28.0));
        let picture = match cx.app.themes.get(i).and_then(|t| t.thumb.as_ref()) {
            Some(p) => pic(p, w, h).radius(10.0),
            None => blank(Len::Px(w), h).bg(CHIP).radius(10.0),
        };
        let mut layers = vec![picture];
        if many {
            let number = row([text((i + 1).to_string(), 13.0, 600).color(WHITE)]).center().size(24.0, 24.0).bg(BLACK.alpha(0.55)).radius(12.0);
            layers.push(row([number]).pad(6.0, 6.0, 0.0, 0.0));
        }
        let ring = if !s.wall_start && many && on.is_none_or(|o| o == i) { cx.theme().accent } else { WHITE.alpha(0.0) };
        let mut tile = row([stack(layers).size(w, h).radius(10.0)]).center().size(w + 6.0, h + 6.0).bg(ring).radius(13.0);
        if s.wall_start {
            let label = tf!("Chọn màn hình {}", "Select display {}", i + 1);
            tile = tile.button(&label, act(Do::StartWall(pilune_core::msg::StartWall::Display(i)))).tip(&label);
        } else if many {
            let next = if on == Some(i) { None } else { Some(i) };
            tile = tile.button(tf!("Chọn màn hình {}", "Select display {}", i + 1), act(Do::WallOn(next)));
        }
        row([tile]).pad((r.x - left) as f32 * k + 2.0, (r.y - top) as f32 * k + 2.0, 0.0, 0.0)
    }).collect();
    if s.wall_start {
        let mut actions = Vec::new();
        if let Some(image) = &cx.app.start_background {
            actions.push(pic(image, 72., 40.).radius(8.)
                .key(Key::at("start-background-preview", &cx.app.config.start.background), Motion::Slide)
                .tip(t!("Nền Start", "Start background")));
        }
        actions.push(button(t!("Chọn file", "Choose file"), Action::PickStartBackground));
        actions.push(button(t!("Xóa", "Remove"), act(Do::ClearStartWall)));
        let hint = if cx.app.start_wall_pending.is_some() {
            t!("Đang tải", "Loading").to_owned()
        } else {
            format!("{} · {}", t!("Màn hình", "Displays"), t!("Kho hình nền", "Wallpaper gallery"))
        };
        return group("", vec![
            row([stack(screens).size(width * k, height * k)]).center().size(full_w(), height * k + 16.),
            setting(t!("Nền Start", "Start background"), &hint, row(actions).gap(8.)),
        ]);
    }
    let name = match on {
        Some(i) => tf!("Đổi cho màn hình {}", "Changing display {}", i + 1),
        None if many => t!("Đổi cho mọi màn hình", "Changing all displays").into(),
        None => t!("Ảnh trên máy", "Your own picture").into(),
    };
    let sub = if many {
        t!("Bấm vào một màn hình để đổi riêng, bấm lại để chọn tất cả", "Click a display to change only it, click again for all")
    } else {
        t!("Chọn một ảnh, hoặc lấy từ kho bên dưới", "Choose a file, or pick from the gallery below")
    };
    group("", vec![
        row([stack(screens).size(width * k, height * k)]).center().size(full_w(), height * k + 16.0),
        setting(&name, sub, row([
            button(t!("Trả ảnh cũ", "Restore"), wall(Action::WallUndo)),
            button(t!("Chọn file", "Choose file"), wall(Action::WallPick)),
        ]).gap(8.0)),
    ])
}

fn wall(what: Action) -> Action {
    act(Do::Wall(Box::new(what)))
}

/// Kho ảnh, bốn nhóm giống thẻ hình nền trên thanh.
fn wall_store(cx: &Cx, s: &Settings) -> N {
    const GAP: f32 = 12.0;
    let cell: f32 = (full_w() - 30.0 - 2.0 * GAP) / 3.0;
    let tab = |name, tab| (name, s.wall == tab, act(Do::WallTab(tab)));
    let tabs = segments(
        cx,
        "wall-tab",
        &[
            tab(t!("Tranh", "Art"), WallTab::Art),
            tab(t!("Phong cảnh", "Nature"), WallTab::Nature),
            tab(t!("Tối giản", "Minimal"), WallTab::Minimal),
            tab(t!("Của tôi", "Mine"), WallTab::Mine),
        ],
    );
    let mut kids = vec![];
    let data = cx.app.coding.walls.as_ref().filter(|w| w.ask == s.wall_ask());
    let list = data.map_or(&[][..], |w| w.list.as_slice());
    let message = match data.map_or(WallsState::Loading, |w| w.state) {
        WallsState::Offline => Some(t!("Kiểm tra mạng hoặc chọn ảnh trên máy.", "Check your connection or choose a local picture.")),
        WallsState::Empty => Some(t!("Chưa có ảnh. Chọn thư mục khác bên dưới.", "No pictures here. Choose another folder below.")),
        _ => None,
    };
    if let Some(m) = message {
        kids.push(row([text(m, 13.0, 500).color(MUTED)]).center().size(full_w() - 30.0, 120.0));
    } else {
        // Màn hình đang chọn dùng ảnh nào thì ảnh đó có vòng màu nhấn.
        let current = data.and_then(|w| w.current.get(s.wall_on.unwrap_or(0))?.as_deref());
        let busy = data.and_then(|w| w.busy.as_deref());
        let cells: Vec<N> = if list.is_empty() {
            kids.push(note(t!("Đang tải ảnh… Bạn cũng có thể chọn ảnh trên máy.", "Loading pictures… You can also choose a local file.")));
            (0..6).map(|_| library::wall_placeholder(cell)).collect()
        } else {
            list.iter()
                .map(|w| {
                    let id = Some(w.id.as_str());
                    if s.wall_start {
                        let source = pilune_core::msg::StartWall::Gallery(w.id.clone());
                        let pending = cx.app.start_wall_pending.as_ref() == Some(&source);
                        library::wall_cell(cx, w, false, pending, cell, act(Do::StartWall(source)))
                    } else {
                        library::wall_cell(cx, w, current == id, busy == id, cell, wall(Action::WallSet(w.id.clone())))
                    }
                })
                .collect()
        };
        kids.push(col(cells.chunks(3).map(|r| row(r.to_vec()).gap(GAP).align(Align::Start)).collect::<Vec<_>>()).gap(GAP));
    }
    let mut out = vec![row([tabs]).pad(15.0, 9.0, 15.0, 12.0), col(kids).gap(GAP).pad(15.0, 0.0, 15.0, 10.0)];
    match s.wall {
        WallTab::Mine => out.push(folder_row(
            t!("Thư mục ảnh của tôi", "My pictures folder"),
            &cx.app.config.wallpaper.folder,
            t!("Thư mục Ảnh của Windows", "Windows Pictures"),
            "wallpaper",
        )),
        tab if s.wall_start => out.push(note(library::wall_source(cx, tab))),
        tab => out.push(setting(library::wall_source(cx, tab).as_str(), "", button(t!("Đổi ngẫu nhiên", "Shuffle"), wall(Action::WallRandom)))),
    }
    group((spec(71).title)(), out)
}

/// Hai dáng của thanh, mỗi dáng là một màn hình thu nhỏ có thanh nằm đúng mép đang chọn. Bấm vào hình để chọn.
fn shapes(cx: &Cx) -> N {
    const SIDE: f32 = 15.0;
    let wide: f32 = (full_w() - 2.0 * SIDE - 12.0) * 0.5;
    let tile = |name: &str, sub: &str, value: BarShape, key: &str| {
        let on = cx.app.config.pill.shape == value;
        let ring = if on { cx.theme().accent } else { WHITE.alpha(0.0) };
        let screen = row([tiny_screen(cx, value, wide - 6.0)]).pad(3.0, 3.0, 3.0, 3.0).bg(ring).radius(13.0);
        let name_color = if on { WHITE } else { MUTED };
        let words = col([
            row([text(name, 13.5, 600).color(name_color)]).justify(Align::Center).w(Len::Px(wide)),
            row([text(sub, 12.0, 500).color(MUTED)]).justify(Align::Center).w(Len::Px(wide)),
        ])
        .gap(1.0);
        col([screen, words]).gap(6.0).w(Len::Px(wide)).radius(13.0).button(tf!("Dáng {name}", "{name} shape"), choose("pill", "shape", key))
    };
    let tiles = row([
        tile(t!("Nổi", "Floating"), t!("Tách khỏi mép màn hình", "Float away from edge"), BarShape::Floating, "floating"),
        tile("Notch", t!("Dính liền mép như MacBook", "Attach like a MacBook"), BarShape::Notch, "notch"),
    ]);
    col([setting((spec(36).title)(), "", row([])), tiles.gap(12.0).pad(SIDE, 0.0, SIDE, 10.0)])
}

fn tiny_screen(cx: &Cx, shape: BarShape, w: f32) -> N {
    const H: f32 = 86.0;
    const PILL: f32 = 62.0;
    let theme = cx.theme();
    let (below, apart, pill_cx) = (cx.below(), cx.apart(), cx.for_pill());
    let align = |below: bool| if below { Align::End } else { Align::Start };
    let edge = align(pill_cx.below());
    use pilune_core::config::PillAlignment;
    let horizontal = match cx.app.config.pill.alignment {
        PillAlignment::Left => Align::Start,
        PillAlignment::Center => Align::Center,
        PillAlignment::Right => Align::End,
    };
    let pill_at = |n: N, gap| row([n]).size(w, H).justify(horizontal).align(edge).pad(gap, 0., gap, 0.);
    let place_at = |n: N, below: bool| row([n]).size(w, H).justify(Align::Center).align(align(below));
    let place = |n: N| place_at(n, below);
    let blank = |w: f32, h: f32| Node::new(Kind::Space).size(w, h);
    let wall = match &theme.backdrop {
        Some(p) => Fill::Pic(p.clone()),
        None => Fill::Down(vec![(0.0, theme.top), (H, theme.deep)]),
    };
    let dots = |n: usize| row((0..n).map(|_| blank(5.0, 5.0).bg(WHITE.alpha(0.8)).radius(2.5)).collect::<Vec<_>>()).gap(4.0);
    let label = || blank(28.0, 3.0).bg(WHITE.alpha(0.8)).radius(1.5);
    let mut layers = vec![blank(w, H).fill(wall)];
    if cx.edge.vertical() {
        let floating = shape == BarShape::Floating;
        let side = col((0..7).map(|_| blank(5., 5.).bg(WHITE).color(WHITE).radius(2.5)).collect::<Vec<_>>())
            .gap(5.).center().size(14., if floating { H - 10. } else { H }).bg(theme.deep).radius(if floating { 7. } else { 0. });
        let inset = if floating { 5. } else { 0. };
        layers.push(row([side]).size(w, H).align(Align::Center).justify(if cx.edge == Edge::Left { Align::Start } else { Align::End })
            .pad(inset, 0., inset, 0.));
        layers.push(pill_at(row([label()]).size(PILL, 13.).center().bg(BLACK).radius(6.), 20.));
    } else if shape == BarShape::Floating {
        let island = |w: f32, n: usize| row([dots(n)]).size(w, 13.0).center().fill(Fill::Fade(vec![(0.0, theme.top), (1.0, theme.deep)])).radius(6.5);
        let pill = row([label()]).size(PILL, 13.0).center().bg(theme.deep).radius(6.5);
        if apart {
            layers.push(place(row([island(38.0, 3), island(54.0, 5)]).gap(6.0).pad(0.0, 7.0, 0.0, 7.0)));
            layers.push(pill_at(row([pill]).pad(0.0, 7.0, 0.0, 7.0), 7.));
        } else {
            let (a, b) = (island(38., 3), island(54., 5));
            let line = match cx.app.config.pill.alignment {
                PillAlignment::Left => row([pill, a, b]).pad(7., 7., 0., 7.),
                PillAlignment::Center => row([a, pill, b]).pad(16., 7., 0., 7.),
                PillAlignment::Right => row([a, b, pill]).pad(0., 7., 7., 7.),
            };
            layers.push(pill_at(line.gap(6.), 0.));
        }
    } else {
        let strip = match &theme.strip {
            Some(p) => Fill::Pic(p[usize::from(below)].clone()),
            None => Fill::Color(BLACK.alpha(0.55)),
        };
        let ends = row([row([dots(3)]).pad(10.0, 0.0, 0.0, 0.0), space(), row([dots(5)]).pad(0.0, 0.0, 10.0, 0.0)]);
        layers.push(place(ends.size(w, 13.0).fill(strip)));
        let body = blank(PILL, 16.0).bg(BLACK).radius(6.0);
        let cap = row([blank(PILL, 6.0).bg(BLACK)]).size(PILL, 16.0).align(edge);
        let (left, right) = super::shoulders(&pill_cx);
        let tab = stack([body, cap, row([label()]).size(PILL, 16.0).center()]);
        layers.push(pill_at(row([left.size(4.0, 4.0), tab, right.size(4.0, 4.0)]).align(edge), if apart { 6. } else { 38. }));
    }
    stack(layers).size(w, H).radius(10.0)
}

// ---- Pill ----

const PREVIEW_W: f32 = 289.0;
const PILL_COL_GAP: f32 = 20.0;
const SPARE_W: f32 = SIZE.0 - SIDE_W - 2.0 * PAD - PREVIEW_W - PILL_COL_GAP;
const PREVIEW_SCALE: f32 = PREVIEW_W / super::panel::PANEL_W;
const PREVIEW_TILE_RAD: f32 = 17.0 * PREVIEW_SCALE;
/// Nửa đường qua khe giữa pill giả lập và cột kho để kéo trong kho không tự nhảy vào pill.
const PREVIEW_AWAY: f32 = 22.0;
const SPARE_GAP: f32 = 8.0;
// Leave the thumb and its hit area outside both columns of draggable cards.
const SPARE_SCROLL_GUTTER: f32 = 10.0;
const SPARE_CELL: (f32, f32) = ((SPARE_W - SPARE_GAP - SPARE_SCROLL_GUTTER) * 0.5, 36.0);
const SPARE_HEAD_H: f32 = 26.0;
const ABOUT_TILE_H: f32 = 52.0;

/// Câu nói khi nào một ô đang chưa có dữ liệu sẽ tự hiện trong pill.
fn tile_when(id: WidgetId) -> &'static str {
    match id {
        "music" => t!("tự hiện khi có nhạc đang phát", "appears during playback"),
        "weather" => t!("tự hiện khi đã chọn nơi xem ở trang Lịch và thời tiết", "appears after setting a location in Calendar and weather"),
        "agent" => t!("tự hiện khi có công cụ báo trạng thái agent", "appears when tools report agent status"),
        "project" => t!("tự hiện khi thấy repo bạn đang làm", "appears for active repos"),
        "quota" => t!("tự hiện khi đọc được hạn mức", "appears when usage is available"),
        "dev_ports" => t!("tự hiện khi có server đang chạy trên máy", "appears for local servers"),
        "clipboard" => t!("tự hiện khi bạn vừa chép gì đó", "appears after copying"),
        "shelf" => t!("tự hiện khi có file trên kệ", "appears for files on the shelf"),
        "file_sort" => t!("tự hiện khi có file chờ xếp", "appears for files to sort"),
        "layouts" => t!("tự hiện khi mở từ hai cửa sổ", "appears with two or more windows"),
        "coding_time" => t!("tự hiện khi tuần này có viết code", "appears after coding this week"),
        "server" => t!("tự hiện khi có địa chỉ đang theo dõi", "appears for monitored addresses"),
        "timer" | "focus" => t!("nhường chỗ cho đồng hồ đang chạy", "yields to the active timer"),
        _ => t!("chưa có gì để hiện", "nothing to show yet"),
    }
}

/// Ô mờ cho mục đang chưa có gì để hiện trong pill giả lập (vẽ ở cỡ bảng thật rồi mới thu nhỏ).
fn empty_preview_tile(cx: &Cx, id: WidgetId) -> N {
    let lb = row([
        cluster_icon(cx, id, 15.0),
        ellipsis(cx.app.cluster_name(id), 14.0, 600).color(MUTED),
    ])
    .gap(7.0)
    .h(Len::Px(17.5));
    let hint_style = TextStyle { lines: 2, line: 1.15, ..TextStyle::new(12.0, 500) };
    let hint = Node::new(Kind::Text(tile_when(id).into(), hint_style)).color(MUTED);
    col([lb, hint])
        .h(Len::Px(super::panel::TILE_H))
        .pad(14.0, 9.0, 14.0, 7.0)
        .gap(3.0)
        .bg(WHITE.alpha(0.05))
        .radius(17.0)
        .opacity(0.72)
}

/// Một ô bên trong pill giả lập: không bấm như thật, bấm để chọn, kéo để đổi chỗ hoặc bỏ.
fn preview_tile(cx: &Cx, s: &Settings, id: WidgetId, full: bool) -> N {
    let name = cx.app.cluster_name(id);
    let accent = cx.theme().accent;
    let picked = s.picked == Some(id);
    let carried = cx.app.tile_sorting.as_ref().is_some_and(|x| x.id == id);
    let raw = if super::panel::tile_span(cx, id).is_some() {
        super::panel::tile_body(cx, id, full)
    } else {
        empty_preview_tile(cx, id)
    };
    // Khử hết cử chỉ và khoá bên trong trước khi bọc khoá riêng của ô, tránh trùng khoá trong cửa sổ Cài đặt.
    let mut inner = raw.inert().shrink(PREVIEW_SCALE).w(Len::Fill(1.0));
    let card = if carried {
        let tint = Node::new(Kind::Space)
            .w(Len::Fill(1.0))
            .h(Len::Fill(1.0))
            .bg(accent.alpha(0.16))
            .radius(PREVIEW_TILE_RAD);
        let border = shape(
            Shape::Edge { width: 1.5, value: 1.0, color: accent },
            Len::Fill(1.0),
            Len::Fill(1.0),
        )
        .radius(PREVIEW_TILE_RAD);
        stack([tint, inner.opacity(0.35), border]).radius(PREVIEW_TILE_RAD)
    } else if picked {
        let border = shape(
            Shape::Edge { width: 1.5, value: 1.0, color: accent },
            Len::Fill(1.0),
            Len::Fill(1.0),
        )
        .radius(PREVIEW_TILE_RAD);
        stack([inner, border]).radius(PREVIEW_TILE_RAD)
    } else {
        if inner.radius <= 0.0 {
            inner = inner.radius(PREVIEW_TILE_RAD);
        }
        inner
    };
    card.hover(WHITE.alpha(0.08))
        .button(name, act(Do::Pick(if picked { None } else { Some(id) })))
        .tip(name)
        .sort_in(super::panel::TILES, settings::code(id), Some(|id, step| act(Do::TileSort { id, step })))
        .sort_away(PREVIEW_AWAY)
        .key(Key::at("tile", id), Motion::Slide)
}

/// Cột trái: pill thật thu còn 0,66 lần, đầu pill đứng yên, các ô cuộn bên trong như bảng thật.
fn pill_preview(cx: &Cx, s: &Settings, col_h: f32) -> N {
    let pill_cx = cx.for_pill();
    let ids = cx.app.tiles();
    let header_h = super::panel::home_header_h(cx) * PREVIEW_SCALE;
    let header = super::panel::home_header(&pill_cx)
        .inert()
        .shrink(PREVIEW_SCALE)
        .key(Key::of("pill-preview-head"), Motion::Slide);
    let grid = if cx.app.extra_page().is_some_and(|p| p.id == "lyrics") {
        col([row([text(t!("Lời bài hát", "Lyrics"), 13.0, 500).color(MUTED)]).center().h(Len::Px(72.0))])
    } else if let Some(app_id) = cx.app.extra_page().and_then(|p| p.app()) {
        col([super::drawer::app_page_preview(cx, app_id)]).center().pad(12.0, 0.0, 12.0, 0.0)
    } else if ids.is_empty() {
        let empty = stack([
            row([text(t!("Kéo một mục vào đây", "Drop an item here"), 12.5, 500).color(MUTED)])
                .w(Len::Fill(1.0))
                .h(Len::Px(72.0))
                .center()
                .bg(WHITE.alpha(0.05))
                .radius(PREVIEW_TILE_RAD),
            shape(
                Shape::Edge { width: 1.0, value: 1.0, color: WHITE.alpha(0.16) },
                Len::Fill(1.0),
                Len::Fill(1.0),
            )
            .radius(PREVIEW_TILE_RAD),
        ])
        .h(Len::Px(72.0))
        .radius(PREVIEW_TILE_RAD)
        .sort_in(super::panel::TILES, 0, None);
        col([empty])
    } else {
        let items = ids.iter().map(|&id| {
            let full = super::panel::tile_span(&pill_cx, id).unwrap_or(matches!(id, "music" | "weather" | "agent"));
            (id, full)
        });
        super::panel::pack_tiles(items, 10.0 * PREVIEW_SCALE, |id, full| preview_tile(&pill_cx, s, id, full))
    };
    let pad_x = 18.0 * PREVIEW_SCALE;
    let pad_b = 14.0 * PREVIEW_SCALE;
    let mut body = grid
        .pad(pad_x, 0.0, pad_x, pad_b)
        .w(Len::Px(PREVIEW_W))
        .max_h((col_h - header_h).max(0.0))
        .scroll()
        .key(Key::of("pill-preview-scroll"), Motion::Slide);
    if let Some((id, turn)) = s.pill_reveal.filter(|(id, _)| ids.contains(id)) {
        body = body.reveal(Key::at("tile", id), turn, false);
    }
    let content = col([header, body]).w(Len::Px(PREVIEW_W));
    let shell = super::panel::panel_shell(&pill_cx, content, PREVIEW_W, col_h, PREVIEW_SCALE, true);
    col([shell]).w(Len::Px(PREVIEW_W)).h(Len::Px(col_h))
}

/// Một ô mục trong cột kho bên phải: kéo vào pill để đặt đúng chỗ, bấm để thêm vào cuối.
fn spare_cell(cx: &Cx, id: WidgetId) -> N {
    let name = cx.app.cluster_name(id);
    let label = tf!("Thêm {name} vào pill", "Add {name} to pill");
    row([
        cluster_icon(cx, id, 17.0),
        ellipsis(name, 13.0, 600).grow(),
        icon("f-add", 12.0).color(MUTED),
    ])
    .gap(8.0)
    .align(Align::Center)
    .size(SPARE_CELL.0, SPARE_CELL.1)
    .pad(11.0, 0.0, 10.0, 0.0)
    .radius(11.0)
    .bg(WHITE.alpha(0.05))
    .hover(HOVER)
    .button(label.clone(), act(Do::Tile(id, true)))
    .tip(label)
    .sort_in(super::panel::TILES, settings::code(id), Some(|id, step| act(Do::TileSort { id, step })))
    .sort_source()
    .sort_away(PREVIEW_AWAY)
}

fn app_spare_cell(cx: &Cx, id: &str, name: &str) -> N {
    let label = tf!("Thêm {name} vào pill", "Add {name} to pill");
    let code = settings::code(id);
    row([
        cx.app_pic(cx.app.apps.iter().find(|a| a.id == id).unwrap_or(&pilune_core::data::AppEntry {
            id: id.to_string(),
            name: name.to_string(),
            icon: None,
            windows: vec![],
        }), 17.0)
        .unwrap_or_else(|| icon("f-apps", 17.0)),
        ellipsis(name, 13.0, 600).grow(),
        icon("f-add", 12.0).color(MUTED),
    ])
    .gap(8.0)
    .align(Align::Center)
    .size(SPARE_CELL.0, SPARE_CELL.1)
    .pad(11.0, 0.0, 10.0, 0.0)
    .radius(11.0)
    .bg(WHITE.alpha(0.05))
    .hover(HOVER)
    .button(label.clone(), act(Do::AddAppPage(id.to_string())))
    .tip(label)
    .sort_in(
        super::panel::TILES,
        code,
        Some(Action::AppPageSort),
    )
    .sort_source()
    .sort_away(PREVIEW_AWAY)
}

fn pill_app_spare(cx: &Cx, col_h: f32) -> N {
    let skip = cx.app.drawer.skip_windows();
    let mut rows = vec![];
    let mut items = cx
        .app
        .apps
        .iter()
        .filter(|a| a.windows.iter().any(|w| !skip.contains(&w.id)))
        .map(|a| app_spare_cell(cx, &a.id, &a.name))
        .peekable();
    while items.peek().is_some() {
        rows.push(row(items.by_ref().take(2).collect::<Vec<_>>()).gap(SPARE_GAP));
    }
    if rows.is_empty() {
        rows.push(text(t!("Mở một ứng dụng để thêm vào pill.", "Open an app to add it to the pill."), 13.0, 500).color(MUTED));
    }
    let grid = col(rows)
        .gap(SPARE_GAP)
        .pad(0.0, 0.0, 0.0, 6.0)
        .w(Len::Px(SPARE_W))
        .h(Len::Px((col_h - SPARE_HEAD_H).max(0.0)))
        .scroll()
        .key(Key::of("pill-app-spare-scroll"), Motion::Slide);
    let head = row([title(t!("Ứng dụng đang mở", "Open apps"))])
        .h(Len::Px(SPARE_HEAD_H))
        .pad(2.0, 2.0, 0.0, 6.0)
        .align(Align::Start);
    col([head, grid]).w(Len::Px(SPARE_W)).h(Len::Px(col_h))
}

/// Cột phải: các mục chưa có trong pill xếp 2 cột và nút Thêm từ plugin, tự cuộn riêng.
fn pill_spare(cx: &Cx, col_h: f32) -> N {
    let extra = row([icon("f-plug-connected", 15.0), text(t!("Thêm từ plugin", "Add plugin"), 13.0, 600)])
        .gap(8.0)
        .size(SPARE_CELL.0, SPARE_CELL.1)
        .center()
        .radius(11.0)
        .bg(CHIP)
        .hover(HOVER)
        .button(t!("Thêm từ plugin", "Add plugin"), act(Do::Open(Tab::Plugins)));
    let spare = cx.app.spare_tiles().into_iter();
    let mut rows = vec![];
    let mut items = spare.map(|id| spare_cell(cx, id)).chain([extra]).peekable();
    while items.peek().is_some() {
        rows.push(row(items.by_ref().take(2).collect::<Vec<_>>()).gap(SPARE_GAP));
    }
    let grid = col(rows)
        .gap(SPARE_GAP)
        .pad(0.0, 0.0, 0.0, 6.0)
        .w(Len::Px(SPARE_W))
        .h(Len::Px((col_h - SPARE_HEAD_H).max(0.0)))
        .scroll()
        .key(Key::of("pill-spare-scroll"), Motion::Slide);
    let head = row([title(t!("Chưa có trong pill", "Outside pill"))])
        .h(Len::Px(SPARE_HEAD_H))
        .pad(2.0, 2.0, 0.0, 6.0)
        .align(Align::Start);
    col([head, grid]).w(Len::Px(SPARE_W)).h(Len::Px(col_h))
}

fn page_strip(cx: &Cx, s: &Settings) -> N {
    let page = cx.app.page_index();
    let pages = &cx.app.config.pill.pages;
    let line = |kids| row(kids).align(Align::Center).gap(6.0).size(full_w(), 44.0);
    if s.delete_page {
        return line(vec![
            ellipsis(t!("Xoá trang và trả các ô về kho?", "Delete this page and return its tiles?"), 14.0, 500).grow(),
            button(t!("Huỷ", "Cancel"), act(Do::PillPage(page))),
            button(t!("Xoá trang", "Delete page"), act(Do::DeletePage(true))),
        ]);
    }
    if s.editing == Some(Slot::PageName) {
        return typing(cx, s, t!("Tên trang", "Page name"), false).h(Len::Px(44.0));
    }
    let mut kids = vec![];
    for i in 0..=pages.len() {
        let active = page == i;
        let label = super::panel::page_title(cx, i);
        let mut tab = row([text((i + 1).to_string(), 13.0, 650).color(if active { BLACK } else { WHITE })])
            .size(30.0, 30.0).center().radius(10.0).bg(if active { cx.theme().accent } else { CHIP })
            .hover(HOVER).button(label.clone(), act(Do::PillPage(i))).tip(label);
        if i == 0 || pages[i - 1].id.is_empty() {
            tab = tab.sort_in(super::panel::TILES, pilune_core::tiles::page_slot(i), None);
        }
        kids.push(tab);
    }
    if pages.len() + 1 < pilune_core::config::MAX_PAGES {
        kids.push(button(t!("+ Thêm trang", "+ Add page"), act(Do::AddPage(false))));
        if !pages.iter().any(|p| p.id == "lyrics") {
            kids.push(button(t!("+ Lời bài hát", "+ Lyrics"), act(Do::AddPage(true))));
        }
        kids.push(button(if s.app_pick { t!("Các ô", "Tiles") } else { t!("+ Ứng dụng", "+ App") }, act(Do::AppPages)));
    } else if s.app_pick {
        kids.push(button(t!("Các ô", "Tiles"), act(Do::AppPages)));
    }
    kids.push(space().grow());
    kids.push(button(t!("Đổi tên", "Rename"), act(Do::Edit(Some(Slot::PageName)))));
    if page != 0 {
        kids.push(button(t!("Xoá", "Delete"), act(Do::DeletePage(false))));
    }
    line(kids)
}

/// Trang "Sắp xếp ô": trái là pill giả lập, phải là các mục chưa thêm, dưới là thông tin ô đang chọn.
fn pill_editor(cx: &Cx, s: &Settings, avail_h: f32) -> N {
    const TOP_PAD: f32 = 2.0;
    const BOT_PAD: f32 = 8.0;
    const FOOT_GAP: f32 = 8.0;
    let col_h = (avail_h - TOP_PAD - BOT_PAD - FOOT_GAP * 2.0 - ABOUT_TILE_H - 44.0).max(120.0);
    let ids = cx.app.tiles();
    let lyrics = cx.app.extra_page().is_some_and(|p| p.id == "lyrics");
    let app_page = cx.app.extra_page().is_some_and(|p| p.app().is_some());
    let right = if s.app_pick {
        pill_app_spare(cx, col_h)
    } else if lyrics || app_page {
        space().grow()
    } else {
        pill_spare(cx, col_h)
    };
    let cols = row([pill_preview(cx, s, col_h), right])
        .gap(PILL_COL_GAP)
        .align(Align::Start)
        .size(full_w(), col_h);
    let about = about_tile(cx, s.picked.filter(|id| ids.contains(id)));
    col([page_strip(cx, s), cols, if lyrics || app_page { space() } else { about }])
        .gap(FOOT_GAP)
        .pad(side_pad(), TOP_PAD, side_pad(), BOT_PAD)
        .size(page_w(), avail_h)
}

/// Dòng dưới cùng: việc làm được với ô đang chọn, hoặc hướng dẫn kéo thả.
fn about_tile(cx: &Cx, picked: Option<WidgetId>) -> N {
    let base = |kids: Vec<N>| row(kids).gap(8.0).align(Align::Center).h(Len::Px(ABOUT_TILE_H)).pad(4.0, 0.0, 0.0, 0.0).w(Len::Px(full_w()));
    let Some(id) = picked else {
        let how = t!("Kéo ô lên số trang để chuyển, kéo ra ngoài để bỏ.", "Drag to a page number to move a tile, or outside to remove it.");
        return base(vec![ellipsis(how, 13.0, 500).color(MUTED)]);
    };
    let shows = super::panel::tile_span(cx, id).is_some();
    let on_bar = cx.app.side_of(id).is_some();
    let why = if shows && on_bar {
        t!("đang hiện trong pill và trên thanh", "on pill and bar")
    } else if shows {
        t!("đang hiện trong pill", "in pill")
    } else {
        tile_when(id)
    };
    let mut kids = vec![col([ellipsis(cx.app.cluster_name(id), 14.0, 600), ellipsis(why, 13.0, 500).color(MUTED)]).grow()];
    if !pilune_core::widget::PILL_ONLY.iter().any(|i| i.id == id) {
        let (name, side) = if on_bar { (t!("Bỏ khỏi thanh", "Remove from bar"), None) } else { (t!("Hiện trên thanh", "Show on bar"), Some(roomier(cx))) };
        kids.push(button(name, act(Do::Place(id, side))));
    }
    kids.push(button(t!("Bỏ khỏi pill", "Remove from pill"), act(Do::Tile(id, false))));
    base(kids)
}

fn pill(cx: &Cx, s: &Settings) -> Vec<N> {
    if s.discord.open {
        return discord::guide(cx, s);
    }
    let c = &cx.app.config;
    // Chọn đúng mép của thanh thì để pill đi theo thanh, lần sau dời thanh nó cũng dời theo.
    let stay = |name, v: bool| (name, c.pill.reserve_space == v, put("pill", "reserve_space", Value::Bool(v)));
    let after = |name, v: u8| (name, c.pill.hide_after == v, put("pill", "hide_after", Value::Int(i64::from(v))));
    let mut hiding = vec![];
    if cx.apart() {
        hiding.push(setting(
            t!("Khi pill nằm khác mép với thanh", "Pill on opposite edge"),
            if c.pill.reserve_space {
                t!("Có chỗ riêng, cửa sổ phóng to không bị che", "Reserve space, keep maximized windows clear")
            } else {
                t!("Đè lên ứng dụng rồi thu vào mép, chạm mép để hiện lại", "Overlay apps and hide at the edge. Touch to show")
            },
            segments(
                cx,
                t!("Khi pill nằm riêng", "Separate pill"),
                &[stay(t!("Tự ẩn", "Auto-hide"), false), stay(t!("Luôn hiện", "Always show"), true)],
            ),
        ));
    }
    if c.pill_hides() {
        let times = [after(t!("3 giây", "3 s"), 3), after(t!("5 giây", "5 s"), 5), after(t!("10 giây", "10 s"), 10)];
        use pilune_core::config::MediaReveal;
        let mode = c.pill.stay_for_music;
        let title = t!("Hiện pill khi phát nội dung", "Show pill during playback");
        let reveal = |label, value, setting| (label, mode == value, put("pill", "stay_for_music", setting));
        hiding.push(setting(
            title,
            t!("Chế độ thoáng qua dùng thời gian bên dưới", "Briefly uses the duration below"),
            segments(cx, title, &[
                reveal(t!("Luôn", "Always"), MediaReveal::Always, Value::Bool(true)),
                reveal(t!("Thoáng qua", "Briefly"), MediaReveal::Peek, Value::Bool(false)),
                reveal(t!("Không bao giờ", "Never"), MediaReveal::Never, Value::Text("never".into())),
            ]),
        ));
        hiding.push(setting(
            t!("Có tin mới thì hiện trong", "Show new alerts for"),
            t!("Rồi pill tự thu vào mép", "Then hide the pill"),
            segments(cx, t!("Tự ẩn sau", "Hide after"), &times),
        ));
    }
    let pill_edge = |name, below: bool| {
        let key = if !c.bar.position.vertical() && below == c.bar_below() {
            "bar"
        } else if below {
            "bottom"
        } else {
            "top"
        };
        (name, c.pill_below() == below, choose("pill", "edge", key))
    };
    use pilune_core::config::PillAlignment;
    let alignment = t!("Căn pill", "Pill alignment");
    let align = |name, value, key| (name, (cx.apart() || !c.bar.has(settings::PILL_ID)) && c.pill.alignment == value, choose("pill", "alignment", key));
    let open = |name, v: OpenBy, key| (name, c.pill.open_by == v, choose("pill", "open_by", key));
    let mut style = vec![
        shapes(cx),
        setting(
            t!("Vị trí pill", "Pill position"),
            if cx.apart() {
                t!("Đứng riêng, lời bài hát có chỗ rộng hơn", "Separate for more lyric space")
            } else if c.pill.alignment == PillAlignment::Center {
                t!("Nằm giữa thanh", "Center on bar")
            } else {
                t!("Trên thanh", "On the bar")
            },
            segments(cx, t!("Vị trí pill", "Pill position"), &[pill_edge(t!("Ở trên", "Top"), false), pill_edge(t!("Ở dưới", "Bottom"), true)]),
        ),
        setting(alignment, "", segments(cx, alignment, &[
            align(t!("Trái", "Left"), PillAlignment::Left, "left"),
            align(t!("Giữa", "Center"), PillAlignment::Center, "center"),
            align(t!("Phải", "Right"), PillAlignment::Right, "right"),
        ])),
    ];
    style.extend(hiding);
    vec![
        group("", style),
        group("Discord", discord::rows(cx)),
        group(
            t!("Khi dùng", "Use"),
            vec![
                setting(
                    t!("Mở bảng chính khi", "Open panel on"),
                    "",
                    segments(
                        cx,
                        t!("Mở bảng", "Open panel"),
                        &[open(t!("Trỏ chuột", "Hover"), OpenBy::Hover, "hover"), open(t!("Bấm", "Click"), OpenBy::Click, "click")],
                    ),
                ),
                toggle(
                    cx,
                    t!("Nút menu khi trỏ chuột vào pill", "Menu buttons on the hover panel"),
                    "",
                    c.pill.panel_menu,
                    "pill",
                    "panel_menu",
                ),
                toggle(
                    cx,
                    (spec(42).title)(),
                    t!("Nhớ 30 thứ vừa chép trong RAM, mục ghim lưu mã hoá trên máy này", "Keep 30 copies in RAM. Encrypt pinned items on this PC"),
                    c.clipboard.enabled,
                    "clipboard",
                    "enabled",
                ),
            ],
        ),
    ]
}

fn youtube(cx: &Cx) -> Vec<N> {
    let title = t!("Video YouTube trong ô nhạc", "YouTube video in the music tile");
    let set_up = |label| button(label, act(Do::Youtube(true)));
    if !cx.app.youtube.ready {
        let about = t!("Hiện đúng khung hình, kể cả khi thẻ bị che. Cần tiện ích trình duyệt", "Just the video, even behind other tabs. Needs a browser extension");
        return vec![setting(title, about, set_up(t!("Thiết lập", "Set up")))];
    }
    let state = if cx.app.youtube.track.is_some() { t!("Đã kết nối", "Connected") } else { t!("Chờ video đang phát trên YouTube", "Waiting for a video on YouTube") };
    let buttons = row([set_up(t!("Mở thư mục", "Open folder")), button(t!("Gỡ", "Remove"), act(Do::Youtube(false)))]).gap(8.0);
    vec![
        setting(title, state, buttons),
        card_note(t!(
            "Mở chrome://extensions hoặc edge://extensions, bật Chế độ dành cho nhà phát triển rồi kéo thư mục Pilune YouTube vào đó. Sau đó tải lại thẻ YouTube.",
            "Open chrome://extensions or edge://extensions, turn on Developer mode and drop the Pilune YouTube folder there. Then reload the YouTube tab."
        )),
    ]
}

fn music(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let background =
        |label: &'static str, mode, key: &str| (label, c.music.album_background == mode, put("music", "album_background", Value::Text(key.into())));
    use pilune_core::config::AlbumBackground::{AroundTile, Off, WholePanel};
    use pilune_core::config::LyricsScript::{Both, Original, Romanized};
    let script =
        |label: &'static str, mode, key: &str| (label, c.music.lyrics_script == mode, put("music", "lyrics_script", Value::Text(key.into())));
    let quality =
        |label: &'static str, q: CoverQuality| (label, c.music.cover_quality == q, put("music", "cover_quality", Value::Text(q.key().into())));
    let mut out = vec![group(
        t!("Nhạc", "Music"),
        vec![
            toggle(
                cx,
                t!("Xem trước video", "Video preview"),
                t!("Hiện cả cửa sổ đang phát trong ô nhạc", "Show the entire playing window in the music tile"),
                c.music.video_preview, "music", "video_preview",
            ),
            toggle(
                cx,
                t!("Hiện video trên pill", "Videos on the pill"),
                t!("Tắt thì video trong trình duyệt chỉ có ở ô Nhạc", "When off, browser videos only show in the music tile"),
                c.music.videos_on_pill, "music", "videos_on_pill",
            ),
            toggle(
                cx,
                t!("Bỏ qua video xem trước trong trình duyệt", "Ignore automatic browser previews"),
                t!("Ẩn video im lặng khi tiêu đề không khớp với thẻ đang mở", "Hide silent videos when the title does not match the active tab"),
                c.music.ignore_browser_previews, "music", "ignore_browser_previews",
            ),
            toggle(
                cx,
                (spec(45).title)(),
                t!("Hiện lời theo nhạc trên pill. Tìm lời qua Better Lyrics và LRCLIB.", "Show synced lyrics on the pill using Better Lyrics and LRCLIB."),
                c.music.lyrics,
                "music",
                "lyrics",
            ),
            setting(
                (spec(210).title)(),
                t!("Dùng phiên âm khi có", "Uses romanization when available"),
                segments(
                    cx,
                    (spec(210).title)(),
                    &[
                        script(t!("Gốc", "Original"), Original, "original"),
                        script(t!("Phiên âm", "Romanized"), Romanized, "romanized"),
                        script(t!("Cả hai", "Both"), Both, "both"),
                    ],
                ),
            ),
            toggle(
                cx,
                t!("Bìa album động", "Animated art"),
                t!("Hiện bìa chuyển động từ Apple Music trong ô Nhạc", "Show Apple Music animations in the music tile"),
                c.music.motion_cover,
                "music",
                "motion_cover",
            ),
            setting(
                t!("Bìa album làm nền", "Album background"),
                "",
                segments(
                    cx,
                    t!("Bìa album làm nền", "Album background"),
                    &[
                        background(t!("Tắt", "Off"), Off, "off"),
                        background(t!("Quanh ô nhạc", "Music tile"), AroundTile, "around_tile"),
                        background(t!("Cả bảng", "Panel"), WholePanel, "whole_panel"),
                    ],
                ),
            ),
        ],
    )];
    if c.music.video_preview {
        out.push(group("YouTube", youtube(cx)));
    }

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![setting(
                (spec(48).title)(),
                t!("Cỡ bìa động tải từ Apple", "Apple artwork size"),
                segments(
                    cx,
                    (spec(48).title)(),
                    &[
                        quality(t!("Tiết kiệm 360", "Low 360"), CoverQuality::Saver),
                        quality(t!("Vừa 486", "Mid 486"), CoverQuality::Medium),
                        quality(t!("Nét 768", "High 768"), CoverQuality::Sharp),
                    ],
                ),
            )],
        )]
    });
    out
}

fn alerts(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let secs = c.pill.notice_seconds.clamp(3, 15);
    let step = |label: &str, name: &str, enabled: bool, next: u8| {
        let mut btn = row([text(label, 15.0, 600).color(if enabled { WHITE } else { MUTED })])
            .size(30.0, 30.0)
            .center()
            .bg(WHITE.alpha(if enabled { 0.12 } else { 0.05 }))
            .radius(8.0);
        if enabled {
            btn = btn.hover(WHITE.alpha(0.18)).button(name, put("pill", "notice_seconds", Value::Int(i64::from(next))));
        }
        btn
    };
    let duration = row([
        step("−", t!("Giảm thời gian hiện tin", "Show alerts for less time"), secs > 3, secs.saturating_sub(1)),
        row([text(tf!("{secs} giây", "{secs}s"), 13.5, 600)]).w(Len::Px(56.0)).center(),
        step("+", t!("Tăng thời gian hiện tin", "Show alerts for longer"), secs < 15, (secs + 1).min(15)),
    ])
    .gap(4.0);
    vec![
        group(
            t!("Thông báo", "Notifications"),
            vec![
                toggle(
                    cx,
                    t!("Chỉ hiện thông báo trên pill", "Notifications on the pill only"),
                    t!("Ẩn banner ở góc màn hình của Windows, vẫn có tiếng báo", "Hides the Windows corner banner and keeps the sound"),
                    c.pill.hide_banners,
                    "pill",
                    "hide_banners",
                ),
                toggle(
                    cx,
                    t!("Gom vào một icon trên thanh", "Collect behind a bar icon"),
                    t!("Bấm icon để xem danh sách. Cuộc gọi đến luôn hiện", "Click the icon for the list. Calls always show"),
                    c.pill.notice_icon,
                    "pill",
                    "notice_icon",
                ),
                if c.pill.notice_icon {
                    toggle(
                        cx,
                        t!("Tự hiện thông báo mới", "Show new ones briefly"),
                        t!("Tự thu về icon sau vài giây, không hiện khi app toàn màn hình", "Back to the icon after a few seconds, never over fullscreen apps"),
                        c.pill.notice_pop,
                        "pill",
                        "notice_pop",
                    )
                } else {
                    row([])
                },
                toggle(
                    cx,
                    t!("Giữ thông báo khi toàn màn hình", "Hold notifications in fullscreen apps"),
                    t!("Khi thoát, pill hiện số thông báo chưa đọc và tên ứng dụng", "After you exit, the pill shows the unread count and app names"),
                    c.pill.hold_fullscreen,
                    "pill",
                    "hold_fullscreen",
                ),
                setting(t!("Thời gian hiện tin trên pill", "Pill alert duration"), t!("Từ 3 tới 15 giây", "3 to 15 seconds"), duration),
                toggle(
                    cx,
                    t!("Báo tải file trên pill", "Downloads on pill"),
                    t!("Hiện tải xuống từ trình duyệt, Steam và Epic trên pill và trang chính", "Show browser, Steam and Epic downloads on the pill and its home page"),
                    c.pill.download_notices,
                    "pill",
                    "download_notices",
                ),
                toggle(
                    cx,
                    t!("Báo Caps Lock trên pill", "Caps Lock on pill"),
                    t!("Hiện khi Caps Lock hoặc Num Lock vừa bật hay tắt", "Show when Caps Lock or Num Lock turns on or off"),
                    c.pill.lock_keys,
                    "pill",
                    "lock_keys",
                ),
            ],
        ),
        group(
            (spec(76).title)(),
            plain_list(
                cx,
                s,
                &c.pill.ignored_apps,
                "pill",
                "ignored_apps",
                t!("Chặn ứng dụng", "Mute app"),
                t!("Tên ứng dụng, ví dụ Zalo", "App name, e.g. Zalo"),
            ),
        ),
    ]
}
fn downloads(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let mut out = vec![group(
        "",
        vec![folder_row(
            t!("Thư mục lưu file tải bằng Pilune", "Pilune download folder"),
            &c.downloads.folder,
            t!("Mặc định: thư mục Tải xuống của Windows", "Default: Windows Downloads"),
            "downloads",
        )],
    )];

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![toggle(
                cx,
                t!("Tải qua hyperdownload", "Use hyperdownload"),
                t!("Khi hyperdownload đang chạy. Tắt thì Pilune tự tải", "Use hyperdownload when running. Otherwise use Pilune"),
                c.downloads.use_hyperdownload,
                "downloads",
                "use_hyperdownload",
            )],
        )]
    });
    out
}

/// Công tắc đặt một cụm lên thanh. Muốn nó nằm đâu thì kéo ở thanh hoặc ở trang Thanh và tiện ích.
fn placed(cx: &Cx, side: Side, id: WidgetId) -> N {
    let on = cx.app.side_of(id).is_some();
    let next = if on { None } else { Some(side) };
    onoff(cx, cx.app.cluster_name(id), on, act(Do::Place(id, next)))
}

// ---- Plugin ----

fn reach(p: &Plugin) -> String {
    if p.command == "pilune:caldav" { return t!("Lịch và nhắc hẹn", "Calendar and reminders").into(); }
    match (p.command.is_empty(), p.hosts.is_empty()) {
        (false, _) => tf!("Chạy lệnh {}", "Run {}", p.command),
        (_, false) => tf!("Gửi tới {}", "Send to {}", p.hosts.join(", ")),
        _ => String::new(),
    }
}

fn plugin_level(p: &Plugin) -> &'static str {
    if p.login.is_some() {
        t!("Đăng nhập", "Sign in")
    } else if p.fields.iter().any(|f| f.secret) {
        t!("Cần khoá", "Key required")
    } else if p.state == PluginState::NeedsSetup {
        t!("Nhập tên", "Enter name")
    } else {
        t!("Dùng ngay", "Ready to use")
    }
}

fn plugin_state(p: &Plugin) -> Option<(String, Color)> {
    match &p.state {
        PluginState::NeedsSetup => Some((t!("Cần điền thông tin", "Setup required").into(), WARN)),
        PluginState::Failed(why) => Some((why.clone(), WARN)),
        PluginState::Off | PluginState::Loading | PluginState::Ok(_) => None,
    }
}

fn caldav_choices(cx: &Cx, link: bool) -> N {
    let mut rows = vec![];
    if link {
        let open = t!("Mở cài đặt plugin", "Open plugin settings");
        rows.push(setting("CalDAV", "", button(open, act(Do::Plugin(Some("caldav"))))));
    }
    for calendar in &cx.app.widgets.time.caldav {
        let mut excluded: Vec<_> = cx.app.excluded_calendars().collect();
        let on = !excluded.contains(&calendar.id.as_str());
        if on { excluded.push(&calendar.id); } else { excluded.retain(|id| *id != calendar.id); }
        let action = put("plugin.caldav", "excluded", Value::Text(excluded.join(" ")));
        rows.push(setting(&calendar.name, calendar.error.as_deref().unwrap_or(""), onoff(cx, &calendar.name, on, action)));
    }
    group(t!("Lịch đồng bộ", "Calendars to sync"), rows)
}

fn integration(cx: &Cx, p: &Plugin) -> Option<(&'static str, N)> {
    let c = &cx.app.config.pill;
    let switch = |on, action| onoff(cx, &p.name, on, action);
    Some(match p.command.as_str() {
        "pilune:steam" => (t!("Đọc nhật ký tải xuống và tệp trạng thái", "Reads download logs and manifests"), switch(c.steam_downloads, put("pill", "steam_downloads", Value::Bool(!c.steam_downloads)))),
        "pilune:epic" => (t!("Đọc hàng đợi, nhật ký và tiến độ trong cửa sổ ứng dụng", "Reads the queue, logs and progress in the launcher window"), switch(c.epic_downloads, put("pill", "epic_downloads", Value::Bool(!c.epic_downloads)))),
        "pilune:rustcord" => (t!("Đọc thông báo và tiêu đề cửa sổ", "Reads notifications and window titles"),
            switch(c.rustcord, put("pill", "rustcord", Value::Bool(!c.rustcord)))),
        "pilune:cs2" => (t!("Đọc dữ liệu GSI trên máy và tạo tệp cấu hình. Hãy khởi động lại game.", "Reads local GSI data. Creates a config file. Restart the game."),
            switch(c.cs2, put("pill", "cs2", Value::Bool(!c.cs2)))),
        "pilune:league" => (t!("Đọc tỉ số và thời gian hồi sinh từ ứng dụng trên máy", "Reads scores and respawn times from the local client"),
            switch(c.league, put("pill", "league", Value::Bool(!c.league)))),
        _ => return None,
    })
}

fn plugins(cx: &Cx) -> Vec<N> {
    let side = roomier(cx);
    let list = &cx.app.widgets.plugins;
    let line_of = |p: &Plugin| {
        let local = integration(cx, p);
        let about = local.as_ref().map_or(p.about.as_str(), |(text, _)| *text);
        let sub = plugin_state(p).filter(|_| matches!(p.state, PluginState::Failed(_)));
        let words = col([
            ellipsis(&p.name, 14.0, 600),
            ellipsis(sub.as_ref().map_or(about, |s| &s.0), 13.0, 500).color(sub.as_ref().map_or(MUTED, |s| s.1)),
        ])
        .grow();
        // RustCord's licence does not allow shipping its logo, so show the one from the installed app.
        let glyph = (p.id == "rustcord").then(|| cx.named_pic("RustCord", 27.)).flatten()
            .unwrap_or_else(|| p.icon.as_ref().map_or_else(|| cluster_icon(cx, p.id, 27.), |g| super::widget::glyph(cx, g, 27.)));
        let open = row([glyph, words, text(plugin_level(p), 12.5, 600).color(MUTED)])
            .gap(12.0)
            .h(Len::Px(46.0))
            .pad(8.0, 0.0, 8.0, 0.0)
            .grow()
            .radius(10.0)
            .hover(HOVER)
            .button(&p.name, act(Do::Plugin(Some(p.id))));
        let control = local.map_or_else(|| placed(cx, side, p.id), |(_, switch)| switch);
        row([open, control]).gap(10.0).pad(7.0, 0.0, 13.0, 0.0).h(Len::Px(56.0)).w(Len::Px(full_w()))
    };
    let stock = |p: &&Plugin| p.command.starts_with("pilune:");
    let mine: Vec<N> = list.iter().filter(|p| !p.bundled && !stock(p)).map(line_of).collect();
    let pill = &cx.app.config.pill;
    let mut out = vec![];
    // Lives under Notifications. Steam and Epic show nothing without it, so offer it here only then.
    if (pill.steam_downloads || pill.epic_downloads) && !pill.download_notices {
        out.push(group("", vec![
            toggle(cx, t!("Báo tải file trên pill", "Downloads on pill"),
                t!("Hiện tải xuống từ trình duyệt, Steam và Epic trên pill và trang chính", "Show browser, Steam and Epic downloads on the pill and its home page"),
                pill.download_notices, "pill", "download_notices"),
        ]));
    }
    if mine.is_empty() {
        out.push(note(t!("Chưa có plugin riêng. Thêm vào thư mục bên dưới rồi chọn Đọc lại.", "No custom plugins yet. Add one to the folder below and select Reload.")));
        out.push(blank(Len::Px(1.0), 12.0));
    }
    out.push(
        row([button(t!("Mở thư mục plugin", "Open plugins folder"), act(Do::PluginFolder)), button(t!("Đọc lại", "Reload"), act(Do::PluginReload))])
            .gap(8.0)
            .pad(0.0, 0.0, 0.0, 20.0),
    );
    if !mine.is_empty() {
        out.push(group(t!("Của bạn", "Yours"), mine));
    }
    for (title, rows) in [
        (t!("Ứng dụng", "Apps"), cx.app.widgets.integrations.iter().map(line_of).collect::<Vec<N>>()),
        (t!("Lịch", "Calendar"), list.iter().filter(stock).map(line_of).collect()),
    ] {
        if !rows.is_empty() { out.push(group(title, rows)); }
    }
    let mut groups: Vec<&str> = vec![];
    for p in list.iter().filter(|p| p.bundled) {
        if !groups.contains(&p.group.as_str()) {
            groups.push(&p.group);
        }
    }
    groups.sort_unstable();
    for g in groups {
        out.push(group(g, list.iter().filter(|p| p.bundled && p.group == g).map(line_of).collect()));
    }
    out
}

fn plugin(cx: &Cx, s: &Settings, p: &Plugin) -> Vec<N> {
    use pilune_core::settings::Account;
    use pilune_core::widget::LoginState;
    if let Some((about, switch)) = integration(cx, p) {
        let mut rows = vec![setting(&p.name, about, switch)];
        if matches!(p.id, "steam" | "epic") {
            rows.push(toggle(cx, t!("Báo tải file trên pill", "Downloads on pill"),
                t!("Hiện tải xuống từ trình duyệt, Steam và Epic trên pill và trang chính", "Show browser, Steam and Epic downloads on the pill and its home page"),
                cx.app.config.pill.download_notices, "pill", "download_notices"));
        }
        return vec![group("", rows)];
    }
    let form = &s.plugin_form;
    let busy = form.checking.is_some();
    let primary = |label: &str, action| {
        row([text(label, 14.0, 600).color(BLACK)])
            .h(Len::Px(36.0)).pad(18.0, 0.0, 18.0, 0.0).center()
            .bg(cx.theme().accent).hover(WHITE.alpha(0.15)).radius(10.0).button(label, act(action))
    };
    let mut out = vec![];
    let mut hidden = None;
    let mut can_check = true;
    if let Some((key, state)) = &p.login {
        let action = |op| Do::Account(p.id, op);
        let mut rows = vec![];
        match state {
            LoginState::Local { tool, connected } => {
                let label = tf!("Dùng phiên {tool}", "Use {tool} session");
                if *connected {
                    rows.push(setting(&tf!("Đang dùng {tool}", "Using {tool}"), "",
                        button(t!("Ngắt kết nối", "Disconnect"), act(Do::Forget(p.id, key.clone())))));
                } else if !busy {
                    let toggle = if s.show_key { t!("Ẩn khoá API", "Hide API key") } else { t!("Dùng khoá API", "Use API key") };
                    rows.push(line(vec![primary(&label, Do::UseSession), button(toggle, act(Do::ToggleKey))]));
                    rows.push(line(vec![words(t!("Chỉ dùng khi bạn đã đăng nhập trên máy này", "Use only if already signed in on this PC"),
                        t!("Pilune sẽ kiểm tra trước khi kết nối.", "Pilune checks access before connecting."))]));
                }
                can_check = *connected || s.show_key || busy || form.result.is_some();
            }
            LoginState::Ready => {
                let label = tf!("Đăng nhập {}", "Sign in to {}", p.name);
                let toggle = if s.show_key { t!("Ẩn khoá API", "Hide API key") } else { t!("Dùng khoá API", "Use API key") };
                rows.push(line(vec![primary(&label, action(Account::Login)), button(toggle, act(Do::ToggleKey))]));
                if p.id == "openrouter" {
                    rows.push(line(vec![words(t!("Chọn hạn mức thấp nhất khi cấp khoá", "Choose the lowest spending limit"),
                        t!("Khoá có thể dùng số dư. Pilune chỉ đọc số dư.", "This key can spend credits. Pilune only checks the balance."))]));
                }
                can_check = s.show_key || p.fields.iter().any(|f| f.key == *key && !f.value.is_empty());
            }
            LoginState::Waiting => {
                rows.push(setting(t!("Chờ bạn đồng ý trên trình duyệt", "Waiting for browser approval"), "", button(t!("Thôi", "Cancel"), act(action(Account::Cancel)))));
                can_check = false;
            }
            LoginState::Connected => {
                rows.push(setting(t!("Đã đăng nhập", "Signed in"), "", button(t!("Đăng xuất", "Sign out"), act(action(Account::Logout)))));
                if p.id == "openrouter" {
                    rows.push(setting(t!("Đăng xuất chỉ xoá khoá trên máy này", "Signing out only removes the local key"), "",
                        button(t!("Quản lý khoá", "Manage keys"), Action::Url("https://openrouter.ai/settings/keys".into()))));
                }
            }
            LoginState::SigningOut => {
                rows.push(line(vec![words(t!("Đang đăng xuất", "Signing out"), "")]));
                can_check = false;
            }
        }
        if !s.show_key || !matches!(state, LoginState::Ready | LoginState::Local { connected: false, .. }) {
            hidden = Some(key);
        }
        if !rows.is_empty() && !busy { out.push(group("", rows)); }
    }
    let mut rows = vec![];
    if hidden.is_none() {
        for (i, step) in p.steps.iter().enumerate() {
            let style = TextStyle { lines: 4, line: 1.35, ..TextStyle::new(14.0, 500) };
            let mut parts = vec![
                row([text((i + 1).to_string(), 12.5, 600)]).size(24.0, 24.0).center().bg(CHIP).radius(12.0),
                Node::new(Kind::Text(step.text.clone(), style)).grow(),
            ];
            if let Some(url) = &step.link {
                let click = if p.key_page.as_ref() == Some(url) { act(Do::KeyPage) } else { Action::Url(url.clone()) };
                parts.push(button(t!("Mở trang", "Open page"), click));
            }
            rows.push(line(parts).align(Align::Center));
        }
        if p.steps.is_empty() {
            let mut links = vec![];
            if p.key_page.is_some() {
                links.push(button(t!("Lấy khoá", "Get key"), act(Do::KeyPage)));
            }
            if !p.help.is_empty() && p.key_page.as_ref() != Some(&p.help) {
                links.push(button(t!("Hướng dẫn", "Guide"), Action::Url(p.help.clone())));
            }
            if !links.is_empty() { rows.push(line(links)); }
        }
        if s.key_offer.is_some() {
            rows.push(setting(t!("Dùng khoá vừa chép?", "Use copied key?"), "", row([
                button(t!("Dùng", "Use"), act(Do::UseKey)), button(t!("Thôi", "Cancel"), act(Do::SkipKey)),
            ]).gap(8.0)));
        }
    }
    for f in p.fields.iter().filter(|f| hidden != Some(&f.key)) {
        let slot = if f.secret { Slot::Secret(p.id, f.key.clone()) } else { Slot::Text(format!("plugin.{}", p.id), f.key.clone()) };
        if s.editing.as_ref() == Some(&slot) {
            rows.push(line(vec![words(&f.name, &f.detail)]).pad(15.0, 7.0, 13.0, 0.0));
            rows.push(typing_with(cx, s, &f.hint, f.secret, t!("Xong", "Done")));
            continue;
        }
        let draft = form.draft.get(&f.key);
        let value = draft.unwrap_or(&f.value);
        let shown = match (f.secret, value.is_empty()) {
            (true, false) if draft.is_some() => "••••••••",
            (true, false) => t!("Đã lưu trong Windows", "Saved in Windows"),
            (_, true) => &f.hint,
            _ => value,
        };
        let mut field = row([ellipsis(shown, 13.5, 500).color(if value.is_empty() { MUTED } else { WHITE }).grow()])
            .pad(11.0, 0.0, 11.0, 0.0).size(232.0, 34.0).bg(BLACK.alpha(0.35)).radius(9.0);
        if !busy {
            field = field.hover(HOVER).button(&f.name, act(Do::Edit(Some(slot))));
        }
        let style = TextStyle { lines: 3, line: 1.3, ..TextStyle::new(12.5, 500) };
        let mut parts = vec![col([ellipsis(&f.name, 14.0, 600), Node::new(Kind::Text(f.detail.clone(), style)).color(MUTED)]).grow(), field];
        if f.secret && !f.value.is_empty() && !busy {
            parts.push(button(t!("Xoá", "Delete"), act(Do::Forget(p.id, f.key.clone()))));
        }
        rows.push(line(parts).align(Align::Center));
    }
    if can_check && !p.fields.is_empty() {
        let (msg, color) = match &form.result {
            _ if busy => (t!("Đang kiểm tra…", "Checking…").into(), MUTED),
            Some(Ok(data)) if data.is_empty() => (t!("Đã kiểm tra và lưu", "Checked and saved").into(), cx.theme().accent_light),
            Some(Ok(data)) => (tf!("Đã lưu · {data}", "Saved · {data}"), cx.theme().accent_light),
            Some(Err(why)) => (why.clone(), WARN),
            None => (t!("Tự lưu khi đọc được dữ liệu", "Saves after a successful check").into(), MUTED),
        };
        let mut parts = vec![];
        if !(busy || hidden.is_some() && matches!(p.login, Some((_, LoginState::Local { connected: false, .. })))) {
            parts.push(primary(t!("Kiểm tra", "Check"), Do::CheckPlugin));
        }
        let style = TextStyle { lines: 4, line: 1.35, ..TextStyle::new(13.0, 500) };
        parts.push(Node::new(Kind::Text(msg, style)).color(color).grow());
        rows.push(line(parts).align(Align::Center));
    }
    if let PluginState::Failed(why) = &p.state && form.result.is_none() && !busy {
        rows.push(line(vec![ellipsis(why, 13.0, 500).color(WARN).grow()]));
    }
    if !rows.is_empty() { out.push(group("", rows)); }
    if p.command == "pilune:caldav" && !cx.app.widgets.time.caldav.is_empty() {
        out.push(caldav_choices(cx, false));
    }
    let on = cx.app.tile_page(p.id).is_some();
    out.push(group("", vec![
        line(vec![cluster_icon(cx, p.id, 28.0), words(&p.about, &reach(p))]),
        setting(t!("Hiện trên thanh", "Show on bar"), "", placed(cx, roomier(cx), p.id)),
        setting(t!("Hiện trong pill", "Show in pill"), t!("Đọc dữ liệu khi bạn mở bảng", "Loads when you open the panel"), onoff(cx, t!("Hiện trong pill", "Show in pill"), on, act(Do::Tile(p.id, !on)))),
    ]));
    out
}

// ---- Ứng dụng ----

fn focus_rules(cx: &Cx, s: &Settings) -> N {
    let f = cx.app.saved.focus.as_deref();
    let sites = f.map_or(&[][..], |f| f.sites.as_slice());
    let apps = f.map_or(&[][..], |f| f.apps.as_slice());
    let mut rows = vec![
        card_note(t!(
            "Chỉ thu nhỏ cửa sổ trong phiên tập trung. Bạn có thể cho dùng lại 5 phút trên pill.",
            "Windows are only minimized during focus. Allow 5 minutes from the pill."
        ))
        .pad(15., 8., 15., 2.),
    ];
    let blocked: Vec<_> = sites.iter().map(|site| (site.clone(), String::new(), Action::FocusSite(site.clone()))).collect();
    rows.extend(list(cx, s, &blocked, (spec(77).title)(), t!("Tên miền, ví dụ facebook.com", "Domain, e.g. facebook.com"), Slot::FocusSite));
    if s.editing == Some(Slot::FocusSite) && !s.text.is_empty() && pilune_core::focus::domain(&s.text).is_none() {
        rows.push(card_note(t!("Chỉ nhập tên miền, không kèm đường dẫn.", "Enter the domain without a path.")));
    }
    let suggestions: Vec<_> = ["facebook.com", "youtube.com", "tiktok.com"]
        .into_iter()
        .filter(|site| !sites.iter().any(|x| x == site))
        .map(|site| button(&format!("+ {site}"), Action::FocusSite(site.into())))
        .collect();
    if !suggestions.is_empty() {
        rows.push(line(suggestions));
    }
    let app_row = |id: &str, name: &str, label: &str| {
        let img = cx.app.app_icon(id).map_or_else(|| blank(Len::Px(20.), 20.), |p| pic(p, 20., 20.));
        line(vec![img, words(name, ""), button(label, Action::FocusApp(id.into(), name.into()))]).h(Len::Px(46.))
    };
    for (id, name) in apps {
        rows.push(app_row(id, name, t!("Bỏ", "Remove")));
    }
    if s.editing == Some(Slot::FocusApp) {
        rows.push(typing_with(cx, s, t!("Tìm app đang mở hoặc đã cài", "Find an open or installed app"), false, t!("Xong", "Done")));
        let query = s.text.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        let open = cx.app.apps.iter().filter(|a| !a.windows.is_empty()).map(|a| (&a.id, &a.name));
        let installed = cx.app.start.apps.iter().map(|a| (&a.id, &a.name));
        for (id, name) in open
            .chain(installed)
            .filter(|(id, name)| {
                !pilune_core::focus::protected(id) && name.to_lowercase().contains(&query) && !apps.iter().any(|a| a.0 == **id) && seen.insert(*id)
            })
            .take(12)
        {
            rows.push(app_row(id, name, t!("Thêm", "Add")));
        }
    } else {
        rows.push(setting((spec(78).title)(), "", button(t!("Thêm app", "Add app"), act(Do::Edit(Some(Slot::FocusApp))))));
    }
    if cx.app.saved.focus.as_deref().is_some_and(|f| !f.history.is_empty()) {
        rows.push(setting(
            t!("Lịch sử tập trung", "Focus history"),
            t!("Lưu 90 ngày, chỉ trên máy này", "Kept for 90 days, only on this PC"),
            button(t!("Xoá", "Clear"), Action::ForgetFocus),
        ));
    }
    group(t!("Chặn khi tập trung", "Block during focus"), rows)
}

// ---- Start ----

fn terminal(cx: &Cx, s: &Settings) -> Vec<N> {
    let t = &cx.app.config.terminal;
    let target = &cx.app.config.start.terminal;
    let shells = [("PowerShell", ""), ("cmd", "cmd"), ("Git Bash", "git-bash"), ("WSL", "wsl")]
        .into_iter()
        .filter(|(_, id)| matches!(*id, "" | "cmd") || cx.app.terminal_shells.as_ref().is_some_and(|list| list.iter().any(|v| v == id)))
        .map(|(name, id)| (name, t.shell == id, choose("terminal", "shell", id)))
        .collect::<Vec<_>>();
    let destinations = [("Windows", "windows"), (t!("Terminal của Pilune", "Pilune terminal"), "pilune")]
        .map(|(name, id)| (name, target == id, choose("start", "terminal", id)));
    let height = [("30%", 30), ("45%", 45), ("60%", 60), ("75%", 75)]
        .map(|(name, v)| (name, (t.height * 100.).round() as i32 == v, put("terminal", "height", Value::Number(v as f64 / 100.))));
    let size = [("11", 11), ("13", 13), ("15", 15), ("17", 17)]
        .map(|(name, v)| (name, t.font_size == v, put("terminal", "font_size", Value::Int(i64::from(v)))));
    let mut out = vec![group(
        "Terminal",
        vec![
            toggle(
                cx,
                t!("Terminal nhanh", "Quick terminal"),
                t!("Ẩn khung vẫn giữ lại phiên", "Keep session when hidden"),
                t.enabled,
                "terminal",
                "enabled",
            ),
            editable(
                cx,
                s,
                t!("Phím mở Terminal", "Terminal shortcut"),
                &cx.app.config.terminal.shortcut,
                t!("Win và một chữ cái", "Win and a letter"),
                Slot::Text("terminal".into(), "shortcut".into()),
            ),
            setting(t!("Trình dòng lệnh", "Shell"), "", segments(cx, t!("Vỏ terminal", "Terminal shell"), &shells)),
            setting((spec(115).title)(), "", segments(cx, t!("Mở terminal", "Open terminal"), &destinations)),
        ],
    )];

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![
                toggle(
                    cx,
                    t!("Luôn mở bằng quyền quản trị", "Always open as administrator"),
                    t!("Windows hỏi quyền cho từng tab", "Windows asks for each tab"),
                    t.admin,
                    "terminal",
                    "admin",
                ),
                setting((spec(117).title)(), "", segments(cx, t!("Chiều cao terminal", "Terminal height"), &height)),
                editable(cx, s, t!("Phông chữ", "Font"), &t.font, "Cascadia Mono", Slot::Text("terminal".into(), "font".into())),
                setting(t!("Cỡ chữ", "Font size"), "", segments(cx, t!("Cỡ chữ terminal", "Terminal font size"), &size)),
            ],
        )]
    });
    out
}
fn switch_group(cx: &Cx, s: &Settings) -> Vec<N> {
    use pilune_core::config::AltTabStyle::{Icons, List, Previews};
    let c = &cx.app.config.start;
    let mut size = c.alt_tab_size as u8;
    let mut dim = c.alt_tab_dim as u8;
    match s.switch_slider {
        Some((true, v)) => dim = v,
        Some((false, v)) => size = v,
        None => {}
    }
    let mut rows = vec![
        key_row(cx, &["Alt", "Tab"], (spec(89).title)(), t!("Gõ tên để lọc cửa sổ", "Type to filter windows"), c.alt_tab, "start", "alt_tab"),
        setting(
            t!("Kiểu Alt+Tab", "Alt+Tab style"),
            "",
            segments(
                cx,
                "Alt+Tab",
                &[
                    (t!("Xem trước", "Previews"), c.alt_tab_style == Previews, choose("start", "alt_tab_style", "previews")),
                    (t!("Biểu tượng", "Icons"), c.alt_tab_style == Icons, choose("start", "alt_tab_style", "icons")),
                    (t!("Danh sách", "List"), c.alt_tab_style == List, choose("start", "alt_tab_style", "list")),
                ],
            ),
        ),
    ];
    {
        let mut options = super::switch::Options::new(c);
        options.size = f32::from(size) / 100.;
        options.dim = f32::from(dim) / 100.;
        rows.push(row([super::switch::sample(options)]).center().w(Len::Px(full_w())));
    }
    rows.push(switch_slider(cx, false, size));
    rows.extend([setting(
        t!("Cửa sổ trong Alt+Tab", "Alt+Tab windows"),
        "",
        segments(
            cx,
            t!("Màn hình", "Display"),
            &[
                (t!("Mọi màn hình", "All displays"), !c.alt_tab_this_screen, put("start", "alt_tab_this_screen", Value::Bool(false))),
                (t!("Màn hình có chuột", "Pointer display"), c.alt_tab_this_screen, put("start", "alt_tab_this_screen", Value::Bool(true))),
            ],
        ),
    )]);
    rows.push(toggle(cx, t!("Giữ mở khi thả Alt", "Keep open after releasing Alt"),
        t!("Chọn bằng Enter hoặc bấm chuột, Esc để đóng", "Enter or a click chooses, Esc closes"), c.alt_tab_stays, "start", "alt_tab_stays"));
    let mut out = vec![group("Alt+Tab", rows)];
    advanced(s, &mut out, || {
        let mut rows = vec![switch_slider(cx, true, dim)];
        if c.alt_tab_style == Previews {
            rows.push(toggle(cx, t!("Tiêu đề dưới ảnh xem trước", "Titles under previews"), "", c.alt_tab_titles, "start", "alt_tab_titles"));
        }
        rows.extend([
            toggle(cx, t!("Gợi ý phím tắt", "Keyboard hints"), "", c.alt_tab_hints, "start", "alt_tab_hints"),
            setting(
                t!("Chờ trước khi hiện Alt+Tab", "Alt+Tab delay"),
                t!("Bấm nhanh vẫn đổi cửa sổ", "Quick taps still switch"),
                segments(
                    cx,
                    t!("Trễ Alt+Tab", "Delay"),
                    &[
                        ("0 ms", c.alt_tab_delay == 0, put("start", "alt_tab_delay", Value::Int(0))),
                        ("100 ms", c.alt_tab_delay == 100, put("start", "alt_tab_delay", Value::Int(100))),
                        ("200 ms", c.alt_tab_delay == 200, put("start", "alt_tab_delay", Value::Int(200))),
                    ],
                ),
            ),
        ]);
        vec![group(t!("Tinh chỉnh thêm", "More options"), rows)]
    });
    out
}
fn keys(cx: &Cx, s: &Settings) -> Vec<N> {
    let k = &cx.app.config.keys;
    let mut out = vec![group(
        t!("Phím tắt", "Shortcuts"),
        vec![
            toggle(
                cx,
                t!("Tắt phím Win khi chơi game", "Disable Win in games"),
                t!("Chỉ chặn Win bấm riêng khi ứng dụng toàn màn hình", "Block Win alone in fullscreen apps"),
                k.block_win_in_games,
                "keys",
                "block_win_in_games",
            ),
            key_row(
                cx,
                &["Win", "S"],
                t!("Tìm kiếm", "Search"),
                t!("Mở Start để gõ ngay, Win+Q cũng vậy", "Open Start ready to type, also with Win+Q"),
                k.win_s,
                "keys",
                "win_s",
            ),
            key_row(
                cx,
                &["Alt", "Space"],
                t!("Tìm kiếm bằng Alt+Space", "Search with Alt+Space"),
                t!("Thay cho menu của cửa sổ", "Instead of the window menu"),
                k.alt_space,
                "keys",
                "alt_space",
            ),
            key_row(
                cx,
                &["Win", "V"],
                t!("Lịch sử chép", "Clipboard"),
                if cx.app.config.clipboard.enabled {
                    t!("Thay bảng clipboard của Windows", "Replace Windows clipboard history")
                } else {
                    t!("Kho tạm đang tắt, bật ở trang Pill", "Clipboard off. Enable under Pill")
                },
                k.win_v,
                "keys",
                "win_v",
            ),
            key_row(
                cx,
                &["Win", "N"],
                t!("Thông báo", "Notifications"),
                t!("Thay trung tâm thông báo của Windows", "Replace Windows notifications"),
                k.win_n,
                "keys",
                "win_n",
            ),
            key_row(
                cx,
                &["Win", "A"],
                t!("Bảng điều khiển nhanh", "Quick settings"),
                t!("Thay bảng cài đặt nhanh của Windows", "Replace Windows quick settings"),
                k.win_a,
                "keys",
                "win_a",
            ),
            key_row(
                cx,
                &["Win", "B"],
                t!("Khay hệ thống", "System tray"),
                t!("Đi giữa các biểu tượng bằng mũi tên", "Use arrow keys to move between icons"),
                k.win_b,
                "keys",
                "win_b",
            ),
            key_row(cx, &["Win", "X"], t!("Menu công cụ hệ thống", "System tools menu"), t!("Công cụ hệ thống và nút nguồn", "System tools and power"), k.win_x, "keys", "win_x"),
            key_row(
                cx,
                &["Ctrl", "Shift", "Esc"],
                t!("Trình quản lý tác vụ", "Task manager"),
                t!("Tắt thì mở Task Manager của Windows", "Off opens Windows Task Manager"),
                k.ctrl_shift_esc,
                "keys",
                "ctrl_shift_esc",
            ),
            line(vec![
                words(t!("Mở ứng dụng trên thanh", "Bar apps"), t!("Thêm Shift thì mở cửa sổ mới", "Shift opens a new window")),
                caps(&["Win", "1…9"]),
                row([]).size(46.0, 30.0),
            ])
            .h(Len::Px(54.0)),
            toggle(
                cx,
                t!("Phím âm lượng hiện trên pill", "Volume keys on pill"),
                t!("Tắt thì Windows hiện ô âm lượng như cũ", "Off uses Windows volume controls"),
                k.volume,
                "keys",
                "volume",
            ),
        ],
    )];
    if let Some(win) = cx.app.touchpad {
        out.push(touchpad::group_view(cx, s, win));
    }
    out
}
fn start(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config.start;
    let hidden_rows: Vec<N> = if c.hidden.is_empty() {
        vec![
            line(vec![
                text(
                    t!(
                        "Chưa ẩn app nào. Bấm phải vào app trong Start rồi chọn Ẩn khỏi Start.",
                        "No hidden apps. Right-click an app in Start and choose Hide from Start."
                    ),
                    13.0,
                    500,
                )
                .color(MUTED),
            ])
            .h(Len::Px(40.0)),
        ]
    } else {
        c.hidden
            .iter()
            .map(|id| {
                let known = cx.app.start.apps.iter().find(|a| a.id == *id);
                let name = known.map_or_else(
                    || std::path::Path::new(id).file_stem().and_then(|s| s.to_str()).filter(|s| !s.is_empty()).unwrap_or(id).to_string(),
                    |a| a.name.clone(),
                );
                let sub = if known.is_some() { "" } else { t!("Đã gỡ khỏi máy", "Removed") };
                setting(&name, sub, button(t!("Hiện lại", "Restore"), Action::StartHide(id.clone(), false)))
            })
            .collect()
    };
    let mut out = vec![
        group(
            "Start",
            vec![
                setting(t!("Nền Start", "Start background"), "PNG · JPG · BMP · WebP", {
                    let mut kids = vec![
                        button(t!("Hình nền", "Wallpaper"), act(Do::StartWalls(true))),
                        button(t!("Chọn", "Choose"), Action::PickStartBackground),
                    ];
                    if !c.background.is_empty() { kids.push(button(t!("Xóa", "Remove"), act(Do::ClearStartWall))); }
                    row(kids).gap(6.)
                }),
                toggle(cx, t!("Liên kết Điện thoại", "Phone Link"),
                    t!("Hiện tiêu đề thông báo điện thoại gần đây", "Show recent phone notification titles in Start"),
                    c.phone_link, "start", "phone_link"),
                key_row(
                    cx,
                    &["Win"],
                    (spec(83).title)(),
                    t!("Tắt thì mở Start của Windows", "Off opens Windows Start"),
                    c.win_key,
                    "start",
                    "win_key",
                ),
                toggle(cx, t!("Mở Start từ nút trên thanh", "Open Start from its taskbar button"),
                    t!("Giữ nguyên vị trí các biểu tượng", "Keep taskbar icons in place"),
                    c.from_button, "start", "from_button"),
                toggle(
                    cx,
                    (spec(84).title)(),
                    t!("Bỏ dự án và file gần đây ở trang chính Start", "Hide projects and recent files on Start home"),
                    c.pinned_only,
                    "start",
                    "pinned_only",
                ),
            ],
        ),
        group(t!("Ảnh đại diện", "Profile picture"), vec![
            line(vec![
                super::start::account_face(cx),
                space(),
                row(super::start::picture_options(cx).into_iter().map(|(label, selected, action)| {
                    let button = button(label, action);
                    if selected { button.bg(cx.theme().accent.alpha(0.28)) } else { button }
                }).collect::<Vec<_>>()).gap(8.),
            ]),
        ]),
        group((spec(85).title)(), hidden_rows),
        search_engines(cx, s, false),
    ];

    advanced(s, &mut out, || {
        vec![
            search_engines(cx, s, true),
            group(
                "",
                vec![editable(
                    cx,
                    s,
                    (spec(87).title)(),
                    &c.web_search,
                    t!("Địa chỉ có {} thay cho từ khoá", "Use {} for the search term"),
                    Slot::Text("start".into(), "web_search".into()),
                )],
            ),
            group(
                t!("Thư mục dự án", "Project folders"),
                folder_list(&c.project_folders, "start", "project_folders"),
            ),
            note(t!(
                "Để trống thì Pilune tự tìm dự án từ lịch sử của VS Code và T3 Code.",
                "Leave blank to find projects from VS Code and T3 Code history."
            ))
            .pad(4.0, 0.0, 4.0, 20.0),
        ]
    });
    out
}

fn capture_shortcut(s: &Settings, title: &str, section: &'static str, shortcut: &str) -> N {
    let recording = s.recording.as_ref().filter(|r| r.section == section);
    let (label, action, shown) = if let Some(keys) = recording {
        let chord = keys.label();
        let hint = if chord.is_empty() { t!("Nhấn tổ hợp phím", "Press a shortcut").into() } else { chord };
        (t!("Hủy", "Cancel"), Do::Escape, hint)
    } else {
        let value = if shortcut.is_empty() { t!("Tắt", "Off") } else { shortcut };
        (t!("Ghi", "Record"), Do::RecordShortcut(section), value.to_owned())
    };
    let mut buttons = vec![button(label, act(action))];
    if !shortcut.is_empty() || recording.is_some() {
        buttons.push(button(t!("Xóa", "Clear"), choose(section, "shortcut", "")));
    }
    setting(title, &shown, row(buttons).gap(6.0))
}

fn capture(cx: &Cx, s: &Settings) -> Vec<N> {
    let ch = &cx.app.config.screenshot;
    let snap_tool = |name, v: SnapTool, key| (name, ch.tool == v, choose("screenshot", "tool", key));
    let mut out = vec![group(
        t!("Chụp màn hình", "Screenshots"),
        vec![
            setting(
                (spec(107).title)(),
                "",
                segments(
                    cx,
                    (spec(107).title)(),
                    &[snap_tool("Pilune", SnapTool::Pilune, "pilune"), snap_tool("Windows", SnapTool::Windows, "windows")],
                ),
            ),
            toggle(
                cx,
                (spec(108).title)(),
                t!("Bật để phím Print Screen chụp trực tiếp bằng Pilune", "Capture directly with Pilune on Print Screen"),
                ch.print_screen,
                "screenshot",
                "print_screen",
            ),
            capture_shortcut(s, (spec(109).title)(), "screenshot", &ch.shortcut),
            toggle(cx, (spec(209).title)(), t!("Chụp cả thanh, tiện ích, bảng đang mở và cửa sổ của Pilune", "Keep the bar, widgets, open panels and Pilune's windows in the picture"), ch.include_settings, "screenshot", "include_settings"),
            folder_row(
                t!("Thư mục lưu ảnh", "Save folder"),
                &ch.folder,
                t!("Mặc định: Pictures\\Pilune", "Default: Pictures\\Pilune"),
                "screenshot",
            ),
        ],
    )];

    let r = &cx.app.config.record;
    let fps = |name, v: u32| (name, r.fps == v, put("record", "fps", Value::Int(v.into())));
    out.push(group(t!("Quay màn hình", "Screen recording"), vec![
        setting(
            (spec(224).title)(),
            t!("60 mượt hơn cho trò chơi, file lớn hơn", "60 is smoother for games and makes larger files"),
            segments(cx, (spec(224).title)(), &[fps("30", 30), fps("60", 60)]),
        ),
        toggle(cx, (spec(225).title)(), "", r.sound, "record", "sound"),
        toggle(cx, (spec(226).title)(), "", r.microphone, "record", "microphone"),
        toggle(cx, (spec(227).title)(), "", r.pointer, "record", "pointer"),
        toggle(cx, (spec(228).title)(), "", r.countdown, "record", "countdown"),
        capture_shortcut(s, (spec(229).title)(), "record", &r.shortcut),
        folder_row(
            (spec(230).title)(),
            &r.folder,
            t!("Mặc định: Videos\\Pilune", "Default: Videos\\Pilune"),
            "record",
        ),
    ]));

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![toggle(
                cx,
                t!("Tự đặt tên ảnh theo nội dung", "Name screenshots automatically"),
                t!("Đọc chữ trên máy. Tên file có thể chứa thông tin riêng tư.", "Local OCR. Names may contain private text."),
                ch.auto_name,
                "screenshot",
                "auto_name",
            )],
        )]
    });
    out
}

fn search_engines(cx: &Cx, s: &Settings, custom: bool) -> N {
    let c = &cx.app.config.start;
    use pilune_core::config::{ENGINES, engine};
    let mut engines = vec![];
    let select = |url: &str| {
        if c.web_search == url {
            text(t!("Mặc định", "Default"), 13., 600).color(cx.theme().accent)
        } else {
            button(t!("Đặt mặc định", "Set default"), choose("start", "web_search", url))
        }
    };
    if !custom {
        for (prefix, name, url) in ENGINES {
            engines.push(setting(&format!("{name}  !{prefix}"), "", select(url)));
        }
        return group((spec(86).title)(), engines);
    }
    for (i, line) in c.search_engines.iter().enumerate() {
        let slot = Slot::Engine(Some(i));
        if s.editing.as_ref() == Some(&slot) {
            engines.push(typing(cx, s, t!("vd Ví dụ https://example.org/?q={}", "ex Example https://example.org/?q={}"), false));
            continue;
        }
        let mut actions = vec![];
        let mut title = tf!("Công cụ {}", "{} engine", i + 1);
        if let Some((prefix, name, url)) = engine(line) {
            title = format!("{name}  !{prefix}");
            actions.push(select(url));
        }
        actions.push(button(t!("Sửa", "Edit"), act(Do::Edit(Some(slot)))));
        actions.push(button(t!("Xoá", "Delete"), act(Do::Remove("start".into(), "search_engines".into(), line.clone()))));
        engines.push(setting(&title, "", row(actions).gap(6.)));
    }
    engines.push(
        note(t!(
            "Gõ !g rồi nhập từ khoá để tìm với Google. Khi thêm, nhập tiền tố riêng, tên và địa chỉ HTTPS chứa {}.",
            "Type !g and a query for Google. Add a unique prefix, name and HTTPS URL with {}."
        ))
        .pad(15., 6., 15., 6.),
    );
    engines.extend(list(
        cx,
        s,
        &[],
        t!("Thêm công cụ", "Add engine"),
        t!("vd Ví dụ https://example.org/?q={}", "ex Example https://example.org/?q={}"),
        Slot::Engine(None),
    ));
    group(t!("Công cụ tìm kiếm tự thêm", "Custom search engines"), engines)
}

fn switch_slider(cx: &Cx, dim: bool, value: u8) -> N {
    let (name, min, range) = if dim { ((spec(93).title)(), 0, 60) } else { (t!("Cỡ Alt+Tab", "Alt+Tab size"), 60, 100) };
    let bar = track(name, value, min, min + range, cx.theme().accent)
        .drag(u64::from(dim), 10., |slot, f| {
            let value = if slot == 1 { f * 60. } else { 60. + f * 100. };
            act(Do::SwitchSlider(slot == 1, value.round() as u8))
        })
        .on(Gesture::DragEnd, act(Do::FinishSize))
        .key(Key::at("switch-slider", dim), Motion::Slide);
    let num = row([text(format!("{value}%"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
    setting(name, "", row([bar, num]).gap(6.).align(Align::Center))
}

#[test]
fn switch_settings_sample() {
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let ink = Ink::new().unwrap();
    let app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    let cx = Cx::new(&app, 0, &ink);
    let node = col(switch_group(&cx, &Settings::default())).pad(16., 16., 16., 0.).bg(cx.theme().deep);
    let laid = layout(&ink, &node, full_w() + 32., 900.);
    assert!(laid.rect.h < 700.);
    if let Some(dir) = std::env::var_os("PILUNE_SWITCH_IMAGES") {
        save_png(&paint(&ink, &node, &laid, 1.), &std::path::Path::new(&dir).join("settings.png")).unwrap();
    }
}

fn cli_model_rows(cx: &Cx, s: &Settings, chat: &pilune_core::config::ChatConfig) -> Vec<N> {
    use pilune_core::config::Provider;
    let (key, pick): (&str, fn(&str) -> Action) = match chat.provider {
        Provider::ClaudeCode => ("claude_model", |v| choose("chat", "claude_model", v)),
        Provider::Codex => ("codex_model", |v| choose("chat", "codex_model", v)),
        Provider::Cursor => ("cursor_model", |v| choose("chat", "cursor_model", v)),
        Provider::CommandCode => ("command_code_model", |v| choose("chat", "command_code_model", v)),
        Provider::Antigravity | Provider::ApiKey => return vec![],
    };
    let slot = Slot::Text("chat".into(), key.into());
    let current = chat.cli_model();
    let default_label = t!("Mặc định của công cụ", "Tool default");
    let mut rows = vec![];
    if s.editing.as_ref() == Some(&slot) {
        rows.push(typing(cx, s, t!("Tên model", "Model name"), false));
    } else {
        let shown = if current.is_empty() { default_label } else { current };
        let mut actions = vec![button(t!("Sửa", "Edit"), act(Do::Edit(Some(slot.clone()))))];
        if chat.provider != Provider::Codex {
            actions.push(button(t!("Chọn", "Choose"), act(Do::CliModelsLoad)));
        }
        rows.push(setting("Model", shown, row(actions).gap(6.0)));
    }
    if let Some(err) = s.cli_model_err {
        rows.push(
            line(vec![text(err, 13.0, 500).color(WARN)]).h(Len::Px(36.0)),
        );
    }
    if s.cli_models_open {
        if s.cli_models_loading {
            rows.push(
                line(vec![text(t!("Đang tải…", "Loading…"), 13.0, 500).color(MUTED)]).h(Len::Px(36.0)),
            );
        } else if let Some(err) = &s.cli_models_err {
            rows.push(
                line(vec![ellipsis(err, 13.0, 500).color(WARN)]).h(Len::Px(36.0)),
            );
        } else {
            let search = Node::new(Kind::Input {
                hint: t!("Lọc theo tên…", "Filter by name…").into(),
                style: TextStyle::new(14.0, 500),
                make: |t| act(Do::CliModelsQuery(t)),
                live: Some(Live {
                    value: s.cli_models_query.clone(),
                    turn: s.turn,
                    typed: |t| act(Do::CliModelsQuery(t)),
                    nav: |_| None,
                }),
                secret: false,
            })
            .grow()
            .key(Key::of("cli-models-search"), Motion::Slide);
            rows.push(
                line(vec![icon("f-search", 15.0).color(MUTED), search])
                    .gap(8.0)
                    .h(Len::Px(44.0)),
            );
            rows.push(setting(
                default_label,
                "",
                button(t!("Chọn", "Choose"), pick("")),
            ));
            for &idx in &s.cli_models_hits {
                let Some(name) = s.cli_models.get(idx) else { continue };
                rows.push(setting(name, "", button(t!("Chọn", "Choose"), pick(name))));
            }
        }
    }
    rows
}

fn cli_setup_rows(s: &Settings, provider: pilune_core::config::Provider) -> Vec<N> {
    use pilune_core::ask::Setup;
    use pilune_core::config::Provider;
    let Some((_, st)) = s.cli_setup.filter(|(p, _)| *p == provider) else {
        return vec![setting("CLI", "", button(t!("Kiểm tra", "Check"), act(Do::CliSetupCheck)))];
    };
    match st {
        Setup::Ready | Setup::Checking => vec![],
        Setup::Missing if provider == Provider::Cursor => vec![
            card_note(t!("Không thể xác minh bộ cài Cursor CLI. Hãy cài từ cursor.com rồi thử lại.", "Cannot verify Cursor CLI. Install it from cursor.com and retry.")),
            setting(t!("Chưa có Cursor CLI trên máy này", "Cursor CLI is not on this PC"), "", button(t!("Thử lại", "Try again"), act(Do::CliSetupCheck))),
        ],
        Setup::Missing if s.cli_setup_ask => {
            let note = match provider {
                Provider::CommandCode => t!(
                    "Pilune sẽ cài gói command-code từ npm, rồi mở cửa sổ để bạn đăng nhập.",
                    "Pilune will install the command-code package from npm, then open a window for you to sign in."
                ),
                _ => return vec![],
            };
            let say = Node::new(Kind::Text(note.into(), TextStyle { lines: 4, line: 1.4, ..TextStyle::new(13.0, 500) }))
                .color(MUTED)
                .w(Len::Px(full_w() - 28.0));
            let choices = row([
                button(t!("Cài và đăng nhập", "Install and sign in"), act(Do::CliSetupRun)),
                button(t!("Huỷ", "Cancel"), act(Do::CliSetupCancel)),
            ]);
            vec![col([say, choices.gap(6.0)]).gap(8.0).pad(15.0, 7.0, 13.0, 9.0).w(Len::Px(full_w()))]
        }
        Setup::Missing => {
            let label = match provider {
                Provider::Cursor => t!("Chưa có Cursor CLI trên máy này", "Cursor CLI is not on this PC"),
                Provider::CommandCode => t!(
                    "Chưa có Command Code CLI trên máy này",
                    "Command Code CLI is not on this PC"
                ),
                _ => return vec![],
            };
            vec![setting(
                label,
                "",
                button(t!("Cài đặt", "Install"), act(Do::CliSetupAsk)),
            )]
        }
        Setup::NeedsNode => vec![setting(
            t!(
                "Command Code cần Node.js 22 trở lên",
                "Command Code needs Node.js 22 or newer"
            ),
            t!("Tải bằng winget, Windows sẽ hỏi quyền quản trị", "Uses winget, Windows asks for administrator rights"),
            button(t!("Cài Node.js", "Install Node.js"), act(Do::CliSetupRun)),
        )],
        Setup::SignedOut => vec![setting(
            t!("Chưa đăng nhập", "Not signed in"),
            "",
            button(t!("Đăng nhập", "Sign in"), act(Do::CliSignIn)),
        )],
        Setup::Installing => vec![line(vec![text(t!("Đang cài…", "Installing…"), 13.0, 500).color(MUTED)]).h(Len::Px(36.0))],
        Setup::SigningIn => vec![line(vec![
            text(
                t!("Đang chờ bạn đăng nhập…", "Waiting for you to sign in…"),
                13.0,
                500,
            )
            .color(MUTED),
        ])
        .h(Len::Px(36.0))],
        Setup::Failed(msg) => vec![setting(
            msg,
            "",
            button(t!("Thử lại", "Try again"), act(Do::CliSetupCheck)),
        )],
    }
}

fn provider_row(cx: &Cx, chat: &pilune_core::config::ChatConfig) -> N {
    use pilune_core::config::Provider;
    let label = t!("Nguồn", "Provider");
    let options: &[(&str, bool, Action)] = &[
        (
            "Claude Code",
            chat.provider == Provider::ClaudeCode,
            choose("chat", "provider", "claude_code"),
        ),
        (
            "Codex",
            chat.provider == Provider::Codex,
            choose("chat", "provider", "codex"),
        ),
        (
            "Antigravity",
            chat.provider == Provider::Antigravity,
            choose("chat", "provider", "antigravity"),
        ),
        (
            "Cursor",
            chat.provider == Provider::Cursor,
            choose("chat", "provider", "cursor"),
        ),
        (
            "Command Code",
            chat.provider == Provider::CommandCode,
            choose("chat", "provider", "command_code"),
        ),
        (
            t!("Khoá API", "API key"),
            chat.provider == Provider::ApiKey,
            choose("chat", "provider", "api_key"),
        ),
    ];
    // The choices leave no room for the label on the same line.
    let choices = segments(cx, label, options);
    let choices = if pilune_ui::layout(cx.ink, &choices, 1200., 48.).rect.w > full_w() - 28. {
        col([segments(cx, label, &options[..3]), segments(cx, label, &options[3..])]).gap(6.)
    } else {
        choices
    };
    col([text(label, 14.0, 600), choices]).gap(8.0).pad(15.0, 9.0, 13.0, 9.0).w(Len::Px(full_w()))
}

/// What Pilune can read from one AI app, with the sign-in when that is all it misses.
fn ai_app(cx: &Cx, tool: Tool, name: &str, missing: &str) -> N {
    let rows = || cx.app.quotas.iter().filter(move |q| q.tool == tool);
    let waiting = cx.app.quota_sign_in == Some(tool);
    let signed_out = rows().next().is_some() && rows().all(|q| q.state == QuotaState::NotSignedIn);
    let sub = if waiting {
        t!("Tiếp tục đăng nhập trong trình duyệt…", "Continue in your browser…")
    } else if rows().any(|q| !q.windows.is_empty()) {
        t!("Đang có số liệu", "Usage is showing")
    } else if signed_out && tool.signs_in() {
        t!("Đăng nhập một lần bằng trình duyệt để xem hạn mức", "Sign in once in your browser to see usage")
    } else if signed_out {
        t!("Chưa đăng nhập", "Signed out")
    } else {
        missing
    };
    let mut kids = vec![tool_badge(tool, false), words(name, sub)];
    if signed_out && tool.signs_in() && !waiting {
        kids.push(button(t!("Đăng nhập", "Sign in"), Action::QuotaSignIn(tool)));
    }
    line(kids).h(Len::Px(54.0))
}

fn ai(cx: &Cx, _s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let apps = group(
        t!("Ứng dụng AI trên máy này", "AI apps on this PC"),
        vec![
            ai_app(cx, Tool::Claude, "Claude", t!("Cài ứng dụng Claude rồi mở mục Code một lần", "Install the Claude app and open Code in it once")),
            ai_app(cx, Tool::Codex, "ChatGPT, Codex", t!("Cài ứng dụng ChatGPT rồi đăng nhập", "Install the ChatGPT app and sign in")),
            ai_app(cx, Tool::Antigravity, "Antigravity", t!("Mở ứng dụng Antigravity để đọc hạn mức", "Open the Antigravity app to read usage")),
        ],
    );
    let mut out = vec![apps, group(
        "",
        vec![
            toggle(
                cx,
                t!("Lấy số liệu AI từ T3 Code", "Get AI usage from T3 Code"),
                t!("Tắt thì hỏi thẳng Claude, ChatGPT và Antigravity", "When off, asks Claude, ChatGPT and Antigravity directly"),
                c.t3code.enabled,
                "t3code",
                "enabled",
            ),
            toggle(
                cx,
                t!("Hạn mức Cursor", "Cursor usage"),
                t!(
                    "Đọc file đăng nhập của Cursor trên máy này, chỉ gửi tới máy chủ Cursor",
                    "Reads Cursor's sign-in file on this PC and sends it only to Cursor"
                ),
                c.quota.cursor,
                "quota",
                "cursor",
            ),
            toggle(
                cx,
                t!("Hạn mức Command Code", "Command Code usage"),
                t!(
                    "Đọc file đăng nhập của Command Code trên máy này, chỉ gửi tới máy chủ Command Code",
                    "Reads Command Code's sign-in file on this PC and sends it only to Command Code"
                ),
                c.quota.command_code,
                "quota",
                "command_code",
            ),
            toggle(
                cx,
                t!("Hạn mức từ ứng dụng Antigravity", "Antigravity app usage"),
                t!("Hỏi ứng dụng Antigravity đang mở, không gửi gì ra ngoài", "Asks the open Antigravity app, nothing leaves this PC"),
                c.quota.antigravity_app,
                "quota",
                "antigravity_app",
            ),
        ],
    )];
    let hooks = &cx.app.coding.hooks;
    if !hooks.is_empty() {
        let rows = hooks.iter().map(|h| {
            let name = super::cards::tool_name(h.tool);
            line(vec![tool_badge(h.tool, false), words(name, ""), onoff(cx, name, h.on, act(Do::Tool(h.tool, !h.on)))]).h(Len::Px(48.0))
        });
        out.push(group((spec(159).title)(), rows.collect()));
    }
    out
}
fn mcp_profile_picks(picks: Vec<(&str, bool, Action)>) -> N {
    let room: f32 = full_w() - 30.0;
    let mut lines: Vec<Vec<N>> = vec![vec![]];
    let mut used = 0.0;
    for (label, on, action) in picks {
        let w = (label.chars().count() as f32 * 8.5 + 24.0).min(200.0);
        if used > 0.0 && used + w > room {
            lines.push(vec![]);
            used = 0.0;
        }
        used += w + 6.0;
        lines.last_mut().unwrap().push(
            row([ellipsis(label, 13.0, 600).color(if on { WHITE } else { MUTED })])
                .w(Len::Px(w))
                .h(Len::Px(28.0))
                .pad(8.0, 0.0, 8.0, 0.0)
                .center()
                .radius(8.0)
                .bg(WHITE.alpha(if on { 0.22 } else { 0.08 }))
                .button(label, action),
        );
    }
    col(lines.into_iter().map(|l| row(l).gap(6.0)).collect::<Vec<_>>()).gap(6.0).pad(15.0, 2.0, 13.0, 6.0).w(Len::Px(full_w()))
}

fn chat_mcp_rows(cx: &Cx, s: &Settings, chat: &pilune_core::config::ChatConfig) -> Vec<N> {
    let mut rows = vec![];
    if !chat.mcp_profile.is_empty() && !matches!(s.mcp, Some(Ok(_))) {
        rows.push(button(t!("Tắt MCP", "Turn off MCP"), act(Do::McpProfilePick(String::new()))));
    }
    let store = match &s.mcp {
        None => {
            rows.push(card_note(t!("Đang đọc…", "Reading…")));
            return rows;
        }
        Some(Err(e)) => {
            rows.push(setting(e, "", button(t!("Thử lại", "Retry"), act(Do::McpRetry))));
            return rows;
        }
        Some(Ok(store)) => store,
    };
    let picked = store.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(chat.mcp_profile.trim()));
    let mut picks = vec![(t!("Không", "None"), chat.mcp_profile.is_empty(), act(Do::McpProfilePick(String::new())))];
    picks.extend(store.profiles.iter().map(|p| {
        (p.name.as_str(), picked.is_some_and(|x| x.name == p.name), act(Do::McpProfilePick(p.name.clone())))
    }));
    rows.push(mcp_profile_picks(picks));
    if picked.is_none() && !chat.mcp_profile.is_empty() {
        rows.push(card_note(pilune_core::mcp::mcp_setup_error()));
    }
    let editing = |key: &str| s.editing == Some(Slot::Text("mcp".into(), key.into()));
    if editing("profile_new") || editing("profile_rename") {
        rows.push(typing(cx, s, t!("Tên hồ sơ", "Profile name"), false));
    } else {
        let mut tools = vec![button(t!("Tạo hồ sơ", "New profile"), act(Do::McpProfileNew))];
        if picked.is_some() {
            tools.push(button(t!("Đổi tên", "Rename"), act(Do::McpProfileRename)));
            tools.push(button(t!("Xoá hồ sơ", "Delete profile"), act(Do::McpProfileDelete)));
        }
        rows.push(line(tools));
    }
    if let Some(e) = s.mcp_err {
        rows.push(card_note(e));
    }
    for server in &store.servers {
        let mut tail = vec![];
        if s.mcp_remove_ask.as_ref() == Some(&server.name) {
            tail.push(button(t!("Xoá?", "Remove?"), act(Do::McpRemoveServerConfirm(server.name.clone()))));
            tail.push(button(t!("Thôi", "Cancel"), act(Do::Escape)));
        } else {
            if let Some(p) = picked {
                let on = p.servers.iter().any(|n| n.eq_ignore_ascii_case(&server.name));
                tail.push(onoff(cx, &server.name, on, act(Do::McpToggle(server.name.clone()))));
            }
            tail.push(
                row([icon("f-dismiss", 12.0).color(MUTED)])
                    .size(30.0, 30.0)
                    .center()
                    .radius(9.0)
                    .hover(CHIP)
                    .button(tf!("Bỏ {}", "Remove {}", server.name), act(Do::McpRemoveServer(server.name.clone()))),
            );
        }
        rows.push(setting(&server.name, &server.url, row(tail).gap(8.0)));
    }
    if s.mcp_draft.add_open {
        rows.extend(mcp_add_rows(cx, s));
    } else {
        let mut tools = vec![button(t!("Thêm máy chủ", "Add server"), act(Do::McpAddOpen))];
        if !s.mcp_import_open {
            tools.push(button(t!("Nhập từ công cụ khác", "Import from another tool"), act(Do::McpImport)));
        }
        rows.push(line(tools));
    }
    if s.mcp_import_open {
        match &s.mcp_import {
            None => rows.push(card_note(t!("Đang đọc…", "Reading…"))),
            Some(list) if list.is_empty() => rows.push(card_note(t!("Không tìm thấy máy chủ MCP nào.", "No MCP servers found."))),
            Some(list) => rows.extend(list.iter().map(|item| {
                let title = format!("{} · {}", item.name, item.source.label());
                match &item.server {
                    Some(_) if store.servers.iter().any(|s| s.name.eq_ignore_ascii_case(&item.name)) => {
                        setting(&title, t!("Đã có", "Already added"), row([])).opacity(0.55)
                    }
                    Some(server) => {
                        let mut about = server.url.clone();
                        if !item.secrets.is_empty() {
                            about = format!("{} · {about}", item.secrets.join(", "));
                        }
                        setting(&title, &about, button(t!("Thêm", "Add"), act(Do::McpImportAdd(item.source, item.name.clone()))))
                    }
                    None => setting(&title, item.reason.unwrap_or_default(), row([])).opacity(0.55),
                }
            })),
        }
    }
    if picked.is_some_and(|p| !p.servers.is_empty()) {
        rows.push(card_note(t!(
            "AI gọi được mọi công cụ của các máy chủ này mà không hỏi lại.",
            "The AI can call every tool of these servers without asking.",
        )));
        if chat.run_commands && picked.is_some_and(|p| store.servers.iter().any(|s|
            !s.secrets.is_empty() && p.servers.iter().any(|name| name.eq_ignore_ascii_case(&s.name)))) {
            rows.push(card_note(t!(
                "Tắt Chạy lệnh để dùng máy chủ có khoá.",
                "Turn off Run commands to use servers with keys."
            )));
        }
    }
    rows
}

fn mcp_add_rows(cx: &Cx, s: &Settings) -> Vec<N> {
    let d = &s.mcp_draft;
    let slot = |key: &str| Slot::Text("mcp".into(), key.into());
    let mut rows = vec![card_note(t!("Chỉ dùng địa chỉ công khai. Nhập khoá ở phần giá trị header.", "Use a public URL. Enter keys only as header values.")), editable(cx, s, t!("Tên máy chủ", "Server name"), &d.name, t!("Chữ, số, - và _", "Letters, digits, - and _"), slot("name"))];
    rows.extend(d.name_err.map(card_note));
    rows.push(editable(cx, s, t!("Địa chỉ HTTPS", "HTTPS URL"), &d.endpoint, "https://example.org/mcp", slot("endpoint")));
    rows.extend(d.endpoint_err.map(card_note));
    let kind = t!("Tên header", "Header name");
    for (i, key) in d.secret_names.iter().enumerate() {
        let (name, value) = (slot(&format!("kn:{i}")), Slot::Secret("mcp", format!("s:{i}")));
        rows.push(if s.editing.as_ref() == Some(&name) {
            typing(cx, s, kind, false)
        } else if s.editing.as_ref() == Some(&value) {
            typing(cx, s, t!("Giá trị", "Value"), true)
        } else {
            let state = if d.secrets.contains_key(&format!("s:{i}")) { t!("Đã nhập giá trị", "Value entered") } else { t!("Chưa có giá trị", "No value yet") };
            let tools = [button(t!("Tên", "Name"), act(Do::Edit(Some(name)))), button(t!("Giá trị", "Value"), act(Do::Edit(Some(value))))];
            setting(if key.is_empty() { kind } else { key }, state, row(tools).gap(8.0))
        });
        rows.extend(d.secret_err.filter(|(at, _)| *at == i).map(|(_, e)| card_note(e)));
    }
    rows.push(line(vec![
        button(t!("Thêm giá trị", "Add value"), act(Do::McpAddSecret)),
        button(t!("Lưu", "Save"), act(Do::McpAddSave)),
        button(t!("Thôi", "Cancel"), act(Do::McpAddCancel)),
    ]));
    rows
}

fn chat(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    use pilune_core::config::{Api, Provider};
    let chat = &c.chat;
    let field = |name, value: &str, hint, key: &str| editable(cx, s, name, value, hint, Slot::Text("chat".into(), key.into()));
    let mut rows = vec![
        toggle(
            cx,
            (spec(160).title)(),
            t!("Hội thoại chỉ nằm trong bộ nhớ Pilune và mất khi tắt ứng dụng.", "Chats stay in memory and disappear when Pilune exits."),
            chat.enabled,
            "chat",
            "enabled",
        ),
        field((spec(161).title)(), &chat.shortcut, t!("Để trống để tắt", "Blank for off"), "shortcut"),
        provider_row(cx, chat),
    ];
    if chat.provider == Provider::ClaudeCode {
        let mut models = vec![(t!("Mặc định", "Default"), chat.claude_model.is_empty(), choose("chat", "claude_model", ""))];
        for &id in pilune_core::ask::CLAUDE_CODE_MODELS {
            models.push((id, chat.claude_model == id, choose("chat", "claude_model", id)));
        }
        rows.push(setting("Model", "", segments(cx, "Model", &models)));
    } else if chat.provider == Provider::Codex {
        rows.push(toggle(cx, t!("Tìm trên web", "Search the web"), t!("Từ khoá và đường dẫn có thể được gửi ra ngoài.", "Searches and URLs may be shared externally."), chat.codex_web, "chat", "codex_web"));
        rows.push(field("Model", &chat.codex_model, t!("Mặc định của công cụ", "Tool default"), "codex_model"));
        if matches!(&s.editing, Some(Slot::Text(section, key)) if section == "chat" && key == "codex_model")
            && !s.text.trim().is_empty() && let Err(err) = pilune_core::ask::valid_cli_model_name(&s.text)
        {
            rows.push(card_note(err));
        }
    } else if chat.provider == Provider::Antigravity {
        rows.push(card_note(t!("Cài Antigravity CLI và đăng nhập bằng agy. Công cụ có thể lưu hội thoại.", "Install Antigravity CLI and sign in with agy. It may save chats.")));
    } else if chat.provider != Provider::ApiKey {
        if chat.provider == Provider::Cursor {
            rows.push(card_note(t!("Cursor tự lưu một bản cuộc trò chuyện trên máy này.", "Cursor keeps its own copy of the chat on this PC.")));
        }
        rows.push(card_note(t!("Pilune yêu cầu chế độ chỉ đọc nhưng không thể ngăn công cụ ghi tệp.", "Pilune requests read-only mode but cannot prevent file writes.")));
        rows.extend(cli_setup_rows(s, chat.provider));
        rows.extend(cli_model_rows(cx, s, chat));
    } else {
        rows.push(setting(
            t!("Kiểu API", "API type"),
            "",
            segments(
                cx,
                t!("Kiểu API", "API type"),
                &[
                    ("OpenAI", chat.api == Api::Openai, choose("chat", "api", "openai")),
                    ("Anthropic", chat.api == Api::Anthropic, choose("chat", "api", "anthropic")),
                ],
            ),
        ));
        rows.push(field((spec(164).title)(), &chat.address, t!("URL HTTPS đầy đủ, gồm cả đường dẫn", "Full HTTPS URL including path"), "address"));
        rows.push(field("Model", &chat.model, t!("Tên model", "Model"), "model"));
        if !chat.address.is_empty() {
            let slot = Slot::Secret("chat", chat.address.clone());
            rows.push(if s.editing.as_ref() == Some(&slot) {
                typing(cx, s, t!("Khoá API", "API key"), true)
            } else {
                setting(
                    t!("Khoá API", "API key"),
                    t!("Lưu riêng theo địa chỉ trong Windows", "Saved by URL in Windows"),
                    row([
                        button(t!("Xoá", "Delete"), act(Do::Forget("chat", chat.address.clone()))),
                        button(t!("Nhập khoá", "Enter key"), act(Do::Edit(Some(slot)))),
                    ])
                    .gap(6.0),
                )
            });
        }
    }
    rows.push(card_note(t!(
        "Khi gửi, nguồn AI nhận cả cuộc trò chuyện. Đổi cấu hình trò chuyện sẽ xoá cuộc hiện tại.",
        "Sending shares the full chat with the AI provider. Changing chat settings clears it."
    )));
    let mut out = vec![group(t!("Hỏi AI", "Ask AI"), rows)];
    if chat.provider == Provider::ClaudeCode {
        out.push(group(t!("Quyền của Claude Code", "Claude Code permissions"), vec![
            toggle(cx, (spec(201).title)(), t!("Nội dung tệp có thể được gửi cho Claude.", "Claude may receive file contents."), chat.read_files, "chat", "read_files"),
            toggle(cx, (spec(202).title)(), t!("Từ khoá và đường dẫn có thể được gửi ra ngoài.", "Searches and URLs may be shared externally."), chat.use_web, "chat", "use_web"),
            toggle(cx, (spec(203).title)(), t!("Claude có thể ghi đè tệp mà không hỏi lại.", "Claude can overwrite files without asking."), chat.edit_files, "chat", "edit_files"),
            toggle(cx, (spec(204).title)(), t!("Lệnh có mọi quyền của bạn, kể cả khi tắt các mục trên.", "Commands have your full access, even with the switches above off."), chat.run_commands, "chat", "run_commands"),
            folder_row((spec(205).title)(), &chat.folder, t!("Mặc định: một thư mục tạm", "Default: a temporary folder"), "chat"),
            card_note(t!("Thư mục chỉ là nơi bắt đầu, không giới hạn quyền truy cập.", "The working folder does not limit access.")),
        ]));
        out.push(group((spec(206).title)(), chat_mcp_rows(cx, s, chat)));
    }
    out
}
/// The switch of the GitHub widget.
fn github_group(cx: &Cx) -> N {
    let on = cx.app.config.github.enabled;
    group("", vec![toggle(cx, (spec(167).title)(), t!("Cần lệnh gh đã đăng nhập", "Sign in with gh first"), on, "github", "enabled")])
}

/// The addresses whose state Pilune watches.
fn sites_group(cx: &Cx, s: &Settings) -> N {
    let sites = &cx.app.config.sites.server;
    let sites: Vec<_> = sites.iter().map(|x| (x.name.clone(), x.url.clone(), act(Do::RemoveSite(x.url.clone())))).collect();
    group(
        t!("Server cần theo dõi", "Servers to monitor"),
        list(
            cx,
            s,
            &sites,
            t!("Thêm server", "Add server"),
            t!("Tên rồi tới địa chỉ, ví dụ api https://…", "Name and URL, e.g. api https://…"),
            Slot::Site,
        ),
    )
}

/// Commands of the user's own.
fn commands_group(cx: &Cx, s: &Settings) -> N {
    let mut rows = plain_list(
        cx,
        s,
        &cx.app.config.quick_commands.commands,
        "quick_commands",
        "commands",
        t!("Thêm lệnh", "Add command"),
        t!("Tên = lệnh, ví dụ Chạy dev = wt -d {project} npm run dev", "Name = command, e.g. Dev = wt -d {project} npm run dev"),
    );
    rows.push(card_note(t!(
        "Lệnh hiện trong tiện ích Nút nhanh. {project} là thư mục của dự án đang mở.",
        "Commands appear in Quick actions. {project} is the open project folder."
    )));
    group((spec(169).title)(), rows)
}

/// Programs to count as dev servers.
fn ports_group(cx: &Cx, s: &Settings) -> N {
    group(
        t!("Cổng dev hiện thêm", "More dev ports"),
        plain_list(
            cx,
            s,
            &cx.app.config.dev_ports.extra,
            "dev_ports",
            "extra",
            t!("Thêm chương trình", "Add program"),
            t!("Tên file exe, ví dụ caddy.exe", "File name, e.g. caddy.exe"),
        ),
    )
}

fn developer(cx: &Cx, s: &Settings) -> Vec<N> {
    let mut out = vec![github_group(cx), sites_group(cx, s), commands_group(cx, s)];
    advanced(s, &mut out, || vec![ports_group(cx, s)]);
    out
}

// ---- Lịch và thời tiết ----

fn clock_options(cx: &Cx) -> N {
    use pilune_core::config::DateStyle;
    let c = &cx.app.config.clock;
    let style = |name, value, key| (name, c.date == value, choose("clock", "date", key));
    group(
        t!("Đồng hồ trên thanh", "Bar clock"),
        vec![
            toggle(cx, (spec(120).title)(), t!("Hiện SA hoặc CH", "Show AM or PM"), c.twelve_hour, "clock", "twelve_hour"),
            toggle(cx, t!("Hiện giây", "Seconds"), "", c.seconds, "clock", "seconds"),
            toggle(cx, t!("Hiện thứ", "Weekday"), "", c.weekday, "clock", "weekday"),
            setting(
                t!("Cách viết ngày", "Date format"),
                "",
                segments(
                    cx,
                    t!("Ngày", "Date"),
                    &[
                        style(t!("26/12", "12/26"), DateStyle::Numeric, "numeric"),
                        style(t!("26 thg 12", "Dec 26"), DateStyle::Text, "text"),
                        style(t!("26/12/2026", "12/26/2026"), DateStyle::Year, "year"),
                    ],
                ),
            ),
            toggle(cx, (spec(124).title)(), t!("Giờ ở trên, ngày ở dưới", "Time above date"), c.two_lines, "clock", "two_lines"),
        ],
    )
}

fn clock(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config;
    let mut out = vec![clock_options(cx), group((spec(125).title)(), world_rows(cx, s))];

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![editable(cx, s, t!("Mẫu ngày riêng", "Custom date"), &c.clock.pattern, "%a %d/%m/%Y", Slot::Text("clock".into(), "pattern".into()))],
        )]
    });
    out
}
fn calendar(cx: &Cx, s: &Settings) -> Vec<N> {
    use pilune_core::widget::era::Era;
    let c = &cx.app.config;
    let calendars: Vec<_> = c
        .calendar
        .sources
        .iter()
        .map(|name| (name.clone(), t!("Địa chỉ đã lưu trong Windows", "URL saved in Windows").to_string(), act(Do::RemoveCalendar(name.clone()))))
        .collect();
    let week_start = |name, v: WeekStart, key| (name, c.calendar.week_start == v, choose("calendar", "week_start", key));
    let (era, both) = (c.calendar.mode.era(), c.calendar.mode.both());
    let mut rows = vec![
        setting((spec(208).title)(), t!("Áp dụng cho lịch, ô trong bảng và ngày trên pill", "For the calendar, home tile and date pill"), segments(cx, (spec(208).title)(), &[
            (t!("Dương lịch", "Gregorian"), era.is_none(), choose("calendar", "mode", "gregorian")),
            (t!("Jalali", "Jalali"), era == Some(Era::Jalali), choose("calendar", "mode", if both { "both" } else { "jalali" })),
            (t!("Hijri", "Hijri"), era == Some(Era::Hijri), choose("calendar", "mode", if both { "hijri_both" } else { "hijri" })),
        ])),
        toggle(cx, t!("Ngày âm lịch", "Lunar date"), "", c.calendar.lunar, "calendar", "lunar"),
        setting(
            (spec(128).title)(),
            t!("Áp cho lịch tháng, dải tuần và biểu đồ bảy ngày", "For month, week and seven-day charts"),
            segments(
                cx,
                (spec(128).title)(),
                &[
                    week_start(t!("Thứ Hai", "Monday"), WeekStart::Monday, "monday"),
                    week_start(t!("Chủ nhật", "Sunday"), WeekStart::Sunday, "sunday"),
                    week_start(t!("Thứ Bảy", "Saturday"), WeekStart::Saturday, "saturday"),
                ],
            ),
        ),
        toggle(cx, t!("Chuông nhắc họp", "Meeting chime"), "", c.calendar.chime, "calendar", "chime"),
        setting(
            t!("Nhắc trước (phút)", "First reminder (min)"),
            "",
            segments(
                cx,
                t!("Nhắc sớm", "First reminder"),
                &[(t!("Tắt", "Off"), 0), ("5", 5), ("10", 10), ("15", 15)]
                    .map(|(name, n)| (name, c.calendar.early_reminder == n, put("calendar", "early_reminder", Value::Int(n.into())))),
            ),
        ),
        setting(
            t!("Nhắc lần hai (phút)", "Second reminder (min)"),
            "",
            segments(
                cx,
                t!("Nhắc lần hai", "Second reminder"),
                &[(t!("Tắt", "Off"), 0), ("1", 1), ("2", 2), ("3", 3)]
                    .map(|(name, n)| (name, c.calendar.final_reminder == n, put("calendar", "final_reminder", Value::Int(n.into())))),
            ),
        ),
    ];
    if let Some(era) = era {
        let next = match (era, both) {
            (Era::Jalali, false) => "both",
            (Era::Jalali, true) => "jalali",
            (Era::Hijri, false) => "hijri_both",
            (Era::Hijri, true) => "hijri",
        };
        let name = t!("Kèm dương lịch", "Keep Gregorian dates");
        rows.insert(1, setting(name, t!("Hai ngày cạnh nhau, tháng theo dương lịch", "Both dates side by side, with Gregorian months"),
            onoff(cx, name, both, choose("calendar", "mode", next))));
        if both {
            rows.insert(2, toggle(cx, t!("Hiện ngày thứ hai trên thanh và pill", "Show the secondary date on the bar and pill"),
                "", c.calendar.secondary_on_bar, "calendar", "secondary_on_bar"));
        }
    }
    rows.extend(list(
        cx,
        s,
        &calendars,
        (spec(132).title)(),
        t!("Tên rồi tới địa chỉ, ví dụ Việc https://….ics", "Name and URL, e.g. Work https://….ics"),
        Slot::Calendar,
    ));
    vec![
        group(t!("Lịch", "Calendar"), rows),
        if cx.app.widgets.plugins.iter().any(|p| p.command == "pilune:caldav") {
            caldav_choices(cx, true)
        } else { blank(Len::Px(1.), 0.) },
        note(t!(
            "Google Lịch: Cài đặt, chọn lịch, chép Địa chỉ bí mật ở định dạng iCal. Outlook: Cài đặt, Lịch dùng chung, Phát hành lịch, chép liên kết ICS.",
            "Google Calendar settings > calendar > copy secret iCal address. Outlook settings > Shared calendars > Publish > copy ICS link."
        )),
        blank(Len::Px(1.0), 20.0),
        group(
            "",
            vec![setting(
                (spec(133).title)(),
                t!("Quản lý kỳ thanh toán và nhắc hạn", "Manage renewals and reminders"),
                button(t!("Mở", "Open"), Action::Open(pilune_core::widget::place("subscriptions"))),
            )],
        ),
    ]
}
fn mail_page(cx: &Cx, s: &Settings) -> Vec<N> {
    if s.mail.step != MailStep::List {
        return mail::wizard(cx, s);
    }
    vec![mail::accounts(cx, s), note(mail::privacy_note()).pad(4.0, 0.0, 4.0, 20.0)]
}
/// The feeds of the news widget.
fn news_group(cx: &Cx, s: &Settings) -> N {
    let c = &cx.app.config;
    group(
        (spec(136).title)(),
        plain_list(
            cx,
            s,
            &c.news.sources,
            "news",
            "sources",
            t!("Thêm trang", "Add feed"),
            t!("Dán liên kết RSS hoặc Atom, ví dụ https://hnrss.org/frontpage", "Paste an RSS or Atom link, e.g. https://hnrss.org/frontpage"),
        ),
    )
}

fn weather(cx: &Cx, s: &Settings) -> Vec<N> {
    vec![
        group(t!("Thời tiết", "Weather"), weather_rows(cx, s)),
        news_group(cx, s),
    ]
}

/// Các thành phố đã chọn, và khi đang thêm thì danh sách nơi khớp với chữ đang gõ, bấm là thêm.
fn world_rows(cx: &Cx, s: &Settings) -> Vec<N> {
    let chosen = &cx.app.config.world_clock.places;
    let items: Vec<_> = chosen
        .iter()
        .map(|name| {
            let sub = match city_now(cx.app, name) {
                Some(((h, m), about)) => format!("{} · {about}", cx.app.config.clock.hm(h, m)),
                None => t!("Không rõ múi giờ, bỏ đi rồi chọn lại", "Unknown zone. Remove and reselect").into(),
            };
            (name.clone(), sub, act(Do::Remove("world_clock".into(), "places".into(), name.clone())))
        })
        .collect();
    let mut rows = list(cx, s, &items, t!("Thêm thành phố", "Add city"), t!("Tên thành phố hoặc nước, ví dụ Paris, Đức", "City or country, e.g. Paris, Germany"), Slot::Zone);
    if s.editing != Some(Slot::Zone) {
        return rows;
    }
    let mut pick: Vec<N> = rows.pop().into_iter().collect();
    let hits = zones::search(&s.text, chosen);
    if hits.is_empty() {
        pick.push(note(t!("Chưa có nơi này. Thử một thành phố lớn cùng múi giờ, hoặc tên nước.", "Not found. Try a large city in the same zone or a country.")).pad(15.0, 2.0, 15.0, 10.0));
    }
    pick.extend(hits.into_iter().map(|city| {
        let ((h, m), about) = city_now(cx.app, city.name).unwrap_or_default();
        let time = col([text(cx.app.config.clock.hm(h, m), 14.0, 600), ellipsis(about, 13.0, 500).color(MUTED)]).align(Align::End);
        line(vec![words(zones::display_name(city.name), city.place), time])
            .h(Len::Px(52.0))
            .radius(10.0)
            .hover(HOVER)
            .button(tf!("Thêm {}", "Add {}", zones::display_name(city.name)), act(Do::Typed(city.name.into())))
    }));
    rows.push(col(pick).key(Key::of("zone-pick"), Motion::Slide));
    rows
}

// ---- Dọn RAM ----

/// What the clean up looks for.
fn sweep_group(cx: &Cx) -> N {
    let sweep = &cx.app.config.cleanup;
    let days =
        [("30", 30), ("60", 60), ("90", 90)].map(|(label, n)| (label, sweep.project_days == n, put("cleanup", "project_days", Value::Int(n.into()))));
    group(
        t!("Dọn máy", "Clean up PC"),
        vec![
            setting(
                t!("Quét file rác", "Scan junk"),
                t!("Cache, file tạm, thư mục build cũ", "Cache, temp files, old builds"),
                button(t!("Mở Dọn máy", "Clean up PC"), pilune_core::sweep::open()),
            ),
            setting(
                t!("Dự án coi là lâu không đụng", "Inactive projects"),
                t!("Số ngày không có thay đổi nào trong git", "Days without Git changes"),
                segments(cx, t!("Ngày", "Date"), &days),
            ),
        ],
    )
}

/// Folders the clean up leaves alone.
fn kept_folders(cx: &Cx) -> N {
    let sweep = &cx.app.config.cleanup;
    group(
        t!("Không dọn các thư mục này", "Exclude these folders"),
        folder_list(&sweep.ignored, "cleanup", "ignored"),
    )
}

/// When the numbers of the Computer cluster show, and above which value each of them counts as high.
fn meters_group(cx: &Cx, s: &Settings) -> N {
    use pilune_core::meters::{LIMITS, slot};
    let machine = &cx.app.config.machine;
    let mut rows = vec![toggle(
        cx,
        t!("Chỉ hiện khi cao", "Show only when high"),
        t!("Hiện sau 10 giây vượt ngưỡng, ẩn khi đã thấp hơn hẳn được 30 giây", "Appears after 10 seconds above the limit and leaves after 30 seconds well below it"),
        machine.only_high, "machine", "only_high",
    )];
    if machine.only_high {
        for (part, _) in cx.app.bar_parts("machine").into_iter().filter(|p| p.1) {
            let at = slot(part);
            let value = s.meter_high.filter(|m| usize::from(m.0) == at).map_or(machine.limits()[at], |m| m.1);
            let name = super::cards::part_name(part);
            let bar = track(name, value, *LIMITS.start(), *LIMITS.end(), cx.theme().accent)
                .drag(at as u64, 10., |slot, f| act(Do::MeterHigh(slot as u8, 50 + (f * 45.).round() as u8)))
                .on(Gesture::DragEnd, act(Do::FinishSize))
                .key(Key::at("meter-high", at), Motion::Slide);
            let num = row([text(format!("{value}%"), 12.5, 600).color(MUTED)]).w(Len::Px(46.)).justify(Align::End);
            rows.push(setting(name, "", row([bar, num]).gap(6.).align(Align::Center)));
        }
    }
    group(t!("Khi nào hiện", "When to show"), rows)
}

/// How RAM is freed.
fn ram_group(cx: &Cx) -> N {
    let c = &cx.app.config.ram;
    group(
        t!("Dọn RAM", "Free up RAM"),
        vec![setting(
            t!("Tự dọn khi RAM vượt 90%", "Auto-clean above 90% RAM"),
            t!("Luôn bỏ qua hai vùng dễ làm khựng máy", "Always skip areas that may cause lag"),
            onoff(cx, t!("Tự dọn", "Auto-clean"), c.auto, Action::AutoClean(!c.auto)),
        )],
    )
}

fn memory(cx: &Cx, s: &Settings) -> Vec<N> {
    let c = &cx.app.config.ram;
    let zones =
        super::cards::zones().map(|(z, name, about)| setting(name, about, onoff(cx, name, c.zones.contains(&(z as u8)), Action::ZoneToggle(z))));
    let mut out = vec![
        sweep_group(cx),
        kept_folders(cx),
        ram_group(cx),
    ];
    advanced(s, &mut out, || {
        vec![
            group(t!("Vùng dọn", "Areas"), zones.into()),
            group(
                t!("Không đụng tới các app này", "Exclude these apps"),
                plain_list(
                    cx,
                    s,
                    &c.excluded,
                    "ram",
                    "excluded",
                    t!("Thêm app", "Add app"),
                    t!("Tên file exe, ví dụ obs64.exe", "File name, e.g. obs64.exe"),
                ),
            ),
        ]
    });
    out
}

// ---- Riêng tư ----

fn connections(cx: &Cx) -> Vec<(String, String)> {
    let c = &cx.app.config;
    let placed = |id: &str| cx.app.side_of(id).is_some() || cx.app.tile_page(id).is_some();
    let mut rows: Vec<(String, String)> = vec![];
    let mut add = |on: bool, name: &str, what: &str| {
        if on {
            rows.push((name.into(), what.into()));
        }
    };
    add(c.chat.enabled, t!("Trò chuyện", "Chat"), t!("Gửi hội thoại tới nguồn đã chọn khi bạn bấm Gửi", "Send the chat to your provider on Send"));
    add(
        true,
        t!("Hạn mức AI", "AI usage"),
        t!(
            "Do chính Claude Code, Codex, Antigravity hoặc T3 Code hỏi hãng của nó",
            "Claude Code, Codex, Antigravity or T3 Code queries its provider"
        ),
    );
    add(
        c.discord.enabled,
        t!("Phòng thoại Discord", "Discord voice"),
        t!("discord.com để đăng nhập, cdn.discordapp.com để tải avatar", "discord.com to sign in, cdn.discordapp.com for avatars"),
    );
    add(c.music.lyrics, t!("Lời bài hát", "Lyrics"), t!("Better Lyrics nhận tên bài, ca sĩ, thời lượng và album. LRCLIB không nhận album.", "Better Lyrics receives title, artist, length and album. LRCLIB receives the first three on fallback."));
    add(
        c.music.motion_cover,
        t!("Bìa album động", "Animated art"),
        t!(
            "itunes.apple.com, music.apple.com: gửi tên ca sĩ, album và bài hát khi có album mới",
            "itunes.apple.com and music.apple.com get artist, album and song on album change"
        ),
    );
    add(!c.sites.server.is_empty(), t!("Theo dõi server", "Monitor servers"), t!("Các địa chỉ bạn thêm, mỗi phút một lần", "Your URLs every minute"));
    add(!c.calendar.sources.is_empty(), t!("Lịch", "Calendar"), t!("Địa chỉ của từng lịch, 15 phút một lần", "Each calendar URL every 15 min"));
    let mut mail_hosts: Vec<String> = c
        .mail
        .accounts
        .iter()
        .filter_map(|e| match pilune_core::widget::mail::parse_box(e) {
            pilune_core::widget::mail::ParseBox::Ok(spec) => Some(match spec.host.as_str() {
                pilune_core::widget::mail::GOOGLE => "gmail.googleapis.com".into(),
                pilune_core::widget::mail::MICROSOFT => "graph.microsoft.com".into(),
                host if host.contains(':') => host.into(),
                host => format!("{host}:993"),
            }),
            _ => None,
        })
        .collect();
    mail_hosts.sort();
    mail_hosts.dedup();
    add(
        placed("mail") && !mail_hosts.is_empty(),
        t!("Thư", "Mail"),
        &tf!("{}, 5 phút một lần", "{} every 5 min", mail_hosts.join(", ")),
    );
    add(
        c.updates.auto && cx.app.update != Update::NotInstalled,
        t!("Tự cập nhật", "Automatic updates"),
        t!("github.com, mỗi ngày một lần, không gửi gì về bạn", "github.com once a day, nothing about you is sent"),
    );
    for i in ALL.iter().filter(|i| !i.net.is_empty()) {
        let on = match i.id {
            // Listed above.
            "calendar" | "server" | "mail" | "discord" => false,
            // Settings opens the gallery without a widget.
            "wallpaper" => true,
            "github" => c.github.enabled && placed(i.id),
            "weather" | "air_quality" | "sun" => placed(i.id) && c.weather.enabled(),
            _ => placed(i.id),
        };
        add(on, i.name, i.net);
    }
    for p in cx.app.widgets.plugins.iter().filter(|p| placed(p.id)) {
        add(true, &p.name, &reach(p));
    }
    rows
}

fn privacy(cx: &Cx) -> Vec<N> {
    let c = &cx.app.config;
    let rows = connections(cx);
    let hide = t!("Ẩn Pilune khi chia sẻ màn hình", "Hide Pilune when sharing your screen");
    vec![
        group(t!("Màn hình", "Display"), vec![setting(
            hide,
            t!("Pilune cũng sẽ ẩn trong video quay màn hình và ảnh chụp màn hình.", "This also hides Pilune in screen recordings and screenshots."),
            onoff(cx, hide, c.screenshot.hide_pilune, put("screenshot", "hide_pilune", Value::Bool(!c.screenshot.hide_pilune))),
        )]),
        note(t!(
            "Pilune không có thống kê sử dụng và không gửi gì về cho người làm ra nó. Dưới đây là mọi nơi đang được hỏi, theo đúng những gì bạn đang bật.",
            "Pilune collects no usage statistics and sends nothing to its developers. These are all destinations for your current settings."
        ))
        .pad(4.0, 0.0, 4.0, 20.0),
        group((spec(186).title)(), rows.iter().map(|(a, b)| line(vec![words(a, b)]).h(Len::Px(52.0))).collect()),
        group(
            t!("Lịch sử tác vụ", "Task history"),
            vec![
                setting(
                    t!("Ghi lịch sử tác vụ", "Record task history"),
                    t!(
                        "Chỉ lưu tên app và số liệu CPU, RAM, ổ đĩa, GPU mỗi phút trên máy này (tối đa 30 ngày)",
                        "App names and CPU, RAM, disk and GPU stats per minute, local for up to 30 days"
                    ),
                    onoff(
                        cx,
                        t!("Ghi lịch sử tác vụ", "Record task history"),
                        c.task_manager.history,
                        put("task_manager", "history", Value::Bool(!c.task_manager.history)),
                    ),
                ),
                setting(
                    t!("Xoá lịch sử tác vụ", "Clear task history"),
                    t!("Xoá toàn bộ dữ liệu lịch sử đã ghi trên máy này", "Delete all task history on this PC"),
                    button(t!("Xoá lịch sử", "Clear history"), Action::TaskMgr(pilune_core::taskmgr::Do::ClearHistory)),
                ),
            ],
        ),
        note(pilune_core::widget::mail::read_only_note()).pad(4.0, 0.0, 4.0, 20.0),
        group(
            t!("Dữ liệu lưu trên máy", "Local data"),
            vec![setting(
                t!("Bộ nhớ đệm bìa động", "Animated art cache"),
                t!(
                    "Lưu tối đa 200 MB tại máy này, nhớ album không có bìa động trong 7 ngày",
                    "Store up to 200 MB locally. Remember missing artwork for 7 days"
                ),
                button(t!("Xoá bộ nhớ đệm", "Clear cache"), act(Do::ClearArtworkCache)),
            )],
        ),
        note(t!(
            "Thông báo, mã đăng nhập, kho tạm, tiêu đề thư và những gì gõ vào Đồ nghề chỉ nằm trong RAM. Khoá API, địa chỉ lịch và mật khẩu ứng dụng thư nằm trong Credential Manager của Windows.",
            "Notifications, sign-in codes, clipboard, mail subjects and Tools input stay in RAM. Windows Credential Manager stores API keys, calendar URLs and mail app passwords."
        ))
        .pad(4.0, 0.0, 4.0, 20.0),
    ]
}
fn backup(cx: &Cx, s: &Settings) -> Vec<N> {
    let mut transfer = vec![
        setting(
            t!("Xuất cấu hình", "Export settings"),
            t!(
                "Lưu ra file .pilune, tự bỏ địa chỉ thư, đường dẫn riêng và không kèm khoá bí mật",
                "Save a .pilune file without email addresses, private paths or secrets"
            ),
            button(t!("Xuất cấu hình", "Export settings"), act(Do::ExportConfig)),
        ),
        setting(
            t!("Nhập cấu hình", "Import settings"),
            t!(
                "Kiểm tra trước, giữ bản cũ thành config.before-import.toml và áp dụng ngay",
                "Validate, back up to config.before-import.toml and apply immediately"
            ),
            button(t!("Nhập cấu hình", "Import settings"), act(Do::ImportConfig)),
        ),
    ];
    if let Some((msg, is_err)) = &s.io_note {
        transfer.push(
            Node::new(Kind::Text(msg.clone(), TextStyle { lines: 5, line: 1.4, ..TextStyle::new(13.0, 500) }))
                .color(if *is_err { WARN } else { MUTED })
                .w(Len::Px(full_w() - 30.0))
                .pad(15.0, 4.0, 15.0, 8.0),
        );
    }
    let mut out = vec![
        group(t!("Mang cấu hình sang máy khác", "Transfer settings"), transfer),
        group(
            t!("Đặt lại từ đầu", "Reset settings"),
            if let Some(keys) = cx.app.settings.as_ref().and_then(|s| s.reset) {
                vec![
                    card_note(t!(
                        "Pilune sẽ sao lưu cấu hình rồi đặt lại giao diện, phím tắt, bố cục và kết nối. Ghi chú, lịch sử, kịch bản và ảnh vẫn còn.",
                        "Pilune will back up settings and reset appearance, shortcuts, layout and connections. Notes, history, scripts and images stay."
                    )),
                    setting(
                        t!("Xoá cả khoá đăng nhập Pilune", "Delete Pilune credentials too"),
                        t!("Gồm khoá API và địa chỉ lịch. Không thể hoàn tác.", "Includes API keys and calendar URLs. This cannot be undone."),
                        onoff(cx, t!("Xoá khoá", "Delete credentials"), keys, act(Do::Reset(Some(!keys)))),
                    ),
                    row([button(t!("Huỷ", "Cancel"), act(Do::Reset(None))), button(t!("Xác nhận đặt lại", "Confirm reset"), act(Do::ConfirmReset))])
                        .gap(10.)
                        .pad(15., 4., 15., 10.),
                ]
            } else {
                vec![setting(
                    t!("Đưa mọi cài đặt về mặc định", "Restore all defaults"),
                    t!("Pilune sao lưu cấu hình trước và hỏi lại một lần", "Pilune backs up your settings first and asks once more"),
                    button(t!("Đặt lại từ đầu", "Reset settings"), act(Do::Reset(Some(false)))),
                )]
            },
        ),
    ];

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![setting(
                (spec(192).title)(),
                t!("Mọi cài đặt ở đây đều nằm trong file này, sửa tay cũng được", "All settings live here. You can edit them manually"),
                button(t!("Mở", "Open"), Action::OpenConfig),
            )],
        )]
    });
    out
}
fn startup(cx: &Cx, s: &Settings) -> Vec<N> {
    let app = cx.app;
    let c = &app.config.ram;
    let mut out = vec![group(
        "",
        vec![
            setting(
                t!("Chạy cùng Windows", "Start with Windows"),
                t!("Mở ngay khi bạn đăng nhập", "Opens as soon as you sign in"),
                onoff(cx, t!("Chạy cùng Windows", "Start with Windows"), app.autostart, Action::Autostart(!app.autostart)),
            ),
            setting(
                (spec(177).title)(),
                if app.taskbar_shown {
                    t!("Đang hiện", "Visible")
                } else {
                    t!("Đang ẩn, thoát Pilune thì tự hiện lại", "Hidden until Pilune exits")
                },
                button(if app.taskbar_shown { t!("Ẩn đi", "Hide") } else { t!("Hiện lại", "Restore") }, Action::ShowTaskbar),
            ),
            admin_switch(cx),
            setting(
                t!("Thoát Pilune", "Exit Pilune"),
                t!("Taskbar của Windows trở lại ngay", "Restore Windows taskbar now"),
                button(t!("Thoát", "Exit"), Action::Quit),
            ),
        ],
    )];

    advanced(s, &mut out, || {
        vec![group(
            "",
            vec![toggle(
                cx,
                t!("Cho phần Windows đã thay nằm im", "Pause replaced Windows tools"),
                t!(
                    "Đặt chế độ tiết kiệm cho Start, Tìm kiếm và Widgets khi Pilune đang ẩn taskbar",
                    "Use efficiency mode for Start, Search and Widgets while the taskbar is hidden"
                ),
                c.quiet_windows,
                "ram",
                "quiet_windows",
            )],
        )]
    });
    out
}
fn about(cx: &Cx, s: &Settings) -> Vec<N> {
    let app = cx.app;
    let title = t!("Có gì mới", "What's new");
    let language = t!("Ghi chú phiên bản bằng tiếng Anh", "Release notes in English");
    if s.release_notes {
        let mut rows = vec![setting(language, env!("CARGO_PKG_VERSION"),
            button(t!("Quay lại", "Back"), act(Do::Open(Tab::About))))];
        rows.extend(include_str!(concat!(env!("OUT_DIR"), "/notes.txt")).lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| card_note(line.strip_prefix("- ").map_or(line.into(), |text| format!("•  {text}")))));
        return vec![group(title, rows)];
    }
vec![
group("",vec![
                setting(title, language, button(t!("Xem", "View"), act(Do::ReleaseNotes(true)))),
                update_row(app),
                toggle(cx, t!("Tự cập nhật", "Update automatically"), t!("Mỗi ngày hỏi GitHub một lần", "Asks GitHub once a day"), app.config.updates.auto, "updates", "auto"),
                setting(
                    t!("Báo lỗi", "Bug report"),
                    s.diagnostics_note.unwrap_or(t!("Thông tin máy và mã lỗi. Không tự gửi.", "System details and error codes. Nothing is sent.")),
                    button(t!("Chép thông tin báo lỗi", "Copy bug report details"), act(Do::CopyDiagnostics)),
                ),
                line(vec![words("Pilune", &tf!("Bản {}", "Version {}", env!("CARGO_PKG_VERSION"))), button(t!("Mã nguồn mở đã dùng", "Open source credits"), Action::OpenLicenses)]).h(Len::Px(58.0)),
]),

]

}

// ---- Giới thiệu ----

fn update_row(app: &pilune_core::app::App) -> N {
    let right = match &app.update {
        Update::Ready(_) => button(t!("Cập nhật ngay", "Update now"), Action::InstallUpdate),
        Update::NotInstalled => blank(Len::Px(1.0), 1.0),
        state if state.busy() => blank(Len::Px(1.0), 1.0),
        _ => button(t!("Tìm bản mới", "Check for updates"), Action::CheckUpdate),
    };
    let version = env!("CARGO_PKG_VERSION");
    if app.update == Update::NotInstalled {
        return setting(&format!("Pilune {version}"), &app.update.text(), right);
    }
    let auto = if app.config.updates.auto {
        t!("Tự động cập nhật", "Automatic updates on")
    } else {
        t!("Đã tắt tự cập nhật", "Automatic updates off")
    };
    let now = app.unix();
    let checked = match app.update_checked.filter(|&at| at <= now) {
        Some(at) => tf!("Đã kiểm tra {}", "Last checked {}", pilune_core::fmt::ago(at, now)),
        None => t!("Chưa kiểm tra", "Not checked yet").into(),
    };
    let status = if let Some(at) = app.update_retry.filter(|&at| at > now) {
        let time = pilune_core::fmt::reset_time(&app.clock, &app.config.clock, at.saturating_add(59));
        tf!("GitHub giới hạn yêu cầu. Thử lại lúc {time}", "GitHub rate limit. Try again at {time}")
    } else {
        app.update.text()
    };
    let info = col([
        ellipsis(format!("Pilune {version} · {auto}"), 14.0, 600),
        ellipsis(&status, 13.0, 500),
        ellipsis(&checked, 13.0, 500).color(MUTED),
    ]).grow();
    line(vec![info, right]).h(Len::Px(74.0))
}

#[test]
fn diagnostics_button_requests_a_report_only_on_click() {
    use pilune_core::msg::{Effect, Msg};
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    fn count(node: &N) -> usize {
        let buttons = node.on.iter().filter(|(_, a)| *a == act(Do::CopyDiagnostics)).count();
        buttons
            + match &node.kind {
                Kind::Row(v) | Kind::Col(v) | Kind::Stack(v) => v.iter().map(count).sum(),
                _ => 0,
            }
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    let requested = |e: &Effect| matches!(e, Effect::Settings(pilune_core::settings::Ask::CopyDiagnostics));
    assert!(!app.on(1, Msg::Do(0, act(Do::Open(Tab::About)))).iter().any(requested));
    let cx = Cx::new(&app, 0, &ink);
    let page = settings(&cx, app.settings.as_ref().unwrap());
    assert_eq!(count(&page), 1);
    if let Some(path) = std::env::var_os("PILUNE_DIAGNOSTICS_PNG") {
        let (w, h) = window_size(&cx);
        let laid = layout(&ink, &page, w, h);
        save_png(&paint(&ink, &page, &laid, 1.), std::path::Path::new(&path)).unwrap();
    }
    assert!(app.on(2, Msg::Do(0, act(Do::CopyDiagnostics))).iter().any(requested));
}

#[test]
fn privacy_lists_the_connections_of_pill_tiles_once() {
    let ink = pilune_ui::Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| pilune_ui::sample_pic(&ink, name));
    app.config.bar.left.clear();
    app.config.bar.right.clear();
    app.config.discord.enabled = true;
    app.config.weather.place = "Paris".into();
    app.config.pill.tiles = vec!["weather".into(), "news".into(), "discord".into()];
    let hosts = |app: &pilune_core::app::App| connections(&Cx::new(app, 0, &ink)).into_iter().map(|r| r.1).collect::<Vec<_>>();
    let on = hosts(&app);
    assert_eq!(on.iter().filter(|h| h.contains("api.open-meteo.com")).count(), 1);
    assert_eq!(on.iter().filter(|h| h.contains("cdn.discordapp.com")).count(), 1);
    assert!(on.iter().any(|h| h.as_str() == pilune_core::widget::find("news").unwrap().net));
    app.config.pill.tiles.clear();
    assert!(!hosts(&app).iter().any(|h| h.contains("open-meteo")));
}

#[test]
fn monitor_choices_follow_device_and_hide_for_one_screen() {
    use pilune_core::{data::MonitorInfo, sample};
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    app.monitor_keys = vec!["ma".into(), "mb".into(), "mc".into()];
    app.config.bar.hidden_screens = vec!["mb".into()];
    assert!(!app.bar_enabled(1));
    app.monitor_keys.swap(1, 2);
    assert!(!app.bar_enabled(2));
    assert!(app.bar_enabled(1));
    app.config.bar.hidden_screens.clear();
    app.monitors.clear();
    for (i, (x, y, w, h)) in [(0, 0, 1920, 1080), (-1280, 0, 1280, 1024), (400, -900, 1600, 900)].into_iter().enumerate() {
        app.monitors.push(MonitorInfo { rect: Rect { x, y, w, h }, scale: 1., hz: 60 });
        let cx = Cx::new(&app, 0, &ink);
        let s = Settings { display: i, tab: Tab::Look, ..Default::default() };
        let options = monitor_options(&cx, &s);
        assert_eq!(options.is_some(), i != 0);
        let node = options.unwrap_or_else(|| super::settings::settings(&cx, &s)).bg(cx.theme().deep);
        let laid = layout(&ink, &node, 900., 900.);
        if let Some(dir) = std::env::var_os("PILUNE_31") {
            let path = std::path::Path::new(&dir).join(format!("31c-screen-{}.png", i + 1));
            save_png(&paint(&ink, &node, &laid, 1.), &path).unwrap();
        }
    }
    // The bar stays on the second display only, and the map marks that one.
    app.config.bar.hidden_screens = vec!["ma".into()];
    app.monitors.truncate(2);
    assert_eq!((app.has_bar(0), app.has_bar(1)), (false, true));
    let cx = Cx::new(&app, 0, &ink);
    let node = monitor_options(&cx, &Settings { display: 1, tab: Tab::Displays, ..Default::default() }).unwrap().bg(cx.theme().deep);
    let laid = layout(&ink, &node, 900., 900.);
    if let Some(dir) = std::env::var_os("PILUNE_31") {
        save_png(&paint(&ink, &node, &laid, 1.5), &std::path::Path::new(&dir).join("31c-only-2.png")).unwrap();
    }
}

#[test]
fn style_slider_and_search_at_both_edges() {
    use pilune_core::config::Edge;
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.config.start.search_engines.push("vd Ví dụ https://example.org/?q={}".into());
    app.config.bar.gap = 18;
    app.config.bar.shadow = 35;
    for (edge, label) in [(Edge::Top, "top"), (Edge::Bottom, "bottom")] {
        app.config.bar.position = edge;
        let cx = Cx::new(&app, 0, &ink);
        let sliders = group("Kích thước và tự ẩn", vec![style_slider(&cx, true), style_slider(&cx, false)]);
        let node = col([search_engines(&cx, &Settings::default(), false), search_engines(&cx, &Settings::default(), true), sliders]).gap(12.).bg(cx.theme().deep);
        let laid = layout(&ink, &node, full_w(), 900.);
        assert!(laid.rect.h > 450.);
        if let Some(dir) = std::env::var_os("PILUNE_31") {
            for pct in [100, 150] {
                let path = std::path::Path::new(&dir).join(format!("08-09-{label}-{pct}.png"));
                save_png(&paint(&ink, &node, &laid, pct as f32 / 100.), &path).unwrap();
            }
        }
    }
}

#[test]
fn ask_ai_pictures() {
    if std::env::var_os("PILUNE_OUT").is_none() { return; }
    if std::env::var_os("PILUNE_ASK_PICTURES").is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "view::settings::ask_ai_pictures"])
            .env("PILUNE_ASK_PICTURES", "1")
            .status().unwrap().success());
        return;
    }
    use pilune_core::config::Provider;
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let dir = std::path::PathBuf::from(std::env::var_os("PILUNE_OUT").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.config.bar.round_window_corners = true;
    let cx = Cx::new(&app, 0, &ink);
    let node = bar_style(&cx, &Settings::default())[0].clone().bg(cx.theme().deep).color(WHITE);
    let laid = layout(&ink, &node, page_w(), 1200.);
    save_png(&paint(&ink, &node, &laid, 1.), &dir.join("corner-settings.png")).unwrap();
    app.config.chat.enabled = true;
    app.config.chat.claude_model = "sonnet".into();
    app.config.chat.codex_model = "example-model".into();
    for lang in ["vi", "en"] {
        pilune_core::lang::set_english(lang == "en");
        for (name, provider) in [("claude", Provider::ClaudeCode), ("codex", Provider::Codex), ("api", Provider::ApiKey)] {
            app.config.chat.provider = provider;
            let cx = Cx::new(&app, 0, &ink);
            let mut s = Settings {
                tab: Tab::Chat,
                mcp: Some(Ok(pilune_core::mcp::Store {
                    profiles: vec![pilune_core::mcp::Profile { name: "Work".into(), servers: vec![] }],
                    servers: vec![pilune_core::mcp::Server { name: "Docs".into(), url: "https://example.org/mcp".into(), secrets: vec![] }],
                })),
                ..Default::default()
            };
            let node = col(chat(&cx, &s)).gap(12.).pad(20., 16., 20., 16.).bg(cx.theme().deep).color(WHITE);
            let laid = layout(&ink, &node, full_w() + 40., 1800.);
            save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("{name}-{lang}.png"))).unwrap();
            if provider == Provider::ClaudeCode {
                s.mcp_draft.add_open = true;
                s.mcp_draft.secret_names.push("Authorization".into());
                let node = col(chat_mcp_rows(&cx, &s, &app.config.chat)).pad(20., 16., 20., 16.).bg(cx.theme().deep).color(WHITE);
                let laid = layout(&ink, &node, full_w() + 40., 1200.);
                save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("mcp-{lang}.png"))).unwrap();
            }
            let panel = super::ask::panel(&cx);
            let laid = layout(&ink, &panel, 1024., 1200.);
            save_png(&paint(&ink, &panel, &laid, 1.), &dir.join(format!("chat-{name}-{lang}.png"))).unwrap();
        }
    }
}

#[test]
fn capture_rows_show_the_folder_and_pictures() {
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    fn says(n: &N, want: &str) -> bool {
        match &n.kind {
            Kind::Text(s, _) => s == want,
            Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().any(|n| says(n, want)),
            _ => false,
        }
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.config.screenshot.folder = r"D:\Pictures\Screenshots".into();
    let page = |app: &_| col(capture(&Cx::new(app, 0, &ink), &Settings { tab: Tab::Capture, ..Default::default() }));
    assert!(says(&page(&app), r"D:\Pictures\Screenshots") && says(&page(&app), "Win+Shift+S") && says(&page(&app), "Win+Shift+R"));
    let Some(dir) = std::env::var_os("PILUNE_OUT").map(std::path::PathBuf::from) else { return };
    for lang in ["de", "ru", "vi"] {
        pilune_core::lang::set(lang);
        let node = page(&app).pad(20., 16., 20., 0.).bg(Color::rgb(0x162035)).color(WHITE);
        let laid = layout(&ink, &node, full_w() + 40., 1600.);
        save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("capture-{lang}.png"))).unwrap();
    }
}

#[test]
fn terminal_pictures() {
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let Some(dir) = std::env::var_os("PILUNE_OUT") else { return };
    // Đổi ngôn ngữ trong tiến trình thử riêng để không ảnh hưởng bài khác.
    if std::env::var_os("PILUNE_TERM_PICTURES").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "view::settings::terminal_pictures"])
                .env("PILUNE_TERM_PICTURES", "1")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.terminal_shells = Some(vec!["git-bash".into(), "wsl".into()]);
    for en in [false, true] {
        pilune_core::lang::set_english(en);
        let cx = Cx::new(&app, 0, &ink);
        let node = col(terminal(&cx, &Settings { advanced: true, ..Default::default() })).pad(20., 16., 20., 0.).bg(cx.theme().deep).color(WHITE);
        let laid = layout(&ink, &node, full_w() + 40., 900.);
        let lang = if en { "en" } else { "vi" };
        save_png(&paint(&ink, &node, &laid, 1.), &std::path::Path::new(&dir).join(format!("settings-{lang}.png"))).unwrap();
        // Cuộn khung nội dung đến nhóm Terminal, giữ nguyên đầu trang và thanh bên.
        fn shift(node: &mut pilune_ui::Laid, dy: f32) {
            node.rect.y += dy;
            for child in &mut node.kids {
                shift(child, dy);
            }
        }
        let page = settings(&cx, &Settings { tab: Tab::Terminal, ..Default::default() });
        let (w, h) = window_size(&cx);
        let mut layout = layout(&ink, &page, w, h);
        let body = &mut layout.kids[1].kids[1];
        let dy = body.rect.y + 12. - body.kids[0].rect.y;
        for group in &mut body.kids {
            shift(group, dy);
        }
        let path = std::path::Path::new(&dir).join(format!("page-{lang}.png"));
        save_png(&paint(&ink, &page, &layout, 1.), &path).unwrap();
        super::term::tests::prompts_and_admin();
    }
}

#[test]
#[ignore = "Xuất ảnh từ dữ liệu mẫu"]
fn focus_pictures() {
    use pilune_core::{
        focus::{Record, day},
        msg::{Msg, Page},
    };
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let dir = std::path::PathBuf::from(std::env::var_os("PILUNE_OUT").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let ink = Ink::new().unwrap();
    for en in [false, true] {
        pilune_core::lang::set_english(en);
        let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
        app.saved.timer = None;
        let today = day(&app.clock);
        let f = app.saved.focus.get_or_insert_default();
        f.sites.push("example.org".into());
        f.breaks = true;
        for (i, m) in [50, 25, 65, 0, 30, 90, 45].into_iter().enumerate() {
            f.history.push(Record {
                start: 0,
                day: today - 6 + i as i64,
                seconds: m * 60,
                task: None,
                completed: true,
            });
        }
        let draw = |node: N, name: &str| {
            let l = layout(&ink, &node, 920., 1000.);
            let lang = if en { "en" } else { "vi" };
            save_png(&paint(&ink, &node, &l, 1.), &dir.join(format!("{name}-{lang}.png"))).unwrap();
        };
        let cx = Cx::new(&app, 0, &ink);
        draw(super::panel::panel(&cx, Page::Focus), "focus");
        draw(super::panel::panel(&cx, Page::Todos), "todos");
        if !en {
            for (page, name) in [(Page::Todos, "board-tasks"), (Page::Focus, "board-focus")] {
                let node = col([super::panel::panel(&cx, page)]).pad(24., 10., 24., 10.);
                let l = layout(&ink, &node, 486., 1000.);
                save_png(&paint(&ink, &node, &l, 1.), &dir.join(format!("{name}-focus.png"))).unwrap();
            }
        }
        draw(
            focus_rules(&cx, &Settings::default())
                .pad(20., 16., 20., 16.)
                .bg(cx.theme().deep)
                .color(WHITE),
            "rules",
        );
        let id = app.saved.todos[0].id;
        app.on(app.now, Msg::Do(0, Action::FocusTodo(id)));
        let cx = Cx::new(&app, 0, &ink);
        draw(super::panel::panel(&cx, Page::Focus), "running");
        draw(super::pill::pill_body(&cx), "pill");
        let session = app.focus.as_ref().unwrap();
        let probe = pilune_core::focus::Probe {
            window: 17,
            request: session.request,
            session: session.at,
        };
        app.on(
            app.now,
            Msg::Event(pilune_core::msg::Event::FocusBlocked(probe, "example.org".into())),
        );
        draw(super::pill::pill_body(&Cx::new(&app, 0, &ink)), "blocked");
        app.on(app.now + 1_500_000, Msg::Event(pilune_core::msg::Event::Wake));
        draw(super::pill::pill_body(&Cx::new(&app, 0, &ink)), "done");
    }
}

#[test]
fn update_panels() {
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let Some(dir) = std::env::var_os("PILUNE_UPDATE_IMAGES") else { return };
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    for (name, state) in [("latest", Update::Latest), ("ready", Update::Ready("0.2.0".into()))] {
        app.update_checked = Some(app.unix() - 900);
        app.update = state;
        let cx = Cx::new(&app, 0, &ink);
        for tab in [Tab::Hello, Tab::About] {
            let page = settings(&cx, &Settings { tab, ..Default::default() });
            let (w, h) = window_size(&cx);
            let laid = layout(&ink, &page, w, h);
            let path = std::path::Path::new(&dir).join(format!("{tab:?}-{name}.png"));
            save_png(&paint(&ink, &page, &laid, 1.), &path).unwrap();
        }
    }
}

#[test]
fn ask_ai_model_row_layout() {
    use pilune_core::config::Provider;
    use pilune_ui::{Ink, layout, paint, save_png, sample_pic};

    let ink = Ink::new().unwrap();
    let out_dir = std::env::var_os("PILUNE_OUT");
    for name in ["default", "chosen", "loading", "list", "error"] {
        let mut app = pilune_core::sample::app(&|id| sample_pic(&ink, id));
        app.config.chat.provider = Provider::Cursor;
        let mut state = Settings::default();
        match name {
            "chosen" => app.config.chat.cursor_model = "composer-2.5".into(),
            "loading" => {
                state.cli_models_open = true;
                state.cli_models_loading = true;
            }
            "list" => {
                state.cli_models_open = true;
                state.cli_models = (0..12).map(|i| format!("model-{i}")).collect();
                state.cli_models_query = "model-1".into();
                state.cli_models_hits = vec![1, 10];
            }
            "error" => {
                state.cli_models_open = true;
                state.cli_models_err = Some("fail".into());
            }
            _ => {}
        }
        let cx = Cx::new(&app, 0, &ink);
        let page = chat(&cx, &state);
        let block = page[0].clone().bg(cx.theme().deep);
        let laid = layout(&ink, &block, page_w(), 1200.);
        assert!(laid.rect.w <= page_w() + 1., "{name}");
        if let Some(dir) = &out_dir {
            let path = std::path::Path::new(dir).join(format!("ask-ai-model-{name}.png"));
            save_png(&paint(&ink, &block, &laid, 1.), &path).unwrap();
        }
    }
}

#[test]
fn ask_ai_cli_setup_row_layout() {
    use pilune_core::ask::Setup;
    use pilune_core::config::Provider;
    use pilune_ui::{Ink, layout, paint, save_png, sample_pic};

    let ink = Ink::new().unwrap();
    let out_dir = std::env::var_os("PILUNE_OUT");
    for provider in [Provider::Cursor, Provider::CommandCode] {
        let tag = match provider {
            Provider::Cursor => "cursor",
            Provider::CommandCode => "command_code",
            _ => "other",
        };
        for name in [
            "missing",
            "confirm",
            "needs_node",
            "signed_out",
            "installing",
            "signing_in",
            "failed",
        ] {
            let mut app = pilune_core::sample::app(&|id| sample_pic(&ink, id));
            app.config.chat.provider = provider;
            let mut state = Settings::default();
            state.cli_setup = Some((
                provider,
                match name {
                    "missing" => Setup::Missing,
                    "confirm" => {
                        state.cli_setup_ask = true;
                        Setup::Missing
                    }
                    "needs_node" => Setup::NeedsNode,
                    "signed_out" => Setup::SignedOut,
                    "installing" => Setup::Installing,
                    "signing_in" => Setup::SigningIn,
                    _ => Setup::Failed("setup failed"),
                },
            ));
            let cx = Cx::new(&app, 0, &ink);
            let page = chat(&cx, &state);
            let block = page[0].clone().bg(cx.theme().deep);
            let laid = layout(&ink, &block, page_w(), 1200.);
            assert!(laid.rect.w <= page_w() + 1., "{tag}-{name}");
            if let Some(dir) = &out_dir {
                let path =
                    std::path::Path::new(dir).join(format!("ask-ai-cli-setup-{tag}-{name}.png"));
                save_png(&paint(&ink, &block, &laid, 1.), &path).unwrap();
            }
        }
    }
}

#[test]
fn ask_ai_provider_row_fits() {
    use pilune_core::config::Provider;
    use pilune_ui::{Ink, layout, paint, save_png, sample_pic};

    let ink = Ink::new().unwrap();
    let out_dir = std::env::var_os("PILUNE_OUT");
    let cases: &[(&str, Provider)] = &[
        ("claude_code", Provider::ClaudeCode),
        ("codex", Provider::Codex),
        ("antigravity", Provider::Antigravity),
        ("cursor", Provider::Cursor),
        ("command_code", Provider::CommandCode),
        ("api_key", Provider::ApiKey),
    ];
    fn max_right(n: &pilune_ui::Laid) -> f32 {
        let here = n.rect.x + n.rect.w;
        n.kids.iter().map(max_right).fold(here, f32::max)
    }
    for (name, provider) in cases {
        let mut app = pilune_core::sample::app(&|id| sample_pic(&ink, id));
        app.config.chat.provider = *provider;
        let cx = Cx::new(&app, 0, &ink);
        let page = chat(&cx, &Settings::default());
        let ask = page[0].clone().bg(cx.theme().deep);
        let laid = layout(&ink, &ask, page_w(), 1200.);
        let row = &laid.kids[1].kids[2];
        assert!(max_right(row) <= page_w() + 0.5, "{name}");
        let (label, choices) = (row.kids[0].rect, row.kids[1].rect);
        assert!(label.w > 20.0 && label.y + label.h <= choices.y, "{name}");
        if let Some(dir) = &out_dir {
            let path = std::path::Path::new(dir).join(format!("ask-ai-{name}.png"));
            save_png(&paint(&ink, &ask, &laid, 1.), &path).unwrap();
        }
    }
}

#[test]
fn taskbar_overview() {
    use pilune_ui::{Ink, layout, node::Kind, paint, sample_pic, save_png};
    fn offers_hide(n: &N) -> bool {
        n.on.iter().any(|(_, a)| matches!(a, Action::ShowTaskbar))
            || match &n.kind {
                Kind::Row(c) | Kind::Col(c) | Kind::Stack(c) => c.iter().any(offers_hide),
                _ => false,
            }
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    for shown in [false, true] {
        app.taskbar_shown = shown;
        let cx = Cx::new(&app, 0, &ink);
        let state = Settings { tab: Tab::Hello, ..Default::default() };
        let page = settings(&cx, &state);
        if let Some(path) = std::env::var_os("PILUNE_TASKBAR_PNG") {
            let path = std::path::PathBuf::from(path).with_file_name(if shown { "after.png" } else { "before.png" });
            let (w, h) = window_size(&cx);
            save_png(&paint(&ink, &page, &layout(&ink, &page, w, h), 1.), &path).unwrap();
        }
        assert_eq!(offers_hide(&page), shown);
    }
}

#[test]
fn navigation_and_search_targets_exist() {
    use settings::rows::ROWS;
    let ink = pilune_ui::Ink::new().unwrap();
    let app = pilune_core::sample::app(&|s| pilune_ui::sample_pic(&ink, s));
    let cx = Cx::new(&app, 0, &ink);
    assert_eq!(ROWS.len(), 231);
    assert_eq!(search_index_hits(&cx, "work mode").first(), Some(&(Tab::Focus, "Chế độ".into())));
    const QUERIES: &[(&str, usize)] = &[
        ("doi ngon ngu", 175),
        ("phong thoai discord", 214),
        ("giu thong bao khi toan man hinh", 217),
        ("hold notifications", 217),
        ("bam app co nhieu cua so", 218),
        ("click an app with several", 218),
        ("tu doi sang toi", 215),
        ("caps lock", 216),
        ("tu an thanh", 4),
        ("kinh mo", 58),
        ("trong suot", 3),
        ("tai tho", 36),
        ("chu to", 65),
        ("tat thong bao zalo", 76),
        ("am lich", 127),
        ("Persian", 208),
        ("chup man hinh", 107),
        ("show pilune in screenshots", 209),
        ("dat lai tu dau", 193),
        ("tiếng anh", 175),
        ("khởi động cùng windows", 176),
        ("hai thanh taskbar", 177),
        ("màn hình phụ", 181),
        ("phần trăm pin", 31),
        ("tắt lời bài hát", 45),
        ("thêm gmail", 134),
        ("lịch google", 132),
        ("chặn facebook", 77),
        ("hạn mức cursor", 157),
        ("command code", 158),
        ("frosted glass", 58),
        ("stop icons growing", 16),
        ("alt tab preview", 90),
        ("disable win key in game", 97),
        ("print screen", 108),
        ("clipboard history", 42),
        ("sort downloads folder", 151),
        ("second monitor", 181),
        ("backup settings", 190),
        ("bar width", 198),
        ("app alignment", 199),
        ("pill alignment", 219),
        ("drag widgets to the desktop", 220),
        ("bar position per display", 200),
        ("mcp", 206),
        ("giao dien sang", 207),
        ("light theme", 207),
        ("Jalali", 208),
        ("Saturday", 128),
        ("corner radius", 211),
    ];
    for &(query, id) in QUERIES {
        let target = spec(id);
        assert_eq!(search_index_hits(&cx, query).first(), Some(&(target.tab, (target.title)().into())), "{query}");
    }
    let mut fields = std::collections::HashSet::new();
    let mut titles = std::collections::HashSet::new();
    for tab in Tab::ALL {
        assert!(ROWS.iter().any(|r| r.tab == tab));
        for &field in tab.page().fields {
            assert!(fields.insert(field), "{field:?}");
        }
        for &id in tab.page().related {
            assert_ne!(spec(id).tab, tab);
        }
    }
    assert_eq!(spec(175).tab, Tab::Language);
    assert_eq!(Tab::Language.page().category, settings::nav::Category::System);
    for r in ROWS {
        let label = (r.title)();
        assert!(!label.trim().is_empty() && titles.insert((r.tab as usize, label)), "{label}");
        for query in [r.terms[0], r.terms[1], &pilune_core::search::bare(r.terms[0])] {
            assert!(search_index_hits(&cx, query).contains(&(r.tab, label.into())), "{query}");
        }
    }
}

#[test]
fn gallery_cards_keep_their_click_and_only_drag_when_enabled() {
    fn card(n: &N) -> Option<&N> {
        if n.on.iter().any(|(_, a)| matches!(a, Action::Settings(Do::Desktop(pilune_core::desktop::Do::Add("clock"))))) {
            return Some(n);
        }
        match &n.kind {
            Kind::Row(v) | Kind::Col(v) | Kind::Stack(v) => v.iter().find_map(card),
            _ => None,
        }
    }
    let ink = pilune_ui::Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|s| pilune_ui::sample_pic(&ink, s));
    for (disabled, locked) in [(false, false), (true, false), (false, true)] {
        app.saved.disable_widget_drag = disabled;
        app.config.bar.locked = locked;
        let gallery = desktop_gallery(&Cx::new(&app, 0, &ink));
        let clock = gallery.iter().find_map(card).unwrap();
        assert_eq!(clock.sort.as_ref().is_some_and(|s| s.source && s.make.is_some()), !disabled && !locked);
    }
}

#[test]
fn rendered_controls_belong_to_their_reset_page() {
    fn check(node: &N, tab: Tab) {
        for (_, action) in &node.on {
            if let Action::Settings(Do::Put(section, key, _) | Do::Edit(Some(Slot::Text(section, key) | Slot::Append(section, key)))) = action {
                let field = (section.as_str(), key.as_str());
                if field == ("permissions", "admin") {
                    assert_eq!(tab, Tab::Startup);
                } else if field == ("pill", "notice_icon") {
                    // The bell is also listed with the other status icons.
                    assert!(matches!(tab, Tab::Alerts | Tab::Status));
                } else {
                    assert!(tab.page().fields.contains(&field), "{tab:?} {field:?}");
                }
            }
        }
        if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &node.kind {
            for child in kids {
                check(child, tab);
            }
        }
    }
    let ink = pilune_ui::Ink::new().unwrap();
    let app = pilune_core::sample::app(&|s| pilune_ui::sample_pic(&ink, s));
    let cx = Cx::new(&app, 0, &ink);
    for tab in Tab::ALL {
        for advanced in [false, true] {
            let state = Settings { tab, advanced, ..Settings::default() };
            for node in body(&cx, &state) {
                check(&node, tab);
            }
        }
    }
}

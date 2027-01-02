//! Các trang của Đợt 3 trong bảng chính: Dự án, Cổng dev, Server, Kho tạm, Thời gian code, gắn agent.

use pilune_core::{t, tf};
use pilune_core::clip_fix::{FIXES, Fix};
use pilune_core::clip_kind::{FILTERS, Filter, link_parts};
use pilune_core::coding::{ClipDo, ClipPreview};
use pilune_core::color::{BAD, BLACK, MUTED, OK, TILE, WHITE};
use pilune_core::data::{Clip, ClipBody, ClipKind, Container, Hooked, Port, Project, Site, Tool, Unix};
use pilune_core::fmt;
use pilune_core::msg::{Action, Page, Place};
use pilune_ui::node::{
    Align, Fill, Font, Gesture, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic, row,
    shape, space, text,
};

use super::panel::{PANEL_W, empty_state, short_ago, sub_header, sub_header_with, sub_page, tile_frame};
use super::{Cx, cards, ellipsis, icon_button, library, small_button, tool_badge};

// ---- Điều kiện hiện và các ô trên bảng chính ----

pub(super) fn has_ports(cx: &Cx) -> bool {
    !cx.app.coding.ports.is_empty()
        || cx.app.coding.containers.as_ref().is_some_and(|c| !c.is_empty())
}

pub(super) fn has_clips(cx: &Cx) -> bool {
    cx.app.config.clipboard.enabled && (!cx.app.coding.clips.is_empty() || !cx.app.coding.recent_downloads.is_empty())
}

pub(super) fn has_code(cx: &Cx) -> bool {
    cx.app.config.coding_time.enabled && cx.app.code_week().iter().any(|(_, s)| *s > 0)
}

fn tile_val(s: impl AsRef<str>, muted: bool) -> Node<Action> {
    let (w, c) = if muted { (500, MUTED) } else { (600, WHITE) };
    row([ellipsis(s, 16.0, w).color(c).grow()]).h(Len::Px(20.0))
}

pub(super) fn tile_agent_setup() -> Node<Action> {
    tile_frame(
        "f-bot",
        "Agent",
        None,
        tile_val(t!("Bật báo trạng thái agent", "Enable agent status"), true),
        "Agent",
        Action::Open(Place::Panel(Page::Hooks)),
    )
}

pub(super) fn tile_project(p: &Project) -> Node<Action> {
    let right = if p.repo.dirty > 0 {
        Some(tf!("{} file", "{} files" | "{} file" if p.repo.dirty == 1, p.repo.dirty))
    } else if p.repo.ahead > 0 {
        Some(tf!("{} chưa đẩy", "{} unpushed", p.repo.ahead))
    } else if !p.repo.branch.is_empty() {
        Some(p.repo.branch.clone())
    } else {
        None
    };
    tile_frame("f-branch", t!("Dự án", "Projects"), right, tile_val(&p.repo.name, false), t!("Dự án", "Projects"), Action::Open(Place::Panel(Page::Project)))
}

pub(super) fn tile_ports(cx: &Cx) -> Node<Action> {
    let ports = &cx.app.coding.ports;
    let (right, summary) = if !ports.is_empty() {
        let mut list: Vec<String> = ports.iter().filter(|p| p.web).map(|p| p.port.to_string()).collect();
        if list.is_empty() {
            list = ports.iter().map(|p| p.port.to_string()).collect();
        }
        (Some(tf!("{} cổng", "{} ports" | "{} port" if ports.len() == 1, ports.len())), list.join(", "))
    } else {
        let cs = cx.app.coding.containers.as_deref().unwrap_or(&[]);
        (Some(tf!("{} container", "{} containers" | "{} container" if cs.len() == 1, cs.len())), cs.first().map_or("Docker", |c| c.name.as_str()).into())
    };
    tile_frame("f-plug-connected", t!("Cổng dev", "Dev ports"), right, tile_val(summary, false), t!("Cổng dev", "Dev ports"), Action::Open(Place::Panel(Page::Ports)))
}

pub(super) fn tile_clips(cx: &Cx) -> Node<Action> {
    let clips = &cx.app.coding.clips;
    let downloads = &cx.app.coding.recent_downloads;
    let count = clips.len() + downloads.len();
    let right = (count > 0).then(|| tf!("{} mục", "{} items" | "{} item" if count == 1, count));
    let val = match clips.first() {
        Some(c) => tile_val(&c.line, false),
        None => tile_val(downloads.first().map_or(t!("Chưa chép gì", "Nothing copied"), |d| &d.name), downloads.is_empty()),
    };
    tile_frame("f-clipboard", t!("Kho tạm", "Clipboard"), right, val, t!("Kho tạm", "Clipboard"), Action::Open(Place::Panel(Page::Clips)))
}

pub(super) fn tile_code(cx: &Cx) -> Node<Action> {
    let today: u32 = cx.app.code_today().iter().map(|(_, s)| *s).sum();
    let val = if today > 0 { tile_val(fmt_hm(today), false) } else { tile_val(t!("0 phút", "0 min"), true) };
    tile_frame("f-code", t!("Thời gian code", "Coding time"), None, val, t!("Thời gian code", "Coding time"), Action::Open(Place::Panel(Page::Code)))
}

pub(super) fn tile_sites(cx: &Cx) -> Node<Action> {
    let sites = &cx.app.coding.sites;
    let down = sites.iter().filter(|s| s.down.is_some()).count();
    let right = Some(if down > 0 { tf!("{down} lỗi", "{down} down") } else { tf!("{} ổn", "{} up", sites.len()) });
    let lead = sites.iter().find(|s| s.down.is_some()).map_or(t!("Đều ổn", "All up"), |s| s.name.as_str());
    tile_frame("f-server", "Server", right, tile_val(lead, false), "Server", Action::Open(Place::Panel(Page::Sites)))
}

// ---- Trang Dự án ----

/// `max_h` là chiều cao tối đa của cả trang, gồm phần đầu có nút quay lại.
pub(super) fn project(cx: &Cx, max_h: f32) -> Node<Action> {
    sub_page("project", sub_header(t!("Dự án", "Projects"), None), library::project(cx), 2.0, max_h)
}

// ---- Trang Cổng dev và Docker ----

pub(super) fn ports(cx: &Cx, max_h: f32) -> Node<Action> {
    let list = &cx.app.coding.ports;
    let header = sub_header(t!("Cổng dev", "Dev ports"), (!list.is_empty()).then(|| tf!("{} cổng", "{} ports" | "{} port" if list.len() == 1, list.len())));
    let containers = cx.app.coding.containers.as_deref().filter(|c| !c.is_empty());
    if list.is_empty() && containers.is_none() {
        return sub_page("ports", header, vec![empty_state(t!("Chưa có cổng nào đang mở", "No open ports"))], 2.0, max_h);
    }

    let mut items: Vec<Node<Action>> = list
        .iter()
        .map(|p| port_row(p, cx.app.coding.confirm == Some((p.port, p.pid))))
        .collect();

    if let Some(cs) = containers {
        if !items.is_empty() {
            items.push(vgap(16.0));
        }
        items.push(text("Docker", 13.0, 600).color(MUTED));
        items.push(vgap(7.0));
        let now = cx.app.unix();
        items.extend(cs.iter().map(|c| container_row(c, now)));
    }

    sub_page("ports", header, items, 2.0, max_h)
}

fn port_row(p: &Port, confirm: bool) -> Node<Action> {
    let inner = if let Some(logo) = p.logo {
        icon(logo, 19.0)
    } else if let Some(ic) = &p.icon {
        pic(ic, 19.0, 19.0)
    } else {
        Node::new(Kind::Space).size(19.0, 19.0)
    };
    let badge = row([inner]).size(27.0, 27.0).bg(WHITE.alpha(0.12)).radius(8.0).center();
    let sub = match (p.name.is_empty(), p.place.is_empty()) {
        (false, false) => format!("{}, {}", p.name, p.place),
        (false, true) => p.name.clone(),
        _ => p.place.clone(),
    };
    let info = two_lines(&p.port.to_string(), &sub);

    let mut kids = vec![badge, info];
    if p.web {
        kids.push(small_button(t!("Mở", "Open"), Action::PortOpen(p.port)));
    }
    let kill = if confirm {
        row([text(t!("Tắt?", "Stop?"), 13.0, 600).color(BAD)])
            .h(Len::Px(28.0))
            .pad(11.0, 0.0, 11.0, 0.0)
            .bg(WHITE.alpha(0.12))
            .hover(WHITE.alpha(0.18))
            .radius(9.0)
            .center()
            .button(tf!("Xác nhận tắt cổng {}", "Confirm stop on port {}", p.port), Action::PortKill(p.port))
    } else {
        icon_button("f-dismiss", 16.0, tf!("Tắt cổng {}", "Stop port {}", p.port), Action::PortKill(p.port))
    };
    kids.push(kill);

    row(kids).gap(11.0).pad(0.0, 8.0, 0.0, 8.0).key(Key::at("port", p.port), Motion::Slide)
}

fn container_row(c: &Container, now: Unix) -> Node<Action> {
    let badge = row([icon("i-docker", 19.0)]).size(27.0, 27.0).bg(WHITE.alpha(0.12)).radius(8.0).center();
    let mut parts = Vec::with_capacity(3);
    if !c.image.is_empty() {
        parts.push(c.image.clone());
    }
    parts.push(c.since.map_or_else(|| t!("đã dừng", "stopped").into(), |s| fmt_running(s, now)));
    if !c.ports.is_empty() {
        let joined = c.ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
        parts.push(tf!("cổng {joined}", "ports {joined}"));
    }
    let btn = if c.since.is_some() {
        small_button(t!("Dừng", "Stop"), Action::ContainerRun(c.id.clone(), false))
    } else {
        small_button(t!("Chạy", "Run"), Action::ContainerRun(c.id.clone(), true))
    };

    row([badge, two_lines(&c.name, &parts.join(", ")), btn])
        .gap(11.0)
        .pad(0.0, 8.0, 0.0, 8.0)
        .key(Key::at("container", &c.id), Motion::Slide)
}

// ---- Trang Server ----

pub(super) fn sites(cx: &Cx, max_h: f32) -> Node<Action> {
    let list = &cx.app.coding.sites;
    let down = list.iter().filter(|s| s.down.is_some()).count();
    let right = if down > 0 {
        Some(tf!("{down} lỗi", "{down} down"))
    } else if !list.is_empty() {
        Some(t!("Đều ổn", "All up").into())
    } else {
        None
    };
    let header = sub_header("Server", right);

    let now = cx.app.unix();
    let mut items: Vec<Node<Action>> = if list.is_empty() {
        vec![empty_state(t!("Chưa theo dõi server nào", "No servers tracked"))]
    } else {
        list.iter().map(|s| site_row(cx, s, now)).collect()
    };
    items.push(vgap(13.0));
    items.push(footer(t!("Hỏi mỗi phút một lần. Thêm địa chỉ trong file cấu hình", "Checked every minute. Add URLs in the config file")));

    sub_page("sites", header, items, 2.0, max_h)
}

fn site_row(cx: &Cx, s: &Site, now: Unix) -> Node<Action> {
    let dot_col = if s.down.is_some() { BAD } else if s.history.is_empty() { MUTED } else { OK };
    let dot = Node::new(Kind::Space).size(7.0, 7.0).bg(dot_col).radius(3.5);

    let start = s.history.len().saturating_sub(16);
    let bars: Vec<Node<Action>> = s.history[start..]
        .iter()
        .map(|sample| match *sample {
            Some(ms) => {
                let h = ((ms as f32 / 18.0).round()).clamp(3.0, 16.0);
                Node::new(Kind::Space).size(3.0, h).bg(cx.theme().accent_light).radius(1.5)
            }
            None => Node::new(Kind::Space).size(3.0, 22.0).bg(BAD).radius(1.5),
        })
        .collect();
    let spark = row(bars).size(78.0, 22.0).gap(2.0).align(Align::End).justify(Align::End);

    let right_text = if let Some(down) = s.down {
        short_ago(down, now)
    } else if let Some(Some(ms)) = s.history.last() {
        format!("{ms} ms")
    } else if matches!(s.history.last(), Some(None)) {
        t!("Lỗi", "Error").into()
    } else {
        "—".into()
    };
    let ms = row([ellipsis(right_text, 13.0, 600).color(WHITE)]).w(Len::Px(62.0)).justify(Align::End);

    row([dot, two_lines(&s.name, &s.host), spark, ms])
        .gap(11.0)
        .pad(0.0, 8.0, 0.0, 8.0)
        .radius(12.0)
        .hover(WHITE.alpha(0.08))
        .key(Key::at("site", &s.url), Motion::Slide)
        .button(&s.name, Action::Url(s.url.clone()))
}

// ---- Trang Kho tạm ----

pub(super) fn clips(cx: &Cx, max_h: f32) -> Node<Action> {
    if let Some(preview) = &cx.app.coding.clip_ui.preview {
        return clip_preview_page(cx, preview, max_h);
    }

    if let Some(state) = &cx.app.coding.clip_ui.emoji {
        return emoji(cx, state, max_h);
    }

    let list = &cx.app.coding.clips;
    let ui = &cx.app.coding.clip_ui;
    let recent = &cx.app.coding.recent_downloads;
    let has_unpinned = ui.filter == Filter::All && ui.query.is_empty() && (!recent.is_empty() || list.iter().any(|c| !c.pinned));
    let clear = has_unpinned.then(|| {
        row([text(t!("Xoá hết", "Clear all"), 13.5, 500).color(MUTED)])
            .h(Len::Px(28.0))
            .pad(8.0, 0.0, 8.0, 0.0)
            .center()
            .radius(9.0)
            .hover(WHITE.alpha(0.10))
            .button(t!("Xoá hết", "Clear all"), Action::ClipClear)
    });
    let header = sub_header_with(t!("Kho tạm", "Clipboard"), clear);

    if list.is_empty() && recent.is_empty() && ui.undo.is_none() {
        let search = clip_search_bar(cx).pad(0., 2., 0., 8.);
        return sub_page("clips", header, vec![search, empty_state(t!("Chưa chép gì", "Nothing copied"))], 2.0, max_h);
    }

    let mut top = vec![clip_search_bar(cx), clip_filter_bar(cx)];
    if !ui.picked.is_empty() {
        top.push(clip_picked_bar(cx, ui.picked.len()));
    } else if let Some(u) = &ui.undo {
        top.push(clip_undo_bar(cx, &u.line));
    }
    let fixed_top_h = 62.0 + 36.0 + 8.0 + 28.0 + 10.0 + if ui.undo.is_some() || !ui.picked.is_empty() { 44.0 } else { 0.0 };
    let top_block = col(top).gap(8.0).pad(18.0, 2.0, 18.0, 8.0);

    let shown = cx.app.coding.shown_clips();
    let now = cx.app.unix();
    let show_nums = ui.query.is_empty();
    let mut items = Vec::new();
    if matches!(ui.filter, Filter::All | Filter::Files) && !recent.is_empty() {
        let query = pilune_core::search::bare(&ui.query);
        for done in recent {
            let name = pilune_core::search::bare(&done.name);
            if query.split_whitespace().all(|word| name.contains(word)) {
                items.push(download_row(done));
            }
        }
    }
    if shown.is_empty() && items.is_empty() {
        let msg = if ui.filter == Filter::Pinned && !list.iter().any(|c| c.pinned) {
            t!("Chưa ghim mục nào", "No pinned items")
        } else {
            t!("Không có mục phù hợp", "No matches")
        };
        items.push(empty_state(msg));
    } else {
        items.extend(shown
            .iter()
            .enumerate()
            .map(|(i, c)| {
                // Từ mục 10 không có phím số nhưng vẫn chừa cột để các hàng thẳng nhau.
                let num = show_nums.then_some(if i < 9 { (i + 1) as u8 } else { 0 });
                clip_row(cx, c, now, ui.selected == Some(c.id), num)
            })
        );
    }
    items.push(vgap(10.0));
    items.push(footer(t!("Enter dán · 1 tới 9 dán nhanh · Ctrl+P ghim · Cách xem trước", "Enter paste · 1–9 quick paste · Ctrl+P pin · Space preview")));

    let mut body = col(items)
        .pad(18.0, 0.0, 18.0, 16.0)
        .gap(2.0)
        .max_h((max_h - fixed_top_h).max(120.0))
        .scroll()
        .key(Key::at("panel-scroll", "clips"), Motion::Slide);
    if ui.scroll_turn > 0
        && let Some(id) = ui.selected
    {
        body = body.reveal(Key::at("clip", id), ui.scroll_turn, false);
    }

    col([header, top_block, body]).w(Len::Px(PANEL_W))
}

fn download_row(done: &pilune_core::data::DownloadDone) -> Node<Action> {
    let body = col([
        ellipsis(&done.name, 14., 600).color(WHITE),
        ellipsis(t!("Đã tải xuống", "Downloaded"), 12., 500).color(MUTED),
    ]).gap(1.).grow();
    let open = row([clip_icon("f-document"), body]).gap(9.).h(Len::Px(50.)).grow()
        .button(&done.name, if done.can_open_directly() { Action::FileOpen(done.path.clone()) } else { Action::FileReveal(done.path.clone()) }).drag_file(&done.path);
    let reveal = row([icon("f-folder-open", 15.).color(MUTED)]).size(28., 28.).center().radius(8.).hover(WHITE.alpha(0.14))
        .button(t!("Mở thư mục", "Open folder"), Action::FileReveal(done.path.clone())).tip(t!("Mở thư mục", "Open folder"));
    row([open, reveal]).gap(6.).pad(10., 0., 10., 0.).radius(10.).hover(WHITE.alpha(0.08))
}

use pilune_core::emoji;

fn emoji(cx: &Cx, state: &emoji::State, max_h: f32) -> Node<Action> {
    let act = |what| Action::Clip(ClipDo::Emoji(what));
    let (ui, kept) = (&cx.app.coding.clip_ui, &cx.app.saved.emoji);
    let accent = cx.theme().accent;
    // One hand that steps through the six skin tones.
    let hand = ["👋", "👋🏻", "👋🏼", "👋🏽", "👋🏾", "👋🏿"][usize::from(kept.tone.min(5))];
    let tone = t!("Màu da", "Skin tone");
    let tone = row([text(hand, 17., 500)]).size(32., 28.).center().radius(9.).hover(WHITE.alpha(0.1))
        .button(tone, act(emoji::Do::Tone((kept.tone.min(5) + 1) % 6))).tip(tone);
    let header = sub_header_with("Emoji", Some(tone));
    let searching = !ui.query.is_empty();
    let groups: Vec<_> = emoji::GROUPS.iter().enumerate().map(|(i, &(sign, name))| {
        let on = !searching && usize::from(state.group) == i;
        row([text(sign, 16., 500)]).size(34., 30.).center().radius(9.)
            .bg(if on { accent.alpha(0.45) } else { WHITE.alpha(0.) }).hover(WHITE.alpha(0.12))
            .button(name, act(emoji::Do::Group(i as u8))).tip(name)
    }).collect();
    let top = col([clip_search_bar(cx), row(groups).justify(Align::Between)]).gap(8.).pad(18., 2., 18., 8.);
    let cells: Vec<_> = state.shown.iter().enumerate().map(|(n, &i)| {
        let (sign, name) = (state.text(i, kept.tone), state.get(i).name);
        let cell = row([text(sign, 25., 400)]).size(48., 42.).center().radius(10.)
            .key(Key::at("emoji", n), Motion::Jump)
            .hover(WHITE.alpha(0.14)).button(name, act(emoji::Do::Pick(i, false))).tip(name);
        if n == state.at { cell.bg(WHITE.alpha(0.16)) } else { cell }
    }).collect();
    let mut cells = cells.into_iter();
    let mut rows = vec![];
    while cells.len() > 0 {
        rows.push(row(cells.by_ref().take(emoji::COLUMNS).collect::<Vec<_>>()).gap(2.));
    }
    if rows.is_empty() {
        rows.push(empty_state(if searching { t!("Không có mục phù hợp", "No matches") } else { t!("Chưa dùng emoji nào", "No emoji used yet") }));
    }
    let mut body = col(rows).pad(18., 0., 18., 8.).gap(2.).h(Len::Px((max_h - 200.).clamp(120., 352.)))
        .scroll().key(Key::at("panel-scroll", "emoji"), Motion::Slide);
    if ui.scroll_turn > 0 {
        body = body.reveal(Key::at("emoji", state.at), ui.scroll_turn, false);
    }
    let name = state.shown.get(state.at).map_or("", |&i| state.get(i).name);
    let foot = col([
        ellipsis(name, 13.5, 600).color(WHITE),
        footer(t!("Enter gõ vào app · Ctrl+Enter chép", "Enter types it · Ctrl+Enter copies it")),
    ]).gap(2.).pad(18., 8., 18., 14.);
    col([header, top, body, foot]).w(Len::Px(PANEL_W))
}

fn clip_search_bar(cx: &Cx) -> Node<Action> {
    let ui = &cx.app.coding.clip_ui;
    let emoji = ui.emoji.is_some();
    let field = Node::new(Kind::Input {
        hint: if emoji { t!("Tìm emoji", "Search emoji") } else { t!("Tìm trong kho tạm", "Search clipboard") }.into(),
        style: TextStyle::new(14.0, 500),
        make: |s| Action::Clip(ClipDo::Query(s)),
        live: Some(Live {
            value: ui.query.clone(),
            turn: ui.query_turn,
            typed: |s| Action::Clip(ClipDo::Query(s)),
            nav: |n| Some(Action::Clip(ClipDo::Nav(n))),
        }),
        secret: false,
    })
    .key(Key::of("clips-search"), Motion::Slide)
    .grow()
    .h(Len::Px(34.0))
    .align(Align::Center);

    let mut kids = vec![icon("f-search", 15.0).color(MUTED), field];
    if !ui.query.is_empty() {
        kids.push(
            row([icon("f-dismiss", 13.0).color(MUTED)])
                .size(28.0, 28.0)
                .center()
                .radius(8.0)
                .hover(WHITE.alpha(0.12))
                .button(t!("Xoá ô tìm", "Clear search"), Action::Clip(ClipDo::ClearQuery)),
        );
    }
    let bar = row(kids)
        .h(Len::Px(36.0))
        .gap(8.0)
        .pad(10.0, 0.0, 4.0, 0.0)
        .bg(WHITE.alpha(0.08))
        .radius(11.0).grow();
    let (name, sign) = if emoji { (t!("Về kho tạm", "Back to clipboard"), icon("f-clipboard", 17.)) } else { ("Emoji", icon("f-emoji-sparkle", 18.)) };
    let swap = row([sign.color(WHITE)]).size(36., 36.).center().radius(10.).bg(WHITE.alpha(0.08)).hover(WHITE.alpha(0.16))
        .button(name, Action::Clip(ClipDo::Emoji(emoji::Do::Open(!emoji)))).tip(name);
    row([bar, swap]).gap(6.)
}

fn clip_filter_bar(cx: &Cx) -> Node<Action> {
    let active = cx.app.coding.clip_ui.filter;
    let accent = cx.theme().accent;
    let chips: Vec<Node<Action>> = FILTERS
        .iter()
        .map(|&(f, label)| {
            let on = f == active;
            let (bg, fg, hov) = if on {
                (accent, BLACK, WHITE.alpha(0.15))
            } else {
                (WHITE.alpha(0.07), MUTED, WHITE.alpha(0.14))
            };
            row([text(label, 12.0, 600).color(fg)])
                .h(Len::Px(28.0))
                .pad(7.5, 0.0, 7.5, 0.0)
                .center()
                .bg(bg)
                .hover(hov)
                .radius(9.0)
                .button(label, Action::Clip(ClipDo::Filter(f)))
        })
        .collect();
    row(chips).gap(4.0).h(Len::Px(28.0))
}

/// What can be done with the items picked with Ctrl or Shift.
fn clip_picked_bar(cx: &Cx, count: usize) -> Node<Action> {
    let drop = row([icon("f-delete", 14.0).color(BLACK), text(t!("Xoá", "Delete"), 12.5, 600).color(BLACK)])
        .h(Len::Px(28.0))
        .gap(5.0)
        .pad(9.0, 0.0, 10.0, 0.0)
        .center()
        .bg(cx.theme().accent)
        .hover(WHITE.alpha(0.15))
        .radius(8.0)
        .button(t!("Xoá các mục đã chọn", "Delete selected items"), Action::Clip(ClipDo::DropPicked))
        .tip(t!("Xoá (Del)", "Delete (Del)"));
    let none = row([icon("f-dismiss", 13.0).color(MUTED)])
        .size(28.0, 28.0)
        .center()
        .radius(8.0)
        .hover(WHITE.alpha(0.12))
        .button(t!("Bỏ chọn", "Clear selection"), Action::Clip(ClipDo::PickNone))
        .tip(t!("Bỏ chọn", "Clear selection"));
    row([ellipsis(tf!("Đã chọn {count}", "{count} selected"), 13.0, 600).color(WHITE).grow(), drop, none])
        .h(Len::Px(36.0))
        .gap(4.0)
        .pad(10.0, 0.0, 4.0, 0.0)
        .bg(WHITE.alpha(0.09))
        .radius(10.0)
}

fn clip_undo_bar(cx: &Cx, line: &str) -> Node<Action> {
    let undo = row([text(t!("Hoàn tác", "Undo"), 12.5, 600).color(BLACK)])
        .h(Len::Px(28.0))
        .pad(10.0, 0.0, 10.0, 0.0)
        .center()
        .bg(cx.theme().accent)
        .hover(WHITE.alpha(0.15))
        .radius(8.0)
        .button(t!("Hoàn tác xoá", "Undo delete"), Action::Clip(ClipDo::Undo));
    row([ellipsis(tf!("Đã xoá: {line}", "Deleted: {line}"), 13.0, 500).color(WHITE).grow(), undo])
        .h(Len::Px(36.0))
        .gap(8.0)
        .pad(10.0, 0.0, 4.0, 0.0)
        .bg(WHITE.alpha(0.09))
        .radius(10.0)
}

fn clip_kind_label(kind: &ClipKind) -> &'static str {
    match kind {
        ClipKind::Text => t!("Chữ", "Text"),
        ClipKind::Command => t!("Lệnh", "Command"),
        ClipKind::Code => t!("Mã", "Code"),
        ClipKind::Json => "JSON",
        ClipKind::Link => t!("Liên kết", "Link"),
        ClipKind::Color(_) => t!("Màu", "Color"),
        ClipKind::Image(_, _) => t!("Ảnh", "Image"),
        ClipKind::Files(_) => t!("File", "File"),
    }
}

pub(super) fn drag_clip(node: Node<Action>, id: u32) -> Node<Action> {
    node.carry(u64::from(id)).on(Gesture::DragOut, Action::Clip(ClipDo::Drag(id)))
}

fn clip_row(cx: &Cx, c: &Clip, now: Unix, selected: bool, quick: Option<u8>) -> Node<Action> {
    let thumb = match &c.kind {
        // Chữ thì hiện thẳng chữ. Icon tờ giấy làm người dùng tưởng là một file.
        ClipKind::Text => None,
        ClipKind::Color(col) => Some(Node::new(Kind::Space).size(32.0, 32.0).bg(*col).radius(9.0)),
        ClipKind::Image(_, _) => Some(match &c.thumb {
            Some(p) => Node::new(Kind::Space).size(32.0, 32.0).fill(Fill::Pic(p.clone())).radius(9.0),
            None => clip_icon("f-image"),
        }),
        ClipKind::Command => Some(clip_icon("f-window-console")),
        ClipKind::Code => Some(clip_icon("f-code")),
        ClipKind::Json => Some(clip_icon("f-braces")),
        ClipKind::Link => Some(clip_icon("f-globe")),
        ClipKind::Files(_) => Some(clip_icon("f-folder")),
    };

    let top_line = if c.kind == ClipKind::Link {
        let (host, rest) = link_parts(&c.line);
        if rest.is_empty() {
            ellipsis(host, 14.0, 600).color(WHITE)
        } else {
            row([
                ellipsis(host, 14.0, 600).color(WHITE).max_w(150.0),
                ellipsis(rest, 14.0, 500).color(MUTED).grow(),
            ])
            .gap(0.0)
        }
    } else {
        ellipsis(&c.line, 14.0, 600).color(WHITE)
    };

    let mut meta = Vec::with_capacity(3);
    if c.pinned {
        meta.push(t!("Đã ghim", "Pinned").to_string());
    }
    if c.kind != ClipKind::Text {
        meta.push(clip_kind_label(&c.kind).to_string());
    }
    if now.saturating_sub(c.at) >= 60 {
        meta.push(short_ago(c.at, now));
    } else if meta.is_empty() {
        meta.push(t!("Vừa chép", "Just copied").into());
    }
    let sub_line = ellipsis(meta.join(" · "), 12.0, 500).color(MUTED);
    let body = col([top_line, sub_line]).gap(1.0).grow();

    let mut left_kids = Vec::with_capacity(3);
    let picked = cx.app.coding.clip_ui.picked.contains(&c.id);
    if picked && quick.is_some() {
        left_kids.push(row([icon("f-checkmark", 13.0).color(cx.theme().accent)]).w(Len::Px(12.0)).justify(Align::Center));
    } else if let Some(n) = quick {
        left_kids.push(
            row([text(if n == 0 { String::new() } else { n.to_string() }, 11.5, 600).color(MUTED)])
                .w(Len::Px(12.0))
                .justify(Align::Center),
        );
    }
    left_kids.extend(thumb);
    left_kids.push(body);
    let copy = row(left_kids)
        .h(Len::Px(50.0))
        .gap(9.0)
        .grow()
        .button(
            &c.line,
            if cx.app.direct == Some(Page::Clips) {
                Action::Clip(ClipDo::Paste { id: c.id, plain: false })
            } else {
                Action::ClipCopy(c.id)
            },
        );

    let copy = if matches!(c.kind, ClipKind::Image(..) | ClipKind::Files(_)) { drag_clip(copy, c.id) } else { copy };
    let eye = row([icon("f-eye", 14.0).color(MUTED)])
        .size(28.0, 28.0)
        .radius(8.0)
        .hover(WHITE.alpha(0.14))
        .center()
        .button(t!("Xem trước", "Preview"), Action::Clip(ClipDo::Preview(c.id)))
        .tip(t!("Xem trước (Dấu cách)", "Preview (Space)"));

    let mut row_kids = vec![copy, eye];
    if !matches!(c.kind, ClipKind::Image(..) | ClipKind::Files(_)) {
        let pin_col = if c.pinned { cx.theme().accent } else { MUTED };
        let pin_lbl = if c.pinned { t!("Bỏ ghim", "Unpin") } else { t!("Ghim", "Pin") };
        let pin = row([icon("f-pin", 14.0).color(pin_col)])
            .size(28.0, 28.0)
            .radius(8.0)
            .hover(WHITE.alpha(0.14))
            .center()
            .button(pin_lbl, Action::Clip(ClipDo::Pin(c.id)))
            .tip(if c.pinned { t!("Bỏ ghim (Ctrl+P)", "Unpin (Ctrl+P)") } else { t!("Ghim (Ctrl+P)", "Pin (Ctrl+P)") });
        row_kids.push(pin);
    } else {
        // Giữ thẳng hàng cột nút xem trước và nút xoá với các dòng chữ.
        row_kids.push(Node::new(Kind::Space).size(28.0, 28.0));
    }
    let del = row([icon("f-dismiss", 14.0).color(MUTED)])
        .size(28.0, 28.0)
        .radius(8.0)
        .hover(WHITE.alpha(0.14))
        .center()
        .button(t!("Xoá mục", "Delete item"), Action::ClipDrop(c.id))
        .tip(t!("Xoá (Del)", "Delete (Del)"));
    row_kids.push(del);

    let mut r = row(row_kids)
        .h(Len::Px(50.0))
        .pad(8.0, 0.0, 6.0, 0.0)
        .gap(2.0)
        .radius(13.0)
        .hover(TILE)
        .key(Key::at("clip", c.id), Motion::Slide);
    if picked {
        r = r.bg(cx.theme().accent.alpha(0.2));
    } else if selected {
        r = r.bg(WHITE.alpha(0.11));
    }
    r
}

fn clip_preview_page(cx: &Cx, preview: &ClipPreview, max_h: f32) -> Node<Action> {
    let clip = cx.app.coding.clips.iter().find(|c| c.id == preview.id);
    let pinned = clip.is_some_and(|c| c.pinned);
    let can_pin = clip.is_some_and(|c| !matches!(c.kind, ClipKind::Image(..) | ClipKind::Files(_)));

    let mut right_btns = Vec::with_capacity(2);
    if can_pin {
        let pin_col = if pinned { cx.theme().accent } else { WHITE };
        right_btns.push(
            row([icon("f-pin", 15.0).color(pin_col)])
                .size(28.0, 28.0)
                .bg(WHITE.alpha(0.12))
                .hover(WHITE.alpha(0.18))
                .radius(9.0)
                .center()
                .button(if pinned { t!("Bỏ ghim", "Unpin") } else { t!("Ghim", "Pin") }, Action::Clip(ClipDo::Pin(preview.id))),
        );
    }
    // What the page shows now, as long as it fits in a code.
    let shown = match (&preview.result, &preview.body) {
        (Some((_, out)), _) => out.as_str(),
        (None, Some(ClipBody::Text { text, cut: false })) => text,
        _ => "",
    };
    let fits = !shown.trim().is_empty() && shown.len() <= pilune_core::qr::MAX_BYTES;
    if fits {
        let color = if preview.qr { cx.theme().accent } else { WHITE };
        right_btns.push(super::icon_button("f-grid", 15.0, t!("Hiện mã QR", "Show QR code"), Action::Clip(ClipDo::Qr)).color(color));
    }
    right_btns.push(
        row([icon("f-dismiss", 15.0).color(WHITE)])
            .size(28.0, 28.0)
            .bg(WHITE.alpha(0.12))
            .hover(WHITE.alpha(0.18))
            .radius(9.0)
            .center()
            .button(t!("Xoá mục", "Delete item"), Action::ClipDrop(preview.id)),
    );
    let header = sub_header_with(t!("Xem trước", "Preview"), Some(row(right_btns).gap(6.0)));

    let mut items = Vec::new();
    if let Some(c) = clip {
        let now = cx.app.unix();
        let mut info = vec![clip_kind_label(&c.kind).to_string()];
        if c.pinned {
            info.push(t!("Đã ghim", "Pinned").into());
        }
        if now.saturating_sub(c.at) >= 60 {
            info.push(short_ago(c.at, now));
        }
        if let ClipKind::Image(w, h) = c.kind {
            info.push(format!("{w} × {h}"));
        }
        let mut meta_row = Vec::new();
        if let ClipKind::Color(col) = c.kind {
            meta_row.push(Node::new(Kind::Space).size(18.0, 18.0).bg(col).radius(5.0));
        }
        meta_row.push(ellipsis(info.join(" · "), 13.0, 500).color(MUTED).grow());
        items.push(row(meta_row).gap(8.0));
    }

    match &preview.body {
        None => {
            items.push(empty_state(t!("Đang đọc nội dung…", "Loading…")));
        }
        Some(ClipBody::Text { text: orig, cut }) => {
            if *cut {
                items.push(footer(t!("Đang hiện 200 KB đầu. Bản gốc dài hơn nên không biến đổi.", "Showing the first 200 KB. Too long to transform.")));
            }
            if let Some(err) = &preview.error {
                let err_style = TextStyle { lines: 3, line: 1.3, ..TextStyle::new(13.0, 600) };
                items.push(
                    row([Node::new(Kind::Text(err.clone(), err_style)).color(BAD).grow()])
                        .pad(10.0, 8.0, 10.0, 8.0)
                        .bg(BAD.alpha(0.14))
                        .radius(10.0),
                );
            }
            let shown_text = match &preview.result {
                Some((fix, out)) => {
                    let fix_name = FIXES.iter().find(|(f, _)| *f == *fix).map_or(t!("Kết quả", "Result"), |(_, l)| *l);
                    items.push(ellipsis(tf!("Kết quả: {fix_name}", "Result: {fix_name}"), 13.0, 600).color(cx.theme().accent));
                    out.as_str()
                }
                None => orig.as_str(),
            };
            items.push(match preview.qr.then(|| super::qr_code(shown_text, 236.0)).flatten() {
                Some(code) => col([code, text(t!("Quét bằng camera điện thoại", "Scan with a phone camera"), 13.0, 500).color(MUTED)])
                    .gap(8.0).align(Align::Center).pad(0.0, 4.0, 0.0, 4.0),
                None => clip_text_box(shown_text, if *cut { 320.0 } else { 196.0 }),
            });
            if !*cut {
                items.push(text(t!("Biến đổi", "Transform"), 12.5, 600).color(MUTED).pad(0.0, 4.0, 0.0, 0.0));
                items.push(clip_fix_grid(cx, preview.result.as_ref().map(|(f, _)| *f)));
            }
            let actions = if preview.result.is_some() {
                row([
                    clip_primary_btn(cx, t!("Chép kết quả", "Copy result"), Action::Clip(ClipDo::CopyResult)).grow(),
                    clip_secondary_btn(t!("Bản gốc", "Original"), Action::Clip(ClipDo::FixReset)),
                ])
                .gap(8.0)
            } else {
                row([
                    clip_primary_btn(cx, t!("Dán", "Paste"), Action::Clip(ClipDo::Paste { id: preview.id, plain: false })).grow(),
                    clip_secondary_btn(t!("Dán chữ trơn", "Paste plain text"), Action::Clip(ClipDo::Paste { id: preview.id, plain: true })),
                    clip_secondary_btn(t!("Chép", "Copy"), Action::ClipCopy(preview.id)),
                ])
                .gap(8.0)
            };
            items.push(actions.pad(0.0, 4.0, 0.0, 0.0));
        }
        Some(ClipBody::Image(p)) => {
            let zoom_btn = |lbl: &'static str, name: &'static str, delta: i8| {
                row([text(lbl, 14.0, 600).color(WHITE)])
                    .size(30.0, 28.0)
                    .bg(WHITE.alpha(0.12))
                    .hover(WHITE.alpha(0.18))
                    .radius(9.0)
                    .center()
                    .button(name, Action::Clip(ClipDo::Zoom(delta)))
            };
            let zoom_bar = row([
                zoom_btn("−", t!("Thu nhỏ ảnh", "Zoom out"), -1),
                small_button(format!("{}%", preview.zoom), Action::Clip(ClipDo::Zoom(0))),
                zoom_btn("+", t!("Phóng to ảnh", "Zoom in"), 1),
                space(),
                text(fmt::bytes(p.0.px.len() as u64), 12.5, 500).color(MUTED),
            ])
            .gap(6.0);
            items.push(zoom_bar);
            items.push(clip_secondary_btn(t!("Thu nhỏ ảnh","Resize image"), Action::Image(pilune_core::snap::Source::Clip(p.clone()))));

            const VIEW_W: f32 = 378.0;
            let aspect = (p.0.h as f32 / p.0.w.max(1) as f32).clamp(0.25, 2.5);
            let base_h = (VIEW_W * aspect).min(240.0);
            let scale = f32::from(preview.zoom) / 100.0;
            let img_h = (base_h * scale).max(60.0);
            let img_box = Node::new(Kind::Space)
                .size(VIEW_W, img_h)
                .fill(Fill::Pic(p.clone()))
                .radius(10.0);
            let frame = col([drag_clip(img_box, preview.id)])
                .pad(12.0, 10.0, 12.0, 10.0)
                .max_h(280.0)
                .bg(BLACK.alpha(0.32))
                .radius(12.0)
                .scroll()
                .key(Key::of("clips-preview-img"), Motion::Slide);
            items.push(frame);
            items.push(
                row([
                    clip_primary_btn(cx, t!("Dán", "Paste"), Action::Clip(ClipDo::Paste { id: preview.id, plain: false })).grow(),
                    clip_secondary_btn(t!("Chép", "Copy"), Action::ClipCopy(preview.id)),
                ])
                .gap(8.0)
                .pad(0.0, 4.0, 0.0, 0.0),
            );
        }
        Some(ClipBody::Files(paths)) => {
            items.push(clip_text_box(paths, 260.0));
            items.push(
                row([
                    clip_primary_btn(cx, t!("Dán", "Paste"), Action::Clip(ClipDo::Paste { id: preview.id, plain: false })).grow(),
                    clip_secondary_btn(t!("Dán đường dẫn", "Paste path"), Action::Clip(ClipDo::Paste { id: preview.id, plain: true })),
                    clip_secondary_btn(t!("Chép", "Copy"), Action::ClipCopy(preview.id)),
                ])
                .gap(8.0)
                .pad(0.0, 4.0, 0.0, 0.0),
            );
        }
    }

    let body = col(items)
        .gap(8.0)
        .pad(18.0, 2.0, 18.0, 18.0)
        .max_h((max_h - 62.0).max(120.0))
        .scroll()
        .key(Key::at("panel-scroll", "clips-preview"), Motion::Slide);
    col([header, body]).w(Len::Px(PANEL_W))
}

fn clip_text_box(content: &str, max_h: f32) -> Node<Action> {
    let style = TextStyle { font: Font::Code, lines: 0, line: 1.35, ..TextStyle::new(12.5, 400) };
    // Chia theo từng nhóm 32 dòng để đoạn chữ tới 200 KB không tạo một khối DirectWrite quá lớn.
    let raw_lines: Vec<&str> = content.lines().collect();
    let chunks: Vec<Node<Action>> = if raw_lines.is_empty() {
        vec![Node::new(Kind::Text(String::new(), style)).color(WHITE)]
    } else {
        raw_lines
            .chunks(32)
            .map(|c| Node::new(Kind::Text(c.join("\n"), style)).color(WHITE))
            .collect()
    };
    col(chunks)
        .gap(2.0)
        .w(Len::Px(402.0))
        .pad(12.0, 10.0, 12.0, 10.0)
        .max_h(max_h)
        .bg(BLACK.alpha(0.32))
        .radius(12.0)
        .scroll()
        .key(Key::of("clips-preview-text"), Motion::Slide)
}

fn clip_fix_grid(cx: &Cx, active: Option<Fix>) -> Node<Action> {
    const GROUPS: [&[Fix]; 4] = [
        &[Fix::JsonPretty, Fix::JsonMin],
        &[Fix::B64Decode, Fix::B64Encode],
        &[Fix::UrlDecode, Fix::UrlEncode, Fix::Upper, Fix::Lower],
        &[Fix::Squeeze, Fix::Sort, Fix::Dedup],
    ];
    let accent = cx.theme().accent;
    let label_of = |fix: Fix| FIXES.iter().find(|(f, _)| *f == fix).map_or("", |(_, l)| *l);
    let rows: Vec<Node<Action>> = GROUPS
        .iter()
        .map(|group| {
            let btns: Vec<Node<Action>> = group
                .iter()
                .map(|&fix| {
                    let on = active == Some(fix);
                    let (bg, fg, hov) = if on {
                        (accent, BLACK, WHITE.alpha(0.15))
                    } else {
                        (WHITE.alpha(0.09), WHITE, WHITE.alpha(0.16))
                    };
                    let lbl = label_of(fix);
                    row([text(lbl, 12.0, 600).color(fg)])
                        .h(Len::Px(28.0))
                        .pad(9.0, 0.0, 9.0, 0.0)
                        .center()
                        .bg(bg)
                        .hover(hov)
                        .radius(9.0)
                        .button(lbl, Action::Clip(ClipDo::Fix(fix)))
                })
                .collect();
            row(btns).gap(6.0)
        })
        .collect();
    col(rows).gap(6.0)
}

fn clip_primary_btn(cx: &Cx, label: &'static str, action: Action) -> Node<Action> {
    row([text(label, 13.5, 600).color(BLACK)])
        .h(Len::Px(34.0))
        .pad(14.0, 0.0, 14.0, 0.0)
        .center()
        .bg(cx.theme().accent)
        .hover(WHITE.alpha(0.15))
        .radius(10.0)
        .button(label, action)
}

fn clip_secondary_btn(label: &'static str, action: Action) -> Node<Action> {
    row([text(label, 13.5, 600).color(WHITE)])
        .h(Len::Px(34.0))
        .pad(12.0, 0.0, 12.0, 0.0)
        .center()
        .bg(WHITE.alpha(0.12))
        .hover(WHITE.alpha(0.18))
        .radius(10.0)
        .button(label, action)
}

fn clip_icon(name: &'static str) -> Node<Action> {
    row([icon(name, 17.0).color(WHITE)]).size(32.0, 32.0).bg(WHITE.alpha(0.12)).radius(9.0).center()
}

// ---- Trang Thời gian code ----

pub(super) fn code(cx: &Cx, max_h: f32) -> Node<Action> {
    let week = cx.app.code_week();
    // "tuần này" tính từ ngày đầu tuần (`[calendar] week_start`) tới hôm nay.
    let since_start = usize::from(cx.app.config.calendar.week_start.offset(cx.app.clock.weekday)) + 1;
    let week_secs: u32 = week[7 - since_start..].iter().map(|(_, s)| *s).sum();
    let right = if week_secs >= 3_600 {
        Some(tf!("tuần này {} giờ", "{}h this week", week_secs / 3_600))
    } else if week_secs > 0 {
        Some(tf!("tuần này {}", "{} this week", fmt_hm(week_secs)))
    } else {
        None
    };
    let header = sub_header(t!("Thời gian code", "Coding time"), right);

    let (today_secs, yest_secs) = (week[6].1, week[5].1);
    let big_style = TextStyle {
        font: Default::default(),
        size: 27.0,
        weight: 700,
        spacing: -0.27,
        line: 1.25,
        lines: 1,
        strikethrough: false,
    };
    let big = Node::new(Kind::Text(fmt_hm(today_secs), big_style)).color(WHITE);
    let sub = ellipsis(compare_yesterday(today_secs, yest_secs), 13.0, 500).color(MUTED);

    let mut items = vec![big, sub, vgap(14.0), week_chart(cx, &week)];

    let apps = cx.app.code_today();
    if !apps.is_empty() {
        items.push(vgap(16.0));
        items.push(text(t!("Hôm nay", "Today"), 13.0, 600).color(MUTED));
        // Chừa 6,75 px để tổng cao khớp 373 px của bang3-code.json thay vì làm tròn lên 374.
        items.push(vgap(6.75));
        let top_secs = apps.iter().map(|(_, s)| *s).max().unwrap_or(1).max(1);
        for (name, secs) in apps {
            let ic = cx
                .app
                .apps
                .iter()
                .find(|a| a.name == *name)
                .and_then(|a| a.icon.as_ref())
                .map_or_else(|| Node::new(Kind::Space).size(19.0, 19.0), |p| pic(p, 19.0, 19.0));
            let bar = shape(
                Shape::Bar {
                    value: (*secs as f32 / top_secs as f32).clamp(0.0, 1.0),
                    color: cx.theme().accent,
                    track: WHITE.alpha(0.12),
                },
                Len::Px(56.0),
                Len::Px(6.0),
            )
            .key(Key::at("code-bar", name), Motion::Value);
            items.push(
                row([ic, ellipsis(name, 14.0, 500).color(WHITE).grow(), text(fmt_hm(*secs), 14.0, 600).color(WHITE), bar])
                    .h(Len::Px(28.0))
                    .gap(10.0)
                    .key(Key::at("code-app", name), Motion::Slide),
            );
        }
    }

    sub_page("code", header, items, 2.0, max_h)
}

pub(super) fn week_chart(cx: &Cx, week: &[(u8, u32); 7]) -> Node<Action> {
    let max_day = week.iter().map(|(_, s)| *s).max().unwrap_or(0);
    let cols: Vec<Node<Action>> = week
        .iter()
        .enumerate()
        .map(|(i, &(wd, secs))| {
            let today = i == 6;
            let bar_h = if max_day > 0 && secs > 0 {
                ((secs as f32 / max_day as f32) * 74.0).round().clamp(3.0, 74.0)
            } else {
                3.0
            };
            let bar = Node::new(Kind::Space)
                .w(Len::Fill(1.0))
                .h(Len::Px(bar_h))
                .bg(if today { cx.theme().accent } else { WHITE.alpha(0.16) })
                .radius(6.0);
            let lbl = text(short_weekday(wd), 12.0, 500).color(if today { WHITE } else { MUTED });
            col([bar, lbl])
                .grow()
                .h(Len::Px(104.0))
                .gap(6.0)
                .justify(Align::End)
                .align(Align::Center)
        })
        .collect();
    row(cols).h(Len::Px(104.0)).gap(8.0)
}

fn compare_yesterday(today_secs: u32, yest_secs: u32) -> String {
    if yest_secs == 0 {
        return t!("hôm nay", "today").into();
    }
    let to_min = |s: u32| if s == 0 { 0 } else { (s / 60).max(1) };
    let (t, y) = (to_min(today_secs), to_min(yest_secs));
    if t > y {
        tf!("hôm nay, nhiều hơn hôm qua {}", "today, {} more than yesterday", fmt_hm((t - y) * 60))
    } else if t < y {
        tf!("hôm nay, ít hơn hôm qua {}", "today, {} less than yesterday", fmt_hm((y - t) * 60))
    } else {
        t!("hôm nay, bằng hôm qua", "today, same as yesterday").into()
    }
}

// ---- Trang Gắn agent ----

pub(super) fn hooks(cx: &Cx, max_h: f32) -> Node<Action> {
    let header = sub_header("Agent", None);
    let intro_style = TextStyle {
        font: Default::default(),
        size: 14.0,
        weight: 500,
        spacing: 0.0,
        line: 1.25,
        lines: 3,
        strikethrough: false,
    };
    let intro = row([Node::new(Kind::Text(
        t!("Bật công cụ nào thì Pilune báo khi công cụ đó xong việc hoặc chờ bạn duyệt.", "Get notified when selected tools finish or need approval.").into(),
        intro_style,
    ))
    .color(MUTED)
    .grow()])
    .pad(2.0, 0.0, 2.0, 8.0);

    let mut items = vec![intro];
    if cx.app.coding.hooks.is_empty() {
        items.push(empty_state(t!("Chưa thấy công cụ AI nào hỗ trợ", "No supported AI tools found")));
    } else {
        items.extend(cx.app.coding.hooks.iter().map(|h| hook_row(cx, *h)));
    }
    items.push(vgap(13.0));
    items.push(footer(t!("Pilune thêm một dòng vào cấu hình của công cụ và giữ bản sao cũ. Tắt là gỡ sạch", "Pilune backs up the config and adds one line. Turn off to remove it")));

    sub_page("hooks", header, items, 2.0, max_h)
}

fn hook_row(cx: &Cx, h: Hooked) -> Node<Action> {
    let name = hook_tool_name(h.tool);
    let sub = if h.on { t!("Đã gắn", "Installed") } else { t!("Chưa gắn", "Inactive") };
    let sw = cards::switch(cx, &format!("hook-{}", h.tool as u8), h.on);
    row([tool_badge(h.tool, false), two_lines(name, sub), sw])
        .gap(11.0)
        .pad(0.0, 8.0, 0.0, 8.0)
        .radius(12.0)
        .hover(WHITE.alpha(0.08))
        .key(Key::at("hook", h.tool as u8), Motion::Slide)
        .button(name, Action::Hook(h.tool, !h.on))
}

// ---- Tiện ích định dạng ----

fn vgap(h: f32) -> Node<Action> {
    Node::new(Kind::Space).size(1.0, h)
}

fn two_lines(top: &str, sub: &str) -> Node<Action> {
    col([ellipsis(top, 14.0, 600).color(WHITE), ellipsis(sub, 13.0, 500).color(MUTED)]).gap(0.0).grow()
}

fn footer(msg: &'static str) -> Node<Action> {
    let st = TextStyle {
        font: Default::default(),
        size: 13.0,
        weight: 500,
        spacing: 0.0,
        line: 1.25,
        lines: 3,
        strikethrough: false,
    };
    Node::new(Kind::Text(msg.into(), st)).color(MUTED)
}

pub(super) fn fmt_hm(secs: u32) -> String {
    if secs == 0 {
        return t!("0 phút", "0 min").into();
    }
    let mins = (secs / 60).max(1);
    match (mins / 60, mins % 60) {
        (0, m) => tf!("{m} phút", "{m} min"),
        (h, 0) => tf!("{h} giờ", "{h}h"),
        (h, m) => tf!("{h} giờ {m} phút", "{h}h {m}m"),
    }
}

fn fmt_running(since: Unix, now: Unix) -> String {
    let diff = now.saturating_sub(since).max(0);
    if since <= 0 {
        // Docker không cho biết chạy từ lúc nào.
        t!("đang chạy", "running").into()
    } else if diff < 60 {
        t!("mới chạy", "just started").into()
    } else if diff < 3_600 {
        tf!("chạy {} phút", "up {} min", diff / 60)
    } else if diff < 86_400 {
        tf!("chạy {} giờ", "up {}h", diff / 3_600)
    } else {
        tf!("chạy {} ngày", "up {}d", diff / 86_400)
    }
}

fn short_weekday(w: u8) -> &'static str {
    match w % 7 {
        0 => t!("T2", "Mon"),
        1 => t!("T3", "Tue"),
        2 => t!("T4", "Wed"),
        3 => t!("T5", "Thu"),
        4 => t!("T6", "Fri"),
        5 => t!("T7", "Sat"),
        _ => t!("CN", "Sun"),
    }
}

fn hook_tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Claude => "Claude Code",
        Tool::Codex => "Codex",
        Tool::Antigravity => "Antigravity",
        Tool::Cursor => "Cursor",
        Tool::CommandCode => "Command Code",
        Tool::OpenCode => "OpenCode",
        Tool::Other => t!("Công cụ khác", "Other tools"),
    }
}

pub(super) fn worktrees(cx: &Cx) -> Vec<Node<Action>> {
    let t = &cx.app.trees;
    let mut out = vec![
        row([
            text("Worktree", 16.0, 600).grow(),
            small_button(t!("Quay lại", "Back"), Action::TreePage(None)),
        ])
        .pad(0.0, 0.0, 0.0, 10.0),
    ];
    if t.busy {
        out.push(footer(t!("Đang kiểm tra worktree…", "Checking worktrees…")));
        return out;
    }
    if !t.confirm.is_empty() {
        out.push(text(tf!("Xoá {} worktree?", "Delete {} worktrees?" | "Delete {} worktree?" if t.confirm.len() == 1, t.confirm.len()), 15.0, 600));
        for r in &t.confirm {
            out.push(two_lines(&r.branch, &r.path).tip(&r.path).pad(0.0, 7.0, 0.0, 7.0));
        }
        out.push(footer(t!("Các nhánh Git vẫn được giữ lại.", "Git branches are kept.")));
        out.push(footer(t!("File bị .gitignore bỏ qua trong thư mục cũng bị xoá.", "Files ignored by .gitignore will also be deleted.")));
        out.push(
            row([
                small_button(t!("Huỷ", "Cancel"), Action::TreeCancel),
                small_button(t!("Xoá", "Delete"), Action::TreeConfirm).color(BAD),
            ])
            .gap(10.0)
            .pad(0.0, 12.0, 0.0, 0.0),
        );
        return out;
    }
    if t.error {
        out.push(footer(t!("Không hoàn tất được. Kiểm tra tên nhánh và trạng thái Git.", "Failed. Check the branch name and Git status.")))
    }
    out.push(super::widget::input(
        "tree-name",
        t!("Tên nhánh mới, nhấn Enter để tạo", "New branch, Enter to create"),
        348.0,
        Action::TreeCreate,
    ));
    if t.rows.iter().any(|r| r.merged && r.block.is_none()) {
        out.push(row([small_button(t!("Dọn các worktree đã gộp", "Remove merged worktrees"), Action::TreeAsk(None))]).pad(0.0, 10.0, 0.0, 2.0));
    }
    for r in &t.rows {
        let mut head = vec![ellipsis(&r.branch, 14.0, 600).grow().tip(&r.path)];
        if r.merged {
            head.push(text(t!("Đã gộp", "Merged"), 12.0, 600).color(OK))
        }
        let mut details = vec![];
        if let Some(n) = r.dirty {
            details.push(tf!("{n} file chưa commit", "{n} uncommitted files"))
        }
        if let Some((a, b)) = r.delta.filter(|&d| d != (0, 0)) {
            details.push(tf!("hơn nhánh chính {a} commit, kém {b}", "{a} ahead, {b} behind main"))
        }
        let mut parts = vec![row(head).gap(8.0)];
        if !details.is_empty() {
            parts.push(text(details.join(" · "), 13.0, 500).color(MUTED))
        }
        if r.changed > 0 {
            let size = r.bytes.map(pilune_core::fmt::bytes).unwrap_or_else(|| "…".into());
            parts.push(
                text(
                    tf!("Sửa {} · {size}", "Edited {} · {size}", pilune_core::fmt::ago(r.changed, cx.app.unix())),
                    13.0,
                    500,
                )
                .color(MUTED),
            );
        }
        let mut actions = vec![
            small_button(
                t!("Mở", "Open"),
                Action::RepoOpen(r.path.clone(), pilune_core::msg::RepoIn::Default),
            ),
            small_button(
                "VS Code",
                Action::RepoOpen(r.path.clone(), pilune_core::msg::RepoIn::Code),
            ),
            small_button(
                "Terminal",
                Action::RepoOpen(r.path.clone(), pilune_core::msg::RepoIn::Terminal),
            ),
            small_button(t!("Chép", "Copy"), Action::Copy(r.path.clone())).tip(t!("Chép đường dẫn", "Copy path")),
        ];
        if let Some(reason) = &r.block {
            actions.push(text(t!("Xoá", "Delete"), 13.0, 600).color(WHITE.alpha(0.34)));
            parts.push(ellipsis(reason, 12.0, 500).color(MUTED).tip(reason));
        } else {
            actions.push(small_button(t!("Xoá", "Delete"), Action::TreeAsk(Some(r.path.clone()))).color(BAD))
        }
        parts.push(row(actions).gap(6.0).pad(0.0, 4.0, 0.0, 0.0));
        out.push(
            col(parts)
                .gap(2.0)
                .pad(0.0, 10.0, 0.0, 6.0)
                .key(Key::at("worktree", &r.path), Motion::Slide),
        );
    }
    out
}

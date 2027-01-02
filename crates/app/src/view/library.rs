//! Ba thẻ của Đợt 3 và cụm trên thanh của chúng: Git, GitHub, hình nền.

use pilune_core::{t, tf};
use std::path::Path;

use pilune_core::color::{BAD, BLACK, Color, MUTED, OK, TILE, TILE2, WARN, WHITE};
use pilune_core::data::{Ci, GitHubState, Pull, Repo, Unix, Wall, WallTab, WallsState};
use pilune_core::fmt;
use pilune_core::widget::time::{date_of, day_number, weekday_of};
use pilune_core::msg::{Action, Card, Place, RepoIn};
use pilune_ui::node::{Align, Key, Len, Motion, Node, col, icon, pic, row, space, stack, text};

use super::cards::{blank, heading, note, title};
use super::{Cx, ellipsis, single_line};

const HOVER: Color = WHITE.alpha(0.07);
const CHIP: Color = WHITE.alpha(0.12);
const CHIP_HOVER: Color = WHITE.alpha(0.18);
const HEAT_WEEKS: usize = 26;
const HEAT_GAP: f32 = 3.0;
const HEAT_CELL: f32 = (350.0 - HEAT_GAP * (HEAT_WEEKS as f32 - 1.0)) / HEAT_WEEKS as f32;
const THUMB_W: f32 = 170.0;
/// Tên và tác giả bên dưới ảnh.
const TITLE_H: f32 = 37.25;

fn short_ago(from: Unix, now: Unix) -> String {
    let s = fmt::ago(from, now);
    s.strip_suffix(t!(" trước", " ago")).unwrap_or(&s).to_string()
}

fn repo_state(r: &Repo) -> String {
    let mut parts = Vec::with_capacity(3);
    let branch = single_line(&r.branch);
    if !branch.is_empty() {
        parts.push(branch);
    }
    if r.dirty > 0 {
        parts.push(tf!("{} file chưa commit", "{} uncommitted files", r.dirty));
    }
    if r.ahead > 0 {
        parts.push(tf!("{} commit chưa đẩy", "{} unpushed commits", r.ahead));
    }
    if r.dirty == 0 && r.ahead == 0 {
        parts.push(t!("sạch", "clean").into());
    }
    parts.join(", ")
}

fn action_button(cx: &Cx, label: &str, primary: bool, action: Option<Action>) -> Node<Action> {
    let (bg, fg, hover) = if primary {
        (cx.theme().accent, BLACK, WHITE.alpha(0.15))
    } else {
        (CHIP, WHITE, CHIP_HOVER)
    };
    let btn = row([text(label, 14.0, 600).color(fg)])
        .h(Len::Px(36.0))
        .center()
        .bg(bg)
        .radius(12.0);
    match action {
        Some(a) => btn.hover(hover).button(label, a),
        None => btn.opacity(0.45),
    }
}

/// Pha `accent` với nền trắng 9% theo `color-mix(in srgb, ...)` của mockup.
fn mix_heat(accent: Color, ratio: f32) -> Color {
    let p = ratio.clamp(0.0, 1.0);
    if p <= 0.0 {
        return WHITE.alpha(0.09);
    }
    let a_bg = 0.09_f32;
    let a = p + (1.0 - p) * a_bg;
    let ch = |c: u8| ((p * f32::from(c) + (1.0 - p) * a_bg * 255.0) / a).round().clamp(0.0, 255.0) as u8;
    Color { r: ch(accent.r), g: ch(accent.g), b: ch(accent.b), a }
}

/// Số được vẽ đậm hết cỡ. Một ngày đột biến không được làm mờ mọi ngày còn lại, nên chặn ở bốn lần mức thường.
fn heat_top(vals: &[u32]) -> f32 {
    let mut busy: Vec<u32> = vals.iter().copied().filter(|v| *v > 0).collect();
    busy.sort_unstable();
    let (Some(most), Some(usual)) = (busy.last(), busy.get(busy.len() / 2)) else { return 1.0 };
    (*most).min(usual.saturating_mul(4)) as f32
}

fn today_slot(weekday: u8) -> usize {
    (HEAT_WEEKS - 1) * 7 + usize::from(weekday % 7)
}

fn heatmap_values(days: &[u32], weekday: u8) -> [u32; HEAT_WEEKS * 7] {
    let today_slot = today_slot(weekday);
    std::array::from_fn(|idx| {
        if idx > today_slot {
            return 0;
        }
        let back = today_slot - idx;
        if back < days.len() { days[days.len() - 1 - back] } else { 0 }
    })
}

// ---- Thẻ Git ----

/// Phần trong của thẻ Git, dùng chung cho thẻ và trang Dự án.
pub(super) fn project(cx: &Cx) -> Vec<Node<Action>> {
    if cx.app.trees.root.is_some() {
        return super::coding::worktrees(cx);
    }
    let mut out = vec![title("Git").pad(0.0, 0.0, 0.0, 12.0)];
    let Some(p) = &cx.app.coding.project else {
        out.push(note(t!("Chưa thấy dự án Git nào", "No Git projects found")));
        return out;
    };

    let badge = row([icon("k-branch", 25.0)]).size(38.0, 38.0).center().bg(CHIP).radius(11.0);
    let info = col([
        ellipsis(&p.repo.name, 16.0, 600),
        ellipsis(repo_state(&p.repo), 13.0, 500).color(MUTED),
    ])
    .grow();
    out.push(row([badge, info]).gap(11.0).pad(0.0, 0.0, 0.0, 7.0));

    let tree_link = |r: &Repo| {
        cx.app.trees.counts.get(&r.path).filter(|&&n| n >= 2).map(|n| {
            row([text(tf!("{n} worktree", "{n} worktrees"), 13.0, 600).color(cx.theme().accent)])
                .h(Len::Px(28.0))
                .button(t!("Xem worktree", "View worktrees"), Action::TreePage(Some(r.path.clone())))
        })
    };
    out.extend(tree_link(&p.repo));
    for c in p.changes.iter().take(6) {
        let rem_w = if c.removed < 100 { Len::Px(26.0) } else { Len::Fit };
        out.push(
            row([
                ellipsis(&c.path, 14.0, 500).grow(),
                text(format!("+{}", c.added), 14.0, 500).color(OK),
                text(format!("\u{2212}{}", c.removed), 14.0, 500).color(BAD).w(rem_w).justify(Align::End),
            ])
            .h(Len::Px(28.0))
            .gap(10.0),
        );
    }

    let others: Vec<&Repo> = cx.app.start.repos.iter().filter(|r| r.path != p.repo.path).take(3).collect();
    if !others.is_empty() {
        out.push(heading(t!("Dự án khác", "Other projects")));
        let now = cx.app.unix();
        for r in others {
            let lines = col([
                ellipsis(&r.name, 14.0, 600),
                ellipsis(repo_state(r), 13.0, 500).color(MUTED),
            ])
            .grow();
            let when = ellipsis(short_ago(r.used, now), 13.0, 500).color(MUTED).max_w(110.0);
            out.push(
                row([lines, when])
                    .gap(11.0)
                    .pad(0.0, 7.0, 0.0, 7.0)
                    .radius(10.0)
                    .hover(HOVER)
                    .button(&r.name, Action::RepoOpen(r.path.clone(), RepoIn::Default)),
            );
            out.extend(tree_link(r));
        }
    }

    let open_label = if cx.app.config.t3code.enabled { t!("Mở bằng T3 Code", "Open in T3 Code") } else { t!("Mở bằng VS Code", "Open in VS Code") };
    out.push(
        row([
            action_button(cx, open_label, true, Some(Action::RepoOpen(p.repo.path.clone(), RepoIn::Default))).grow(),
            action_button(cx, if cx.app.config.pilune_terminal() { t!("Terminal của Pilune", "Pilune terminal") } else { t!("Mở Terminal", "Open terminal") }, false, Some(Action::RepoOpen(p.repo.path.clone(), RepoIn::Terminal))).grow(),
        ])
        .gap(8.0)
        .pad(0.0, 14.0, 0.0, 0.0),
    );
    out
}

// ---- Thẻ GitHub ----

pub(super) fn github(cx: &Cx) -> Vec<Node<Action>> {
    let days = cx.app.coding.days(&cx.app.clock);
    let Some(g) = cx.app.coding.github.as_ref().filter(|g| g.state != GitHubState::LoggedOut) else {
        // Chưa đăng nhập thì vẫn có số commit trên máy này.
        let (why, name, action) = match &cx.app.coding.github {
            Some(_) => (t!("Đăng nhập để xem PR và CI.", "Sign in to see PRs and CI."), t!("Đăng nhập GitHub", "Sign in to GitHub"), Action::GitHubLogin),
            None => (t!("Cài GitHub CLI rồi đăng nhập để xem PR và CI.", "Install GitHub CLI and sign in to see PRs and CI."), t!("Tải GitHub CLI", "Get GitHub CLI"), Action::Url("https://cli.github.com".into())),
        };
        let mut out = vec![title("GitHub").pad(0., 0., 0., 12.)];
        if !days.is_empty() {
            let today = days.last().copied().unwrap_or(0);
            out.push(text(tf!("{today} commit hôm nay trên máy này", "{today} local commits today"), 14.0, 600));
            out.push(github_heat(cx, &days).pad(0.0, 12.0, 0.0, 12.0));
        }
        out.push(note(why));
        out.push(row([action_button(cx, name, true, Some(action)).pad(15.0, 0.0, 15.0, 0.0)]).pad(0.0, 12.0, 0.0, 0.0));
        return out;
    };

    let mut out = Vec::new();
    if g.state == GitHubState::Unreadable {
        let msg = if g.read_at > 0 {
            tf!("không đọc được, số lúc {}", "unavailable, as of {}", fmt::reset_time(&cx.app.clock, &cx.app.config.clock, g.read_at))
        } else {
            t!("không đọc được", "unavailable").into()
        };
        out.push(
            row([title("GitHub"), space(), ellipsis(msg, 13.0, 500).color(MUTED)])
                .gap(8.0)
                .pad(0.0, 0.0, 0.0, 12.0),
        );
    } else {
        out.push(title("GitHub").pad(0., 0., 0., 12.));
    }

    let today = days.last().copied().unwrap_or(0);
    let stat = |n: usize, label: &str| {
        col([
            text(n.to_string(), 20.0, 600),
            text(label, 12.0, 500).color(MUTED).pad(0.0, 1.0, 0.0, 0.0),
        ])
        .h(Len::Px(60.5))
        .pad(12.0, 9.0, 12.0, 9.0)
        .bg(TILE2)
        .radius(13.0)
        .grow()
    };
    out.push(
        row([
            stat(g.reviews.len(), t!("chờ xem", "to review")),
            stat(g.mine.len(), t!("PR mở", "Open PRs")),
            stat(today as usize, t!("hôm nay", "today")),
        ])
        .gap(8.0),
    );

    out.push(github_heat(cx, &days).pad(0.0, 12.0, 0.0, 0.0));
    if cx.app.coding.commits.days.iter().any(|&v| v != 0) {
        out.push(text(t!("Tính cả kho riêng và nhánh khác trên máy.", "Includes local private repos and other branches."), 12.0, 500).color(MUTED).pad(0.0, 8.0, 0.0, 0.0));
    }

    let now = cx.app.unix();
    if !g.reviews.is_empty() {
        out.push(heading(t!("Chờ bạn xem", "Your review")));
        for pr in &g.reviews {
            out.push(pull_row(pr, false, now));
        }
    }
    if !g.mine.is_empty() {
        out.push(heading(t!("PR của bạn", "Your PRs")));
        for pr in &g.mine {
            out.push(pull_row(pr, true, now));
        }
    }

    let open_gh = action_button(cx, t!("Mở GitHub", "Open GitHub"), false, Some(Action::Url("https://github.com".into())))
        .pad(15.0, 0.0, 15.0, 0.0);
    out.push(row([open_gh]).pad(0.0, 14.0, 0.0, 0.0));
    out
}

/// Ô đậm nhạt của 26 tuần gần nhất, số cuối là hôm nay.
pub(super) fn heat(cx: &Cx, days: &[u32]) -> Node<Action> {
    heat_grid(cx, days, false)
}

fn github_heat(cx: &Cx, days: &[u32]) -> Node<Action> {
    let c = &cx.app.clock;
    let start = day_number(c.year, c.month, c.day) - today_slot(c.weekday) as i64;
    let mut labels = Vec::new();
    let mut last = 0;
    for week in 0..HEAT_WEEKS {
        let (_, month, day) = date_of(start + week as i64 * 7);
        // Cột thứ Hai đầu tiên của tháng. Bỏ nhãn sát mép hoặc quá gần nhãn trước.
        if week != 0 && (day > 7 || week - last < 3 || week + 2 >= HEAT_WEEKS) { continue; }
        let short = fmt::month(month);
        let label = text(tf!("T{month}", "{short}"), 12., 500).color(MUTED);
        let x = week as f32 * (HEAT_CELL + HEAT_GAP);
        labels.push(row([label]).pad(x, 0., 0., 0.));
        last = week;
    }
    col([stack(labels).size(350., 20.).key(Key::of("github-months"), Motion::Jump), heat_grid(cx, days, true)])
}

fn day_label(cx: &Cx, date: i64, n: u32) -> String {
    let (y, m, d) = date_of(date);
    let weekday = [
        t!("Thứ Hai", "Monday"), t!("Thứ Ba", "Tuesday"), t!("Thứ Tư", "Wednesday"),
        t!("Thứ Năm", "Thursday"), t!("Thứ Sáu", "Friday"), t!("Thứ Bảy", "Saturday"),
        t!("Chủ nhật", "Sunday"),
    ][weekday_of(date) as usize];
    let count = match n {
        0 => t!("Không có commit", "No commits").into(),
        1 => "1 commit".to_owned(),
        _ => tf!("{n} commit", "{n} commits"),
    };
    let month = fmt::month(m);
    let mut label = tf!("{weekday}, {d:02}/{m:02}/{y} · {count}", "{weekday}, {month} {d}, {y} · {count}");
    if let Some(top) = cx.app.coding.commits.top.get(&date) {
        let names = top.iter().take(2).map(|(name, count)| {
            let mut short: String = name.chars().take(12).collect();
            if short.len() < name.len() { short.push('…'); }
            format!("{short} ({count})")
        }).collect::<Vec<_>>();
        label.push('\n');
        label.push_str(&names.join("  ·  "));
    }
    label
}

fn heat_grid(cx: &Cx, days: &[u32], github: bool) -> Node<Action> {
    let clock = &cx.app.clock;
    let today = day_number(clock.year, clock.month, clock.day);
    let today_slot = today_slot(clock.weekday);
    let vals = heatmap_values(days, clock.weekday);
    let top = heat_top(&vals);
    let accent = cx.theme().accent;
    let cols: Vec<Node<Action>> = (0..HEAT_WEEKS)
        .map(|w| {
            let cells: Vec<Node<Action>> = (0..7)
                .map(|d| {
                    let i = w * 7 + d;
                    let v = vals[i];
                    let cell = blank(Len::Px(HEAT_CELL), HEAT_CELL).radius(2.5);
                    if github && i > today_slot { return cell; }
                    let cell = cell.bg(mix_heat(accent, v as f32 / top));
                    if github {
                        let date = today - (today_slot - i) as i64;
                        cell.hover(WHITE.alpha(0.88)).instant_tip(day_label(cx, date, v))
                    } else { cell }
                })
                .collect();
            col(cells).gap(HEAT_GAP)
        })
        .collect();
    row(cols).gap(HEAT_GAP)
}

fn pull_row(pr: &Pull, show_ci: bool, now: Unix) -> Node<Action> {
    let repo = single_line(&pr.repo);
    let (dot, sub) = if show_ci {
        match pr.ci {
            Ci::Passed => (Some(OK), tf!("{repo} #{}, CI đã qua", "{repo} #{}, CI passed", pr.number)),
            Ci::Running => (Some(WARN), tf!("{repo} #{}, CI đang chạy", "{repo} #{}, CI running", pr.number)),
            Ci::Failed(n) => (Some(BAD), tf!("{repo} #{}, {} test lỗi", "{repo} #{}, {} tests failed" | "{repo} #{}, {} test failed" if n.max(1) == 1, pr.number, n.max(1))),
            Ci::None => (None, format!("{repo} #{}", pr.number)),
        }
    } else {
        (None, format!("{repo} #{}", pr.number))
    };
    let mut kids = Vec::with_capacity(3);
    if let Some(color) = dot {
        kids.push(blank(Len::Px(7.0), 7.0).bg(color).radius(3.5));
    }
    kids.push(
        col([
            ellipsis(&pr.title, 14.0, 600),
            ellipsis(sub, 13.0, 500).color(MUTED),
        ])
        .grow(),
    );
    kids.push(ellipsis(short_ago(pr.updated, now), 13.0, 500).color(MUTED).max_w(110.0));
    row(kids)
        .gap(11.0)
        .pad(0.0, 7.0, 0.0, 7.0)
        .radius(10.0)
        .hover(HOVER)
        .button(&pr.title, Action::Url(pr.url.clone()))
}

// ---- Thẻ hình nền ----

pub(super) fn walls(cx: &Cx, tab: WallTab) -> Vec<Node<Action>> {
    let tabs = [
        (WallTab::Art, t!("Tranh", "Art")),
        (WallTab::Nature, t!("Phong cảnh", "Nature")),
        (WallTab::Minimal, t!("Tối giản", "Minimal")),
        (WallTab::Mine, t!("Của tôi", "Mine")),
    ];
    let mut out = vec![title(t!("Hình nền", "Wallpaper")).pad(0.0, 0.0, 0.0, 12.0)];

    let picked = tabs.iter().position(|(t, _)| *t == tab).unwrap_or(0);
    let mark = blank(Len::Px(85.0), 34.0)
        .bg(WHITE.alpha(0.2))
        .radius(10.0)
        .key(Key::of("walls-tab"), Motion::Stretch);
    let buttons: Vec<Node<Action>> = tabs
        .iter()
        .enumerate()
        .map(|(i, &(t, name))| {
            row([text(name, 13.0, 600).color(if i == picked { WHITE } else { MUTED })])
                .center()
                .size(85.0, 34.0)
                .radius(10.0)
                .button(name, Action::Open(Place::Card(Card::Walls(t))))
        })
        .collect();
    let tabs = stack([
        row([mark]).pad(2.0 + picked as f32 * 87.0, 2.0, 0.0, 0.0),
        row(buttons).gap(2.0).pad(2.0, 2.0, 2.0, 2.0),
    ])
    .size(350.0, 38.0)
    .bg(BLACK.alpha(0.28))
    .radius(12.0);
    out.push(row([tabs]).pad(0.0, 0.0, 0.0, 12.0));

    let data = cx.app.coding.walls.as_ref().filter(|w| w.ask == tab.into());
    let state = data.map_or(WallsState::Loading, |w| w.state);
    let current_id = data.and_then(|w| w.current.get(cx.monitor)).and_then(|c| c.as_deref());
    let busy_id = data.and_then(|w| w.busy.as_deref());
    let undo = data.is_some_and(|w| w.undo);

    match state {
        WallsState::Offline => out.push(note(t!("Không có mạng và chưa có ảnh lưu sẵn", "Offline with no saved images")).pad(0.0, 12.0, 0.0, 12.0)),
        WallsState::Empty => out.push(note(t!("Thư mục chưa có ảnh nào", "No images in folder")).pad(0.0, 12.0, 0.0, 12.0)),
        WallsState::Loading => {
            let list = data.map_or(&[][..], |w| w.list.as_slice());
            let cells: Vec<Node<Action>> = (0..6)
                .map(|i| match list.get(i) {
                    Some(w) => wall_cell(cx, w, current_id == Some(w.id.as_str()), busy_id == Some(w.id.as_str()), THUMB_W, Action::WallSet(w.id.clone())),
                    None => wall_placeholder(THUMB_W),
                })
                .collect();
            out.push(wall_grid(cells));
        }
        WallsState::Ok => {
            let list = data.map_or(&[][..], |w| w.list.as_slice());
            if list.is_empty() {
                out.push(note(t!("Chưa có ảnh nào", "No images")).pad(0.0, 12.0, 0.0, 12.0));
            } else {
                let cells: Vec<Node<Action>> = list
                    .iter()
                    .take(6)
                    .map(|w| wall_cell(cx, w, current_id == Some(w.id.as_str()), busy_id == Some(w.id.as_str()), THUMB_W, Action::WallSet(w.id.clone())))
                    .collect();
                out.push(wall_grid(cells));
            }
        }
    }

    let mut buttons = vec![
        action_button(cx, t!("Đổi ngẫu nhiên", "Shuffle"), true, Some(Action::WallRandom)).grow(),
        action_button(cx, t!("Trả ảnh cũ", "Restore"), false, undo.then_some(Action::WallUndo)).grow(),
    ];
    if tab == WallTab::Mine {
        buttons.insert(1, action_button(cx, t!("Chọn file", "Browse"), false, Some(Action::WallPick)).grow());
    }
    out.push(
        row(buttons)
        .gap(8.0)
        .pad(0.0, 14.0, 0.0, 0.0),
    );
    out.push(ellipsis(wall_source(cx, tab), 13.0, 500).color(MUTED).pad(0.0, 13.0, 0.0, 0.0));
    out
}

fn wall_grid(cells: Vec<Node<Action>>) -> Node<Action> {
    let rows: Vec<Node<Action>> = cells
        .chunks(2)
        .map(|pair| row(pair.to_vec()).gap(10.0).align(Align::Start))
        .collect();
    col(rows).gap(12.0)
}

pub(super) fn wall_placeholder(w: f32) -> Node<Action> {
    let h = w * 9.0 / 16.0;
    col([blank(Len::Px(w), h).bg(TILE).radius(12.0), blank(Len::Px(w), TITLE_H)]).size(w, h + TITLE_H)
}

pub(super) fn wall_cell(cx: &Cx, w: &Wall, current: bool, busy: bool, width: f32, set: Action) -> Node<Action> {
    let height = width * 9.0 / 16.0;
    let img = match &w.thumb {
        Some(p) => pic(p, width, height).radius(12.0),
        None => blank(Len::Px(width), height).bg(TILE).radius(12.0),
    };
    let img = if busy { img.opacity(0.5) } else { img };
    let preview = if current || busy {
        let mut layers = Vec::with_capacity(4);
        if current {
            // Vòng chọn nở ra ngoài ảnh 2 px đen + 2 px màu nhấn, khớp box-shadow của mockup.
            layers.push(blank(Len::Px(width + 8.0), height + 8.0).bg(cx.theme().accent).radius(16.0));
            layers.push(blank(Len::Px(width + 4.0), height + 4.0).bg(BLACK).radius(14.0));
        }
        layers.push(img);
        if busy {
            let badge = row([text(t!("Đang tải", "Loading"), 13.0, 600).color(WHITE)])
                .h(Len::Px(24.0))
                .pad(10.0, 0.0, 10.0, 0.0)
                .center()
                .bg(BLACK.alpha(0.65))
                .radius(12.0);
            layers.push(row([badge]).size(width, height).center());
        }
        stack(layers).size(width, height).center()
    } else {
        img
    };
    col([
        preview,
        ellipsis(&w.title, 13.0, 600).h(Len::Px(22.25)).pad(0.0, 6.0, 0.0, 0.0),
        ellipsis(&w.by, 12.0, 500).h(Len::Px(15.0)).color(MUTED),
    ])
    .size(width, height + TITLE_H)
    .button(&w.title, set)
}

pub(super) fn wall_source(cx: &Cx, tab: WallTab) -> String {
    match tab {
        WallTab::Art => t!("Tranh CC0 của Bảo tàng Nghệ thuật Cleveland", "CC0 art from Cleveland Museum of Art").into(),
        WallTab::Nature | WallTab::Minimal => t!("Ảnh từ wallhaven.cc", "From wallhaven.cc").into(),
        WallTab::Mine => {
            let dir = cx.app.config.wallpaper.folder.trim();
            if dir.is_empty() {
                t!("Thư mục Ảnh", "Pictures").into()
            } else {
                Path::new(dir)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(dir)
                    .to_string()
            }
        }
    }
}

// ---- Ba cụm trên thanh ----

/// Nội dung cụm, chưa có nền. Chỉ gọi khi [`super::bar`] thấy có dữ liệu.
pub(super) fn project_cluster(cx: &Cx) -> Node<Action> {
    let notch = cx.notch();
    let sub_color = if notch { WHITE.alpha(0.82) } else { MUTED };
    let mut kids = vec![icon("k-branch", 17.0)];
    if let Some(p) = &cx.app.coding.project {
        kids.push(ellipsis(&p.repo.branch, 14.5, 600).max_w(120.0));
        if p.repo.dirty > 0 {
            kids.push(text(tf!("{} file", "{} files" | "{} file" if p.repo.dirty == 1, p.repo.dirty), 14.5, 500).color(sub_color));
        } else if p.repo.ahead > 0 {
            kids.push(text(tf!("{} commit", "{} commits" | "{} commit" if p.repo.ahead == 1, p.repo.ahead), 14.5, 500).color(sub_color));
        }
    }
    row(kids).gap(8.0).button("Git", Action::Toggle(Place::Card(Card::Project)))
}

pub(super) fn github_cluster(cx: &Cx) -> Node<Action> {
    let mut kids = vec![icon("m-github", 16.0).color(WHITE)];
    let days = cx.app.coding.days(&cx.app.clock);
    if days.is_empty() {
        kids.push(text("GitHub", 14.5, 500).color(if cx.notch() { WHITE.alpha(0.82) } else { MUTED }));
    } else {
        kids.push(text(tf!("{} hôm nay", "{} today", days[days.len() - 1]), 14.5, 600));
        let week = &days[days.len().saturating_sub(7)..];
        let (top, light) = (heat_top(week), cx.theme().accent_light);
        // Ngày có đóng góp phải đậm hơn hẳn ngày trống, dù chỉ một commit.
        let squares = week.iter().map(|&v| {
            let op = if v == 0 { 0.25 } else { 0.45 + (v as f32 / top).min(1.0) * 0.55 };
            blank(Len::Px(6.0), 6.0).bg(light.alpha(op)).radius(1.5)
        });
        kids.push(row(squares.collect::<Vec<_>>()).gap(2.5));
    }
    row(kids).gap(8.0).button("GitHub", Action::Toggle(Place::Card(Card::GitHub)))
}

pub(super) fn walls_cluster(cx: &Cx) -> Node<Action> {
    let thumb = match &cx.theme().thumb {
        Some(p) if cx.edge.vertical() => pic(p, 28., 28.).radius(9.),
        Some(p) => pic(p, 42.0, 26.0).radius(13.0),
        None => blank(Len::Px(42.0), 26.0).bg(TILE).radius(13.0),
    };
    let tab = match cx.app.open.as_ref().filter(|o| o.monitor == cx.monitor).map(|o| &o.place) {
        Some(Place::Card(Card::Walls(t))) => *t,
        _ => WallTab::Art,
    };
    row([thumb]).button(t!("Hình nền", "Wallpaper"), Action::Toggle(Place::Card(Card::Walls(tab))))
}

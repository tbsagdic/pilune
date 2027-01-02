//! Alt+Tab.

use crate::app::App;
use crate::data::{AppWindow, MonitorId, WindowId};
use crate::msg::{Effect, Hot};
use crate::search::bare;

/// Đang giữ Alt để chọn cửa sổ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub monitor: MonitorId,
    pub show_at: crate::data::Ms,
    /// Đã lọc theo `filter`. Dùng gần nhất đứng trước. Tên và icon tra trong `App::apps`.
    pub windows: Vec<WindowId>,
    pub picked: usize,
    pub hover: Option<WindowId>,
    pub filter: String,
    /// Offer the desktop next to a single window.
    pub desktop: bool,
}

impl Switch {
    pub fn has_desktop(&self) -> bool {
        self.desktop && self.filter.is_empty() && self.windows.len() == 1
    }

    fn count(&self) -> usize {
        self.windows.len() + usize::from(self.has_desktop())
    }
}

impl App {
    /// Alt+Tab stays in the workspace being worked on.
    fn switch_stays(&self) -> bool {
        self.config.start.alt_tab_this_workspace && self.workspaces.is_some()
    }

    /// The user wants to see this window in Alt+Tab. One that is in no workspace is on screen in all of them.
    fn switch_shows(&self, monitor: MonitorId, w: &AppWindow) -> bool {
        let away = || self.workspaces.iter().flatten().any(|d| !d.focused && d.windows.contains(&w.id));
        (!self.config.start.alt_tab_this_screen || w.monitor == monitor) && !(self.switch_stays() && away())
    }

    /// Mọi cửa sổ khớp bộ lọc, dùng gần nhất đứng trước.
    fn switch_windows(&self, monitor: MonitorId, filter: &str) -> Vec<WindowId> {
        let filter = bare(filter);
        let skip = self.drawer.skip_windows();
        let mut all: Vec<_> = self
            .apps
            .iter()
            .flat_map(|a| a.windows.iter().map(move |w| (a, w)))
            .filter(|(_, w)| !skip.contains(&w.id))
            .filter(|(_, w)| self.switch_shows(monitor, w))
            .filter(|(a, w)| filter.is_empty() || bare(&w.title).contains(&filter) || bare(&a.name).contains(&filter))
            .map(|(_, w)| (w.used, w.id))
            .collect();
        all.sort_by_key(|w| std::cmp::Reverse(w.0));
        all.into_iter().map(|w| w.1).collect()
    }

    pub(crate) fn switch_key(&mut self, mon: MonitorId, key: Hot, fx: &mut Vec<Effect>) {
        let Some(s) = &mut self.switch else {
            if let Hot::Switch { back } = key {
                self.switch_open(mon, back, fx);
            }
            return;
        };
        let n = s.count();
        match key {
            Hot::Switch { .. } if n == 0 => {}
            Hot::Switch { back } => s.picked = (s.picked + if back { n - 1 } else { 1 }) % n,
            Hot::Jump(i) if i < n => s.picked = i,
            Hot::Type(c) => {
                s.filter.push(c);
                self.switch_filter();
            }
            Hot::Erase => {
                s.filter.pop();
                self.switch_filter();
            }
            Hot::Close => fx.extend(s.windows.get(s.picked).map(|w| Effect::CloseWindow(*w))),
            Hot::Cancel => self.switch = None,
            Hot::Commit => {
                if let Some(&id) = s.windows.get(s.picked) {
                    fx.push(Effect::Activate(id));
                    self.switch = None;
                } else if s.has_desktop() {
                    self.switch_desktop(fx);
                } else {
                    self.switch = None;
                }
            }
            Hot::Jump(_)
            | Hot::Win
            | Hot::Number(_)
            | Hot::Control
            | Hot::Tray
            | Hot::Clips
            | Hot::Notices
            | Hot::Search
            | Hot::Quick
            | Hot::TaskManager
            | Hot::NewWindow(_)
            | Hot::Bar
            | Hot::LastActive(_)
            | Hot::AppMenu(_)
            | Hot::VolumeUp
            | Hot::VolumeDown
            | Hot::VolumeMute
            | Hot::LockKey { .. }
            | Hot::Terminal
            | Hot::Chat
            | Hot::Workspace(_)
            | Hot::ToWorkspace(_)
            | Hot::LastWorkspace
            | Hot::Tile(_)
            | Hot::Own { .. }
            | Hot::Mode(_)
            | Hot::Snap
            | Hot::Record => {}
        }
    }

    fn switch_open(&mut self, monitor: MonitorId, back: bool, fx: &mut Vec<Effect>) {
        let windows = self.switch_windows(monitor, "");
        if windows.is_empty() {
            return;
        }
        let had_panel = self.open.is_some() && windows.len() == 1;
        self.set_open(None, fx);
        // Cửa sổ đầu là cái đang dùng, nên chọn cái kế. Đang ở desktop thì cái đầu mới là cái cần tới.
        let using = self.apps.iter().flat_map(|a| &a.windows).any(|w| {
            w.id == windows[0] && (w.active || (had_panel && !w.minimized))
        });
        // Without it a quick press in a workspace with one window would minimize that window.
        let desktop = !self.switch_stays();
        let picked = if back && windows.len() > 1 { windows.len() - 1 } else { usize::from(using && (desktop || windows.len() > 1)) };
        // Khi có game, cho cú bấm nhanh đi thẳng tới đích dù độ trễ thường đặt bằng 0.
        // Con trỏ có thể ở màn hình khác với cửa sổ đang nhận phím.
        let minimum = if self.fullscreen.contains(&true) { 100 } else { 0 };
        let show_at = self.now.saturating_add(self.config.start.alt_tab_delay.clamp(minimum, 2000));
        self.switch = Some(Switch { hover: None, monitor, windows, picked, filter: String::new(), show_at, desktop });
    }

    pub fn visible_switch(&self) -> Option<&Switch> {
        self.switch.as_ref().filter(|s| self.now >= s.show_at)
    }

    fn switch_filter(&mut self) {
        let Some(s) = self.switch.as_ref() else { return };
        let windows = self.switch_windows(s.monitor, &s.filter);
        if let Some(s) = &mut self.switch {
            (s.windows, s.picked, s.hover) = (windows, 0, None);
        }
    }

    pub(crate) fn switch_desktop(&mut self, fx: &mut Vec<Effect>) {
        if let Some(s) = &self.switch
            && s.has_desktop()
        {
            fx.push(Effect::Minimize(s.windows[0]));
            self.switch = None;
        }
    }

    pub(crate) fn switch_click(&mut self, id: WindowId, fx: &mut Vec<Effect>) {
        self.switch = None;
        fx.push(Effect::Activate(id));
    }

    /// Danh sách cửa sổ vừa đổi trong lúc đang chọn: bỏ cửa sổ đã đóng, không xếp lại và không thêm cửa sổ mới,
    /// để các ô không nhảy chỗ dưới tay người dùng.
    pub(crate) fn switch_sync(&mut self) {
        let Some(monitor) = self.switch.as_ref().map(|s| s.monitor) else { return };
        let shown: Vec<WindowId> =
            self.apps.iter().flat_map(|a| &a.windows).filter(|w| self.switch_shows(monitor, w)).map(|w| w.id).collect();
        let Some(s) = &mut self.switch else { return };
        let alive = |id: &WindowId| shown.contains(id);
        // Còn lại một cửa sổ thì mới có ô Màn hình nền: người dùng không chọn nó nên đừng nhảy sang.
        let on_desktop = s.picked >= s.windows.len();
        let gone_before = s.windows.iter().take(s.picked).filter(|id| !alive(id)).count();
        s.windows.retain(alive);
        let room = if on_desktop { s.count() } else { s.windows.len() };
        s.picked = (s.picked - gone_before).min(room.saturating_sub(1));
        if s.windows.is_empty() && s.filter.is_empty() {
            self.switch = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{AppEntry, AppWindow, Saved};
    use crate::msg::{Action, Event, Msg};

    fn entries(ids: &[(WindowId, u64)]) -> Vec<AppEntry> {
        let newest = ids.iter().map(|w| w.1).max();
        ids.iter()
            .map(|&(id, used)| AppEntry {
                id: format!("app{id}"),
                name: format!("Ứng dụng {id}"),
                icon: None,
                windows: vec![AppWindow {
                    id,
                    title: if id == 3 { "Báo cáo".into() } else { format!("Cửa sổ {id}") },
                    monitor: 0,
                    minimized: false,
                    active: Some(used) == newest,
                    attention: false,
                    used,
                }],
            })
            .collect()
    }

    /// Bốn cửa sổ, dùng gần nhất trước: 1, 3, 4, 2.
    fn app() -> App {
        let mut app = App::new(Config::default(), Saved::default());
        app.on(0, Msg::Event(Event::Apps(entries(&[(1, 90), (2, 10), (3, 80), (4, 70)]))));
        app
    }

    fn key(app: &mut App, k: Hot) -> Vec<Effect> {
        app.on(app.now + 1, Msg::Do(1, Action::Hot(k)))
    }

    const NEXT: Hot = Hot::Switch { back: false };
    const PREV: Hot = Hot::Switch { back: true };

    #[test]
    fn a_switcher_that_stays_open_makes_way_for_a_panel() {
        use crate::msg::{Menu, Place};
        for stays in [true, false] {
            let mut app = app();
            app.config.start.alt_tab_stays = stays;
            key(&mut app, NEXT);
            app.on(app.now + 1, Msg::Do(1, Action::Open(Place::Menu(Menu::Windows))));
            assert_eq!(app.switch.is_none(), stays);
        }
    }

    #[test]
    fn workspace_change_removes_hidden_switch_targets() {
        let mut app = app();
        app.config.start.alt_tab_this_workspace = true;
        let desks = |focused| Event::Workspaces(Some(vec![crate::data::Workspace {
            name: "1".into(), label: "1".into(), focused, shown: focused,
            monitor: None, axis: None, windows: vec![3],
        }]));
        app.on(1, Msg::Event(desks(true)));
        key(&mut app, NEXT);
        app.on(3, Msg::Event(desks(false)));
        assert_eq!(app.switch.as_ref().unwrap().windows, [1, 4, 2]);
        assert!(!key(&mut app, Hot::Commit).contains(&Effect::Activate(3)));
    }

    #[test]
    fn quick_switch_in_game_never_shows_overlay() {
        let mut app = app();
        app.fullscreen = vec![true, false];
        assert!(key(&mut app, NEXT).contains(&Effect::Wake(Some(101))));
        assert!(app.visible_switch().is_none());
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(3)));
        app.on(101, Msg::Event(Event::Wake));
        assert!(app.visible_switch().is_none());
        key(&mut app, NEXT);
        app.on(202, Msg::Event(Event::Wake));
        assert!(app.visible_switch().is_some());
    }

    #[test]
    fn bar_switch_filters_and_commits_before_showing() {
        let mut app = app();
        app.config.start.alt_tab_this_screen = true;
        app.config.start.alt_tab_delay = 150;
        app.apps[2].windows[0].monitor = 1;
        assert!(key(&mut app, NEXT).contains(&Effect::Wake(Some(151))));
        assert_eq!(app.switch.as_ref().unwrap().windows, vec![3]);
        assert!(app.visible_switch().is_none());
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(3)));
        app.on(151, Msg::Event(Event::Wake));
        assert!(app.visible_switch().is_none());
        key(&mut app, NEXT);
        app.on(302, Msg::Event(Event::Wake));
        assert!(app.visible_switch().is_some());
    }

    #[test]
    fn it_can_stay_in_the_workspace_in_use() {
        let mut app = app();
        app.config.start.alt_tab_this_workspace = true;
        let desk = |name: &str, focused, windows| crate::data::Workspace { name: name.into(), label: name.into(), focused, shown: focused, monitor: None, axis: None, windows };
        app.workspaces = Some(vec![desk("1", true, vec![1, 4]), desk("2", false, vec![3])]);
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().windows, [1, 4, 2], "window 2 is in no workspace");
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(4)));
        // Alone in its workspace: nothing to go to, and it is not minimized.
        app.workspaces = Some(vec![desk("1", true, vec![1]), desk("2", false, vec![2, 3, 4])]);
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 0);
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(1)));
        app.workspaces = Some(vec![desk("1", false, vec![1, 2, 3, 4]), desk("3", true, vec![])]);
        key(&mut app, NEXT);
        assert_eq!(app.switch, None, "nothing to show in an empty workspace");
        app.workspaces = None;
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().windows, [1, 3, 4, 2]);
    }

    #[test]
    fn goes_to_the_previous_window_and_wraps() {
        let mut app = app();
        key(&mut app, NEXT);
        let s = app.switch.clone().unwrap();
        assert_eq!((s.monitor, s.windows, s.picked), (1, vec![1, 3, 4, 2], 1));
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(3)));
        assert_eq!(app.switch, None);

        key(&mut app, PREV);
        assert_eq!(app.switch.as_ref().unwrap().picked, 3);
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 0);
        key(&mut app, PREV);
        assert_eq!(app.switch.as_ref().unwrap().picked, 3);
    }

    #[test]
    fn jump_cancel_and_click() {
        use crate::config::AltTabStyle::{Icons, List, Previews};
        for style in [Previews, Icons, List] {
            let mut app = app();
            app.config.start.alt_tab_style = style;
            key(&mut app, NEXT);
            key(&mut app, Hot::Jump(2));
            key(&mut app, Hot::Jump(8));
            assert_eq!(app.switch.as_ref().unwrap().picked, 2);
            assert!(!key(&mut app, Hot::Cancel).iter().any(|e| matches!(e, Effect::Activate(_))));
            assert_eq!(app.switch, None);
            // Thả Alt sau khi đã huỷ thì không chuyển đi đâu.
            assert!(!key(&mut app, Hot::Commit).iter().any(|e| matches!(e, Effect::Activate(_))));
            key(&mut app, NEXT);
            assert!(app.on(50, Msg::Do(0, Action::SwitchClick(4))).contains(&Effect::Activate(4)));
            assert_eq!(app.switch, None);
        }
    }

    #[test]
    fn typing_filters_without_marks() {
        let mut app = app();
        key(&mut app, NEXT);
        for c in "bao".chars() {
            key(&mut app, Hot::Type(c));
        }
        let s = app.switch.clone().unwrap();
        assert_eq!((s.windows, s.picked), (vec![3], 0));
        key(&mut app, Hot::Type('z'));
        assert!(app.switch.as_ref().unwrap().windows.is_empty());
        key(&mut app, NEXT);
        assert!(!key(&mut app, Hot::Close).iter().any(|e| matches!(e, Effect::CloseWindow(_))));
        for _ in 0..4 {
            key(&mut app, Hot::Erase);
        }
        assert_eq!(app.switch.as_ref().unwrap().windows.len(), 4);
        for c in "zz".chars() {
            key(&mut app, Hot::Type(c));
        }
        assert!(!key(&mut app, Hot::Commit).iter().any(|e| matches!(e, Effect::Activate(_))));
        assert_eq!(app.switch, None);
    }

    #[test]
    fn closing_a_window_keeps_the_selection() {
        let mut app = app();
        key(&mut app, NEXT);
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 2);
        // Cửa sổ phía trước đóng: vẫn chọn đúng cửa sổ 4, và cửa sổ mới mở không chen vào.
        app.on(60, Msg::Event(Event::Apps(entries(&[(1, 90), (2, 10), (4, 70), (9, 95)]))));
        let s = app.switch.clone().unwrap();
        assert_eq!((s.windows, s.picked), (vec![1, 4, 2], 1));
        // Đóng chính cửa sổ đang chọn: chọn cái ngay sau nó.
        assert!(key(&mut app, Hot::Close).contains(&Effect::CloseWindow(4)));
        app.on(70, Msg::Event(Event::Apps(entries(&[(1, 90), (2, 10)]))));
        let s = app.switch.clone().unwrap();
        assert_eq!((s.windows, s.picked), (vec![1, 2], 1));
        app.on(80, Msg::Event(Event::Apps(vec![])));
        assert_eq!(app.switch, None);
    }

    /// Đóng bớt cho tới khi còn một cửa sổ: vẫn chọn cửa sổ đó, không nhảy sang ô Màn hình nền rồi thu nhỏ nó.
    #[test]
    fn closing_down_to_one_window_keeps_that_window_picked() {
        let mut app = App::new(Config::default(), Saved::default());
        app.on(5, Msg::Event(Event::Apps(entries(&[(1, 90), (2, 80)]))));
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 1);
        assert!(key(&mut app, Hot::Close).contains(&Effect::CloseWindow(2)));
        app.on(10, Msg::Event(Event::Apps(entries(&[(1, 90)]))));
        assert_eq!(app.switch.as_ref().unwrap().picked, 0);
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(1)));
    }

    #[test]
    fn one_window_or_none() {
        let mut app = App::new(Config::default(), Saved::default());
        key(&mut app, NEXT);
        assert_eq!(app.switch, None);
        app.on(5, Msg::Event(Event::Apps(entries(&[(1, 5)]))));
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 1);
        assert!(!key(&mut app, Hot::Close).iter().any(|e| matches!(e, Effect::CloseWindow(_))));
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Minimize(1)));
        let mut list = entries(&[(1, 5)]);
        list[0].windows[0].active = false;
        list[0].windows[0].minimized = true;
        app.on(10, Msg::Event(Event::Apps(list)));
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 0);
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(1)));
    }

    #[test]
    fn fullscreen_switch_commits_even_without_rendering() {
        let mut app = app();
        app.on(1, Msg::Event(Event::Apps(entries(&[(1, 90), (2, 80)]))));
        app.on(2, Msg::Event(Event::Fullscreen(1, true)));
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().windows, [1, 2]);
        assert!(key(&mut app, Hot::Commit).contains(&Effect::Activate(2)));
    }

    #[test]
    fn v37_switch_with_panel() {
        for minimized in [true, false] {
            let mut app = app();
            let mut list = entries(&[(1, 90)]);
            list[0].windows[0].active = false;
            list[0].windows[0].minimized = minimized;
            app.on(5, Msg::Event(Event::Apps(list)));
            key(&mut app, Hot::Win);
            assert!(app.open.is_some());
            key(&mut app, NEXT);
            assert_eq!(app.switch.unwrap().picked, usize::from(!minimized));
        }
    }

    #[test]
    fn from_the_desktop_the_last_window_comes_first() {
        let mut app = app();
        let mut list = entries(&[(1, 90), (3, 80)]);
        list[0].windows[0].active = false;
        app.on(5, Msg::Event(Event::Apps(list)));
        key(&mut app, NEXT);
        assert_eq!(app.switch.as_ref().unwrap().picked, 0);
    }
}

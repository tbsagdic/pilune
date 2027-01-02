use crate::{app::App, config::BlankAction, data::Rect};

impl App {
    fn corner_prefix(&self, mon: usize, index: usize) -> String {
        let key = self.monitor_key(mon);
        if key.is_empty() {
            format!("{}:{index}:", mon + 1)
        } else {
            format!("{key}:{index}:")
        }
    }

    pub fn corner_action(&self, mon: usize, index: usize) -> BlankAction {
        let key = self.monitor_key(mon);
        self.config
            .bar
            .screen_corners
            .iter()
            .find_map(|entry| {
                let (prefix, action) = entry.rsplit_once(':')?;
                let (id, corner) = prefix.rsplit_once(':')?;
                let matches = if key.is_empty() {
                    id.parse::<usize>().ok() == Some(mon + 1)
                } else {
                    id == key
                };
                (matches && corner.parse::<usize>().ok() == Some(index)).then_some(action)
            })
            .and_then(|key| BlankAction::ALL.into_iter().find(|a| a.key() == key))
            .unwrap_or_default()
    }

    pub fn with_corner(&self, mon: usize, index: usize, action: BlankAction) -> Vec<String> {
        let prefix = self.corner_prefix(mon, index);
        let mut list = self.config.bar.screen_corners.clone();
        list.retain(|entry| !entry.starts_with(&prefix));
        if action != BlankAction::None {
            list.push(prefix + action.key());
        }
        list
    }

    pub fn corner_rect(&self, mon: usize, index: usize) -> Option<Rect> {
        if index >= 4 || self.away || self.fullscreen.get(mon) == Some(&true) {
            return None;
        }
        let m = self.monitors.get(mon)?;
        let r = m.rect;
        let size = (3. * m.scale).round().clamp(2., 8.) as i32;
        let x = if index % 2 == 1 {
            r.x + r.w - size
        } else {
            r.x
        };
        let y = if index >= 2 { r.y + r.h - size } else { r.y };
        for (i, other) in self.monitors.iter().enumerate() {
            let b = other.rect;
            if i != mon && b.x <= x + size && b.x + b.w >= x && b.y <= y + size && b.y + b.h >= y {
                return None;
            }
        }
        Some(Rect {
            x,
            y,
            w: size,
            h: size,
        })
    }
}

#[test]
fn corners_follow_displays_and_skip_passages_and_fullscreen() {
    use crate::{
        data::{Bitmap, MonitorInfo, Pic},
        msg::{Action, Msg},
    };
    let mut a = crate::sample::app(&|_| {
        Pic(std::sync::Arc::new(Bitmap {
            w: 1,
            h: 1,
            px: vec![0; 4],
        }))
    });
    a.monitors = [-1000, 0]
        .map(|x| MonitorInfo {
            rect: Rect {
                x,
                y: 0,
                w: 1000,
                h: 700,
            },
            scale: 1.5,
            hz: 60,
        })
        .to_vec();
    a.monitor_keys = vec!["a".into(), "b".into()];
    a.fullscreen = vec![false; 2];
    assert!(a.corner_rect(0, 1).is_none() && a.corner_rect(1, 2).is_none());
    assert_eq!(a.corner_rect(0, 0).unwrap().x, -1000);
    a.config.bar.screen_corners = a.with_corner(0, 0, BlankAction::Start);
    a.fullscreen[0] = true;
    assert!(a.corner_rect(0, 0).is_none());
    a.fullscreen[0] = false;
    a.on(1, Msg::Do(0, Action::Corner(0)));
    assert!(matches!(
        a.open.as_ref().map(|o| &o.place),
        Some(crate::msg::Place::Start)
    ));
    a.monitor_keys.swap(0, 1);
    assert_eq!(a.corner_action(1, 0), BlankAction::Start);
    assert_eq!(a.corner_action(0, 0), BlankAction::None);
    assert!(a.with_corner(1, 0, BlankAction::None).is_empty());
}

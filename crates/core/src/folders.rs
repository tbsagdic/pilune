//! Pinned directories are independent of application identities and groups.
use crate::app::App;
use crate::config::Edit;
use crate::data::{Ms, Pic};
use crate::msg::Effect;
use std::sync::Arc;

pub fn key(i: usize) -> String {
    format!("folder:{i}")
}

pub fn index(key: &str) -> Option<usize> {
    key.strip_prefix("folder:")?.parse().ok()
}

pub fn name(path: &str) -> &str {
    std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub directory: bool,
    pub modified: Option<(String, u8, u8)>,
    pub icon: Option<Pic>,
}

#[derive(Default)]
pub struct Browser {
    pub icon: Option<Pic>,
    pub pinned_icons: std::collections::HashMap<String, Pic>,
    stack: Vec<String>,
    seq: u64,
    request: Option<Arc<()>>,
    pub deadline: Option<Ms>,
    pub entries: Option<Vec<Entry>>,
}

impl Browser {
    pub fn path(&self) -> Option<&str> {
        self.stack.last().map(String::as_str)
    }

    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    pub(crate) fn expire(&mut self, now: Ms) {
        if self.deadline.is_some_and(|at| now >= at) {
            self.deadline = None;
            self.request = None;
        }
    }

    pub(crate) fn close(&mut self) {
        self.stack.clear();
        self.entries = None;
        self.request = None;
        self.deadline = None;
    }

    pub(crate) fn enter(&mut self, path: String, now: Ms, fx: &mut Vec<Effect>) {
        self.stack.push(path.clone());
        self.seq = self.seq.wrapping_add(1);
        self.entries = None;
        self.deadline = Some(now.saturating_add(4000));
        let request = Arc::new(());
        self.request = Some(request.clone());
        fx.push(Effect::ReadFolder(self.seq, path, request));
    }

    pub(crate) fn back(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if self.can_go_back() {
            self.stack.pop();
            let parent = self.stack.pop().unwrap();
            self.enter(parent, now, fx);
        }
    }

    pub(crate) fn finish(&mut self, seq: u64, entries: Option<Vec<Entry>>) {
        if seq == self.seq && self.request.take().is_some() {
            self.deadline = None;
            self.entries = entries;
        }
    }
}

impl App {
    pub(crate) fn folder_entry(&mut self, i: usize, fx: &mut Vec<Effect>) {
        let Some(entry) = self.folder.entries.as_ref().and_then(|v| v.get(i)) else { return };
        if entry.directory {
            self.folder.enter(entry.path.clone(), self.now, fx);
        } else {
            fx.push(Effect::OpenFile(entry.path.clone()));
            self.set_open(None, fx);
        }
    }

    fn save_folders(&self, fx: &mut Vec<Effect>) {
        fx.push(Effect::EditConfig(Edit::BarFolders {
            folders: self.config.apps.folders.clone(),
            order: self.config.apps.order.clone(),
        }));
    }

    pub(crate) fn pin_folders(&mut self, paths: Vec<String>, fx: &mut Vec<Effect>) {
        if paths.is_empty() {
            return;
        }
        let mut order = self.seeded_bar_order();
        let folders = &mut self.config.apps.folders;
        let before = folders.len();
        for path in paths {
            if std::path::Path::new(&path).is_absolute() && !folders.iter().any(|p| p.eq_ignore_ascii_case(&path)) {
                order.push(key(folders.len()));
                folders.push(path);
            }
        }
        if folders.len() != before {
            self.config.apps.order = order;
            self.save_folders(fx);
        }
    }

    pub(crate) fn unpin_folder(&mut self, i: usize, fx: &mut Vec<Effect>) {
        if i >= self.config.apps.folders.len() {
            return;
        }
        self.set_open(None, fx);
        let path = self.config.apps.folders.remove(i);
        self.folder.pinned_icons.remove(&path);
        self.config.apps.order.retain_mut(|token| {
            let Some(j) = index(token) else { return true };
            if j > i {
                *token = key(j - 1);
            }
            j != i
        });
        self.save_folders(fx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, Config};
    use crate::msg::{Action, Card, Event, Hot, Msg, Place, Sorted};
    use crate::settings::code;

    #[test]
    fn pinned_folder_order_removal_and_portable_export() {
        let mut app = App::new(Config::default(), Default::default());
        let fx = app
            .on(1, Msg::Event(Event::PinFolders(vec![r"C:\Private".into(), r"C:\private".into(), r"D:\Work".into()])));
        assert_eq!(app.config.apps.folders.len(), 2);
        let edit = fx
            .iter()
            .find_map(|e| match e {
                Effect::EditConfig(edit @ Edit::BarFolders { .. }) => Some(edit),
                _ => None,
            })
            .unwrap();
        let text = config::edit("[apps]\npinned = []", edit).unwrap();
        assert_eq!(config::parse(&text).unwrap().apps.folders, app.config.apps.folders);
        let exported = config::export_portable(&text).unwrap().toml;
        assert!(!exported.contains("Private") && !exported.contains("Work") && !exported.contains("folder:"));
        assert!(config::parse(&exported).unwrap().apps.folders.is_empty());
        for step in [Sorted::Start, Sorted::Near(code("folder:0"), false), Sorted::Drop] {
            app.on(2, Msg::Do(0, Action::AppSort(code("folder:1"), step)));
        }
        assert_eq!(app.config.apps.order, ["folder:1", "folder:0"]);
        app.on(3, Msg::Do(0, Action::UnpinFolder(0)));
        assert_eq!(app.config.apps.order, ["folder:0"]);
        assert_eq!(app.config.apps.folders, [r"D:\Work"]);
    }

    #[test]
    fn pinned_folder_navigation_missing_and_late_reads() {
        let mut app = App::new(Config::default(), Default::default());
        app.config.apps.folders.push(r"C:\Work".into());
        let open = Msg::Do(0, Action::Hot(Hot::Number(0)));
        let fx = app.on(1, open);
        assert!(fx.iter().any(|e| matches!(e, Effect::ReadFolder(1, p, _) if p == r"C:\Work")));
        let entry = Entry { path: r"C:\Work\docs".into(), directory: true, modified: None, icon: None };
        app.on(2, Msg::Event(Event::FolderRead(1, Some(vec![entry]))));
        app.on(3, Msg::Do(0, Action::FolderEntry(0)));
        assert_eq!(app.folder.path(), Some(r"C:\Work\docs"));
        app.on(4, Msg::Event(Event::FolderRead(2, None)));
        assert!(app.folder.deadline.is_none() && app.folder.entries.is_none());
        app.on(5, Msg::Do(0, Action::FolderBack));
        assert_eq!(app.folder.path(), Some(r"C:\Work"));
        app.on(4006, Msg::Event(Event::Wake));
        assert!(app.folder.deadline.is_none());
        app.on(4006, Msg::Event(Event::FolderRead(3, Some(vec![]))));
        assert!(app.folder.entries.is_none());
        let toggle = || Msg::Do(0, Action::Toggle(Place::Card(Card::Folder(0))));
        app.on(4007, toggle());
        assert!(app.folder.path().is_none());
        app.on(4008, toggle());
        app.on(4009, Msg::Event(Event::FolderRead(3, Some(vec![]))));
        assert!(app.folder.entries.is_none() && app.folder.deadline.is_some());
        let file = Entry { path: r"C:\Work\a.txt".into(), directory: false, modified: None, icon: None };
        app.on(4010, Msg::Event(Event::FolderRead(4, Some(vec![file]))));
        let fx = app.on(4011, Msg::Do(0, Action::FolderEntry(0)));
        assert!(fx.contains(&Effect::OpenFile(r"C:\Work\a.txt".into())));
        assert!(app.open.is_none() && app.folder.entries.is_none());
    }
}

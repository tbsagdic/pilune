//! Cùng một danh sách khoá dùng cho dấu thay đổi, đặt lại và hoàn tác.
//! Không đụng tới mật khẩu, tài khoản, tệp cá nhân hay quyền quản trị.
use super::{Config, table_mut};
use crate::settings::Tab;
use std::sync::{Arc, LazyLock, OnceLock};
use toml_edit::{DocumentMut, Item};

pub type Field = (&'static str, &'static str);

pub fn changed(tab: Tab, cfg: &Config) -> Vec<Field> {
    static DEFAULTS: LazyLock<Config> = LazyLock::new(Config::default);
    let mut fields = Vec::new();
    (tab.page().changes)(cfg, &DEFAULTS, &mut fields);
    fields
}

// Luồng ghi lấy giá trị trong lúc giữ khoá tệp. Chỉ giữ các khoá đã bỏ,
// không sao chép toàn bộ cấu hình hoặc ghi đè thay đổi mới khi hoàn tác.
type Backup = Vec<(Field, Item)>;

#[derive(Clone, Default)]
pub struct PageReset(Arc<OnceLock<Backup>>);

impl PartialEq for PageReset {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for PageReset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PageReset")
    }
}

impl PageReset {
    pub(super) fn apply(&self, doc: &mut DocumentMut, tab: Tab, undo: bool) -> Result<(), String> {
        if undo {
            let Some(backup) = self.0.get() else {
                return Err(crate::t!("Chưa có bản hoàn tác", "Nothing to undo").into());
            };
            for ((section, key), value) in backup {
                let table = table_mut(doc, section)?;
                if !table.contains_key(key) {
                    table.insert(key, value.clone());
                }
            }
        } else {
            let mut backup = Vec::new();
            for (section, key) in changed(tab, &super::parse(&doc.to_string())?) {
                if let Some(value) = table_mut(doc, section)?.remove(key) {
                    backup.push(((section, key), value));
                }
            }
            self.0
                .set(backup)
                .map_err(|_| crate::t!("Đã đặt lại", "Already reset"))?;
        }
        Ok(())
    }
}

#[test]
fn reset_and_undo_preserve_other_pages_and_newer_edits() {
    use super::{Edit, edit, parse};
    let src = "[music]\nlyrics = false # test\nmotion_cover = false\nignore_browser_previews = true\n[pill]\nnotice_seconds = 12\n";
    let backup = PageReset::default();
    let reset = edit(src, &Edit::Page(Tab::Music, backup.clone(), false)).unwrap();
    assert_eq!(parse(&reset).unwrap().music, Config::default().music);
    assert_eq!(parse(&reset).unwrap().pill.notice_seconds, 12);
    let edited = reset.replace("[music]", "[music]\nmotion_cover = true");
    let restored = edit(&edited, &Edit::Page(Tab::Music, backup, true)).unwrap();
    assert!(restored.contains("# test"));
    assert!(!parse(&restored).unwrap().music.lyrics);
    assert!(parse(&restored).unwrap().music.motion_cover);
    assert!(parse(&restored).unwrap().music.ignore_browser_previews);
}

/// A single preference written by Settings. Capture the original TOML under
/// the file lock, including the distinction between absent and explicit.
#[derive(Clone)]
pub struct Change {
    pub tab: Tab,
    pub field: Field,
    value: super::Value,
    previous: Arc<OnceLock<Option<Item>>>,
}

impl std::fmt::Debug for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Change").field(&self.field).finish()
    }
}

impl PartialEq for Change {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.previous, &other.previous)
    }
}

impl Change {
    pub(crate) fn new(section: &str, key: &str, value: &super::Value) -> Option<Self> {
        // Exclude lists, free text, account data and paths. Only remember
        // switches, numbers and fixed choices with a known settings home.
        match value {
            super::Value::List(_) => return None,
            super::Value::Text(_)
                if !matches!(
                    (section, key),
                    ("bar", "position" | "app_alignment" | "fullscreen" | "auto_hide")
                        | (
                            "appearance",
                            "size" | "language" | "font_weight" | "motion" | "motion_speed"
                        )
                        | ("pill", "shape" | "edge" | "alignment" | "open_by" | "stay_for_music")
                        | ("music", "cover_quality" | "lyrics_script")
                        | ("dock", "magnify")
                        | ("start", "alt_tab_style")
                        | ("calendar", "week_start" | "mode")
                        | ("screenshot", "tool")
                ) =>
            {
                return None;
            }
            _ => {}
        }
        Tab::ALL.into_iter().find_map(|tab| {
            let &field = tab.page().fields.iter().find(|&&f| f == (section, key))?;
            Some(Self {
                tab,
                field,
                value: value.clone(),
                previous: Arc::default(),
            })
        })
    }

    pub fn previous_label(&self) -> String {
        let Some(Some(item)) = self.previous.get() else {
            return crate::t!("Mặc định", "Default").into();
        };
        if let Some(on) = item.as_bool() {
            return if on { crate::t!("Bật", "On") } else { crate::t!("Tắt", "Off") }.into();
        }
        if let Some(n) = item.as_integer() { return n.to_string(); }
        if let Some(n) = item.as_float() { return n.to_string(); }
        item.as_str().unwrap_or(crate::t!("Mặc định", "Default")).into()
    }

    pub fn recorded(&self) -> bool {
        self.previous.get().is_some()
    }

    pub(super) fn apply(&self, doc: &mut DocumentMut, undo: bool) -> Result<(), String> {
        let (section, key) = self.field;
        if undo && doc.get(section).and_then(|item| item.get(key)).is_none() {
            return Ok(());
        }
        let table = table_mut(doc, section)?;
        let value = self.value.toml();
        let unchanged = table.get(key).and_then(Item::as_value).is_some_and(|v| {
            let mut expected = value.clone();
            *expected.decor_mut() = v.decor().clone();
            v.to_string() == expected.to_string()
        });
        if undo {
            // A newer manual edit or reset takes precedence.
            if unchanged && let Some(previous) = self.previous.get() {
                if let Some(item) = previous {
                    let mut restored = item.clone();
                    if let (Some(new), Some(current)) = (
                        restored.as_value_mut(),
                        table.get(key).and_then(Item::as_value),
                    ) {
                        *new.decor_mut() = current.decor().clone();
                    }
                    table.insert(key, restored);
                } else {
                    table.remove(key);
                }
            }
        } else if !unchanged {
            self.previous.get_or_init(|| table.get(key).cloned());
            super::set_value(table, key, value);
        }
        Ok(())
    }
}

#[test]
fn recent_change_preserves_absence_comments_and_later_edits() {
    use super::{Edit, Value, edit};
    for src in ["[music]\n", "[music]\nlyrics = true # keep\n"] {
        let change = Change::new("music", "lyrics", &Value::Bool(false)).unwrap();
        let next = edit(src, &Edit::Change(change.clone(), false)).unwrap();
        let undo = Edit::Change(change, true);
        assert_eq!(edit(&next, &undo).unwrap(), src);
        let newer = "[music]\nlyrics = true # newer\n";
        assert_eq!(edit(newer, &undo).unwrap(), newer);
        assert_eq!(edit("", &undo).unwrap(), "");
        if src.contains("keep") {
            assert_eq!(
                edit("[music]\nlyrics = false # updated\n", &undo).unwrap(),
                "[music]\nlyrics = true # updated\n"
            );
        }
    }
    assert!(Change::new("chat", "api", &Value::Text("private".into())).is_none());
}

#[test]
fn calendar_mode_and_saturday_reset_and_undo_together() {
    use super::{Edit, edit, parse};
    let source = "[calendar]\nmode = \"both\"\nweek_start = \"saturday\"\n";
    let backup = PageReset::default();
    let reset = edit(source, &Edit::Page(Tab::Calendar, backup.clone(), false)).unwrap();
    assert_eq!(parse(&reset).unwrap().calendar, Config::default().calendar);
    let restored = edit(&reset, &Edit::Page(Tab::Calendar, backup, true)).unwrap();
    assert_eq!(parse(&restored).unwrap().calendar, parse(source).unwrap().calendar);
}

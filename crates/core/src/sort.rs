//! Lõi sắp xếp file thuần của Pilune, không chạm ổ đĩa.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use crate::app::{App, Pill};
use crate::data::{MonitorId, Ms, Pic};
use crate::msg::{Effect, Sorted};
use crate::pill::{ERROR_MS, FEEDBACK_MS};
use crate::search::bare;
use crate::settings;

/// Số lần xếp giữ tối đa trong lịch sử.
pub const MAX_HISTORY: usize = 50;
/// Số ngày tối đa giữ sổ lịch sử.
pub const MAX_HISTORY_DAYS: i64 = 90;

const DAY_SECS: i64 = 86_400;

const HEADER_COMMENT: &str = "\
# Pilune's rules for sorting files. You can edit them by hand.
# A rule wins over the ones below it. A file that matches no rule stays where it is.
#
# In each [[folder.rule]]:
#   name          = \"Rule name\"
#   enabled       = true                        # false pauses it
#   any           = false                       # true: one condition is enough, false: all must match
#   type          = [\"document\"]                # document, image, video, music, archive, installer, code
#   name_contains = [\"invoice\"]                 # any of these words, ignoring accents and case
#   name_starts   = [\"IMG_\"]
#   name_ends     = [\".pdf\"]
#   name_is       = [\"README.md\"]
#   older_than    = 30                          # days since it arrived or was last changed, whichever is later
#   newer_than    = 7                           # days
#   larger_than   = 10485760                    # bytes, or text such as \"10 MB\" or \"500 KB\"
#   smaller_than  = 1048576
#   from_site     = [\"github.com\"]              # where it was downloaded from, subdomains too
#   not           = [{ name_starts = [\"draft\"] }] # conditions that must not match
#   to            = \"Documents/{year}\"          # destination folder, with {year}, {month} and {day}
#   recycle_bin   = true                        # send it to the Recycle Bin, instead of to

";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub path: String,
    pub watch: bool,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub on: bool,
    pub any: bool,
    pub when: Vec<Cond>,
    pub to: To,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cond {
    Name(Match, Vec<String>),
    Kind(Vec<Kind>),
    Older(u32),
    Newer(u32),
    Larger(u64),
    Smaller(u64),
    From(Vec<String>),
    Not(Box<Cond>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Match {
    Has,
    Starts,
    Ends,
    Is,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Document,
    Image,
    Video,
    Music,
    Archive,
    Installer,
    Code,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Document,
        Kind::Image,
        Kind::Video,
        Kind::Music,
        Kind::Archive,
        Kind::Installer,
        Kind::Code,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Kind::Document => "document",
            Kind::Image => "image",
            Kind::Video => "video",
            Kind::Music => "music",
            Kind::Archive => "archive",
            Kind::Installer => "installer",
            Kind::Code => "code",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match bare(s.trim()).as_str() {
            "document" | "tai lieu" | "documents" => Some(Kind::Document),
            "image" | "anh" | "images" => Some(Kind::Image),
            "video" | "videos" => Some(Kind::Video),
            "music" | "nhac" | "audio" => Some(Kind::Music),
            "archive" | "nen" | "file nen" | "archives" => Some(Kind::Archive),
            "installer" | "bo cai" | "installers" => Some(Kind::Installer),
            "code" | "ma nguon" => Some(Kind::Code),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Document => crate::t!("Tài liệu", "Documents"),
            Kind::Image => crate::t!("Ảnh", "Images"),
            Kind::Video => "Video",
            Kind::Music => crate::t!("Nhạc", "Music"),
            Kind::Archive => crate::t!("File nén", "Archives"),
            Kind::Installer => crate::t!("Bộ cài", "Installers"),
            Kind::Code => crate::t!("Mã nguồn", "Source code"),
        }
    }

    /// The name of its folder on disk, in English whatever language Pilune speaks.
    pub const fn folder(self) -> &'static str {
        match self {
            Kind::Document => "Documents",
            Kind::Image => "Images",
            Kind::Video => "Video",
            Kind::Music => "Music",
            Kind::Archive => "Archives",
            Kind::Installer => "Installers",
            Kind::Code => "Code",
        }
    }

    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Kind::Document => &[
                "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "epub", "xls", "xlsx", "ods",
                "csv", "ppt", "pptx", "odp", "pages", "numbers", "key",
            ],
            Kind::Image => &[
                "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "svg", "tif", "tiff", "bmp",
                "ico", "avif", "raw", "dng", "cr2", "cr3", "nef", "nrw", "arw", "raf", "orf",
                "rw2", "pef", "srw", "3fr", "psd", "ai",
            ],
            Kind::Video => &[
                "mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "flv", "mts", "m2ts", "ts",
                "mpg", "mpeg", "3gp",
            ],
            Kind::Music => &[
                "mp3", "m4a", "wav", "flac", "aac", "ogg", "opus", "wma", "aiff", "mid", "midi",
            ],
            Kind::Archive => &[
                "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "cab", "lz4",
            ],
            Kind::Installer => &[
                "exe", "msi", "msix", "appx", "appxbundle", "dmg", "deb", "rpm", "appimage",
                "iso", "img",
            ],
            Kind::Code => &[
                "rs", "py", "js", "jsx", "mjs", "cjs", "ts", "tsx", "go", "c", "h", "cc", "cpp",
                "hpp", "cs", "java", "kt", "swift", "rb", "php", "lua", "zig", "dart", "ex", "exs",
                "sh", "ps1", "bat", "cmd", "html", "htm", "xhtml", "css", "scss", "sql", "json",
                "toml", "yaml", "yml", "xml", "vue", "svelte",
            ],
        }
    }

    pub fn of_name(name: &str) -> Option<Self> {
        let (_, ext) = split_ext(name);
        let ext = ext.strip_prefix('.')?;
        if ext.is_empty() {
            return None;
        }
        let lower = ext.to_ascii_lowercase();
        Kind::ALL.into_iter().find(|k| k.extensions().contains(&lower.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum To {
    Folder(String),
    Trash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    ByKind,
    ByMonth,
}

/// Một luật hoặc đoạn cấu hình viết sai trong `sort.toml`, bị tắt nhưng giữ nguyên chữ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenRule {
    pub folder: Option<usize>,
    pub line: usize,
    pub reason: String,
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SortConfig {
    /// Các mẫu file "Không đụng tới" dùng chung (hỗ trợ `*` và `?`).
    pub ignore: Vec<String>,
    pub folders: Vec<Folder>,
    pub broken: Vec<BrokenRule>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileId {
    pub volume: u32,
    pub index: u64,
}

/// Thông tin một file (hoặc thư mục `<tên>_files` đi kèm trang web) đưa vào bộ lập kế hoạch thuần.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub created: i64,
    pub modified: i64,
    /// `(năm, tháng, ngày)` địa phương. Nếu `(0, 0, 0)`, lõi suy theo ngày UTC của `created.max(modified)`.
    pub date: (i32, u8, u8),
    pub from: Vec<String>,
    pub file_id: FileId,
}

impl Entry {
    /// Thời điểm tới thư mục hoặc sửa lần cuối, lấy cái muộn hơn.
    pub fn arrived(&self) -> i64 {
        if self.created > 0 { self.created.max(self.modified) } else { self.modified }
    }

    pub fn effective_date(&self) -> (i32, u8, u8) {
        if self.date != (0, 0, 0) { self.date } else { unix_to_ymd(self.arrived()) }
    }
}

pub struct PlanInput<'a> {
    pub folder: &'a Folder,
    pub entries: &'a [Entry],
    /// Tên (chữ thường) đã có ở từng thư mục đích (khoá là đường dẫn đích đã chuẩn hoá chữ thường).
    pub existing: &'a HashMap<String, HashSet<String>>,
    /// Đường dẫn tuyệt đối đã tồn tại sẵn trên đĩa (chữ thường), dùng cho đích ngoài thư mục người dùng.
    pub existing_dirs: &'a HashSet<String>,
    pub home_dir: &'a str,
    pub now_unix: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanItem {
    pub id: String,
    pub source: String,
    pub from: String,
    /// Nhóm đích để hiển thị (tương đối trong thư mục nguồn, đường dẫn đầy đủ nếu ở nơi khác, hoặc `"Thùng rác"`).
    pub group: String,
    pub to: String,
    pub trash: bool,
    pub is_dir: bool,
    /// Tên file chính nếu là file đi chung.
    pub leader: Option<String>,
    pub rule_index: usize,
    pub rule_name: String,
    pub size: u64,
    pub created: i64,
    pub modified: i64,
    pub file_id: FileId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub folder: String,
    pub items: Vec<PlanItem>,
    /// Các file không khớp luật nào ("Chưa có luật").
    pub unmatched: Vec<String>,
    pub skipped: Vec<Skipped>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissedRule {
    pub index: usize,
    pub name: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explain {
    pub matched: Option<usize>,
    pub rule_name: Option<String>,
    pub missed: Vec<MissedRule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveRecord {
    pub from: String,
    pub to: String,
    pub trash: bool,
    #[serde(default)]
    pub trashed: String,
    #[serde(default)]
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
    pub file_id: FileId,
    #[serde(default)]
    pub undone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Done,
    RolledBack,
    Dismissed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub folder: String,
    pub at: i64,
    pub auto: bool,
    pub undo_of: Option<String>,
    pub status: RunStatus,
    pub moves: Vec<MoveRecord>,
    #[serde(default)]
    pub created_dirs: Vec<String>,
    #[serde(default)]
    pub skipped: Vec<Skipped>,
}

/// Khoá nhóm "Chưa có luật" trong danh sách đóng/mở.
pub const UNMATCHED_GROUP: &str = "__unmatched__";
/// Khoá icon thư mục chuẩn Windows trong `State::icons`.
pub const ICON_DIR: &str = "__dir__";
/// Khoá icon file chung trong `State::icons`.
pub const ICON_FILE: &str = "__file__";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CondField {
    Kind,
    Name,
    Age,
    Size,
    From,
}

impl CondField {
    pub const ALL: [CondField; 5] = [
        CondField::Kind,
        CondField::Name,
        CondField::Age,
        CondField::Size,
        CondField::From,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CondField::Kind => crate::t!("Loại file", "File type"),
            CondField::Name => crate::t!("Tên file", "File name"),
            CondField::Age => crate::t!("Tuổi file", "File age"),
            CondField::Size => crate::t!("Dung lượng", "Size"),
            CondField::From => crate::t!("Tải từ trang", "Downloaded from"),
        }
    }

    pub const fn next(self) -> Self {
        match self {
            CondField::Kind => CondField::Name,
            CondField::Name => CondField::Age,
            CondField::Age => CondField::Size,
            CondField::Size => CondField::From,
            CondField::From => CondField::Kind,
        }
    }

    pub const fn default_op(self) -> CondOp {
        match self {
            CondField::Kind => CondOp::Is,
            CondField::Name => CondOp::Has,
            CondField::Age => CondOp::Older,
            CondField::Size => CondOp::Larger,
            CondField::From => CondOp::FromSite,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CondOp {
    Is,
    IsNot,
    Has,
    Starts,
    Ends,
    Exact,
    NotHas,
    Older,
    Newer,
    Larger,
    Smaller,
    FromSite,
    NotFromSite,
}

impl CondOp {
    pub fn label(self) -> &'static str {
        match self {
            CondOp::Is => crate::t!("là", "is"),
            CondOp::IsNot => crate::t!("không phải", "is not"),
            CondOp::Has => crate::t!("có chứa", "contains"),
            CondOp::Starts => crate::t!("bắt đầu bằng", "starts with"),
            CondOp::Ends => crate::t!("kết thúc bằng", "ends with"),
            CondOp::Exact => crate::t!("khớp đúng", "equals"),
            CondOp::NotHas => crate::t!("không chứa", "excludes"),
            CondOp::Older => crate::t!("cũ hơn", "older than"),
            CondOp::Newer => crate::t!("mới hơn", "newer than"),
            CondOp::Larger => crate::t!("lớn hơn", "larger than"),
            CondOp::Smaller => crate::t!("nhỏ hơn", "smaller than"),
            CondOp::FromSite => crate::t!("từ", "from"),
            CondOp::NotFromSite => crate::t!("không từ", "not from"),
        }
    }

    pub const fn for_field(field: CondField) -> &'static [CondOp] {
        match field {
            CondField::Kind => &[CondOp::Is, CondOp::IsNot],
            CondField::Name => &[CondOp::Has, CondOp::Starts, CondOp::Ends, CondOp::Exact, CondOp::NotHas],
            CondField::Age => &[CondOp::Older, CondOp::Newer],
            CondField::Size => &[CondOp::Larger, CondOp::Smaller],
            CondField::From => &[CondOp::FromSite, CondOp::NotFromSite],
        }
    }

    pub fn next_for(self, field: CondField) -> Self {
        let list = Self::for_field(field);
        let at = list.iter().position(|&x| x == self).unwrap_or(0);
        list[(at + 1) % list.len()]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondDraft {
    pub field: CondField,
    pub op: CondOp,
    pub value: String,
    pub kinds: Vec<Kind>,
    pub preserved: Option<Cond>,
}

impl CondDraft {
    pub fn new_default() -> Self {
        Self {
            field: CondField::Kind,
            op: CondOp::Is,
            value: String::new(),
            kinds: vec![Kind::Document],
            preserved: None,
        }
    }

    pub fn from_cond(c: &Cond) -> Self {
        let mut draft = Self::editable(c);
        // Giữ nguyên luật viết tay có phủ định lồng nhau hoặc dấu phẩy trong tên.
        if draft.to_cond().as_ref().ok() != Some(c) {
            draft.preserved = Some(c.clone());
            draft.value = cond_summary(c);
        }
        draft
    }

    fn editable(c: &Cond) -> Self {
        match c {
            Cond::Kind(ks) => Self {
                field: CondField::Kind,
                op: CondOp::Is,
                value: String::new(),
                kinds: ks.clone(),
                preserved: None,
            },
            Cond::Name(m, ws) => Self {
                field: CondField::Name,
                op: match m {
                    Match::Has => CondOp::Has,
                    Match::Starts => CondOp::Starts,
                    Match::Ends => CondOp::Ends,
                    Match::Is => CondOp::Exact,
                },
                value: ws.join(", "),
                kinds: vec![],
                preserved: None,
            },
            Cond::Older(d) => Self {
                field: CondField::Age,
                op: CondOp::Older,
                value: d.to_string(),
                kinds: vec![],
                preserved: None,
            },
            Cond::Newer(d) => Self {
                field: CondField::Age,
                op: CondOp::Newer,
                value: d.to_string(),
                kinds: vec![],
                preserved: None,
            },
            Cond::Larger(b) => Self {
                field: CondField::Size,
                op: CondOp::Larger,
                value: format!("{b} B"),
                kinds: vec![],
                preserved: None,
            },
            Cond::Smaller(b) => Self {
                field: CondField::Size,
                op: CondOp::Smaller,
                value: format!("{b} B"),
                kinds: vec![],
                preserved: None,
            },
            Cond::From(sites) => Self {
                field: CondField::From,
                op: CondOp::FromSite,
                value: sites.join(", "),
                kinds: vec![],
                preserved: None,
            },
            Cond::Not(inner) => match inner.as_ref() {
                Cond::Kind(ks) => Self {
                    field: CondField::Kind,
                    op: CondOp::IsNot,
                    value: String::new(),
                    kinds: ks.clone(),
                    preserved: None,
                },
                Cond::Name(_, ws) => Self {
                    field: CondField::Name,
                    op: CondOp::NotHas,
                    value: ws.join(", "),
                    kinds: vec![],
                    preserved: None,
                },
                Cond::From(sites) => Self {
                    field: CondField::From,
                    op: CondOp::NotFromSite,
                    value: sites.join(", "),
                    kinds: vec![],
                    preserved: None,
                },
                other => Self::from_cond(other),
            },
        }
    }

    pub fn to_cond(&self) -> Result<Cond, String> {
        if let Some(c) = &self.preserved { return Ok(c.clone()); }
        let split_csv = |s: &str| -> Vec<String> {
            s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        };
        match self.field {
            CondField::Kind => {
                if self.kinds.is_empty() {
                    return Err(crate::t!("Chọn ít nhất một loại file", "Select at least one file type").into());
                }
                let inner = Cond::Kind(self.kinds.clone());
                Ok(if self.op == CondOp::IsNot { Cond::Not(Box::new(inner)) } else { inner })
            }
            CondField::Name => {
                let ws = split_csv(&self.value);
                if ws.is_empty() {
                    return Err(crate::t!("Nhập từ khóa cho tên file", "Enter a file name keyword").into());
                }
                Ok(match self.op {
                    CondOp::Starts => Cond::Name(Match::Starts, ws),
                    CondOp::Ends => Cond::Name(Match::Ends, ws),
                    CondOp::Exact => Cond::Name(Match::Is, ws),
                    CondOp::NotHas => Cond::Not(Box::new(Cond::Name(Match::Has, ws))),
                    _ => Cond::Name(Match::Has, ws),
                })
            }
            CondField::Age => {
                let d: u32 = self
                    .value
                    .trim()
                    .parse()
                    .map_err(|_| crate::t!("Số ngày phải là số nguyên không âm", "Enter a nonnegative whole number of days").to_string())?;
                Ok(if self.op == CondOp::Newer { Cond::Newer(d) } else { Cond::Older(d) })
            }
            CondField::Size => {
                let b = parse_size_str(&self.value)?;
                Ok(if self.op == CondOp::Smaller { Cond::Smaller(b) } else { Cond::Larger(b) })
            }
            CondField::From => {
                let sites = split_csv(&self.value);
                if sites.is_empty() {
                    return Err(crate::t!("Nhập tên miền trang tải file", "Enter the download domain").into());
                }
                let inner = Cond::From(sites);
                Ok(if self.op == CondOp::NotFromSite { Cond::Not(Box::new(inner)) } else { inner })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleEditor {
    pub folder: usize,
    pub index: Option<usize>,
    pub name: String,
    pub on: bool,
    pub any: bool,
    pub conds: Vec<CondDraft>,
    pub trash: bool,
    pub dest: String,
    pub turn: u32,
    pub error: Option<String>,
}

impl RuleEditor {
    pub fn from_rule(folder: usize, index: usize, rule: &Rule) -> Self {
        let (trash, dest) = match &rule.to {
            To::Trash => (true, String::new()),
            To::Folder(d) => (false, d.clone()),
        };
        Self {
            folder,
            index: Some(index),
            name: rule.name.clone(),
            on: rule.on,
            any: rule.any,
            conds: rule.when.iter().map(CondDraft::from_cond).collect(),
            trash,
            dest,
            turn: 1,
            error: None,
        }
    }

    pub fn new_blank(folder: usize) -> Self {
        Self {
            folder,
            index: None,
            name: String::new(),
            on: true,
            any: false,
            conds: vec![CondDraft::new_default()],
            trash: false,
            dest: Kind::Document.folder().into(),
            turn: 1,
            error: None,
        }
    }

    /// The folder of a new rule follows the chosen file types until the user names one.
    fn suggest_folder(&mut self) {
        if self.index.is_none() && (self.dest.is_empty() || Kind::ALL.iter().any(|k| k.folder() == self.dest)) {
            let kinds = self.conds.iter().find(|c| c.field == CondField::Kind && c.op == CondOp::Is);
            self.dest = kinds.and_then(|c| c.kinds.first()).map_or("", |k| k.folder()).into();
            self.turn = self.turn.wrapping_add(1);
        }
    }

    pub fn from_file(folder: usize, file_name: &str) -> Self {
        let (stem, ext) = split_ext(file_name);
        if let Some(kind) = Kind::of_name(file_name) {
            Self {
                folder,
                index: None,
                name: kind.label().into(),
                on: true,
                any: false,
                conds: vec![CondDraft {
                    field: CondField::Kind,
                    op: CondOp::Is,
                    value: String::new(),
                    kinds: vec![kind],
                    preserved: None,
                }],
                trash: false,
                dest: kind.folder().into(),
                turn: 1,
                error: None,
            }
        } else if !ext.is_empty() {
            let label = ext.trim_start_matches('.').to_uppercase();
            Self {
                folder,
                index: None,
                name: format!("File {label}"),
                on: true,
                any: false,
                conds: vec![CondDraft {
                    field: CondField::Name,
                    op: CondOp::Ends,
                    value: ext.to_lowercase(),
                    kinds: vec![],
                    preserved: None,
                }],
                trash: false,
                dest: label,
                turn: 1,
                error: None,
            }
        } else {
            Self {
                folder,
                index: None,
                name: stem.into(),
                on: true,
                any: false,
                conds: vec![CondDraft {
                    field: CondField::Name,
                    op: CondOp::Has,
                    value: stem.into(),
                    kinds: vec![],
                    preserved: None,
                }],
                trash: false,
                dest: "Other".into(),
                turn: 1,
                error: None,
            }
        }
    }

    pub fn to_rule(&self, lenient: bool) -> Result<Rule, String> {
        let mut when = Vec::with_capacity(self.conds.len());
        for c in &self.conds {
            match c.to_cond() {
                Ok(parsed) => when.push(parsed),
                Err(_) if lenient => continue,
                Err(e) => return Err(e),
            }
        }
        let to = if self.trash {
            To::Trash
        } else {
            let trimmed = self.dest.trim();
            if trimmed.is_empty() {
                if lenient {
                    To::Folder(crate::t!("Đích", "Target").into())
                } else {
                    return Err(crate::t!("Chọn hoặc nhập thư mục đích", "Select or enter a destination").into());
                }
            } else {
                To::Folder(validate_dest_template(trimmed)?)
            }
        };
        let name = if self.name.trim().is_empty() {
            match (&when[..], &to) {
                ([Cond::Kind(kinds)], _) => kinds.iter().map(|k| k.label()).collect::<Vec<_>>().join(", "),
                (_, To::Folder(d)) => d.clone(),
                (_, To::Trash) => crate::t!("Thùng rác", "Recycle bin").into(),
            }
        } else {
            self.name.trim().to_string()
        };
        Ok(Rule { name, on: self.on, any: self.any, when, to })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveMatch {
    pub source: String,
    pub to_display: String,
    pub trash: bool,
    pub renamed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LivePreview {
    pub folder_name: String,
    pub matches: Vec<LiveMatch>,
    pub shadowed: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortFileMenu {
    pub path: String,
    pub name: String,
    pub unmatched: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSorting {
    pub folder: usize,
    pub drag_id: u64,
    pub before_rules: Vec<Rule>,
    pub before_ids: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SortWindow {
    pub start: usize,
    pub end: usize,
    pub max_top: usize,
    pub thumb_h: f32,
    pub thumb_y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSummary {
    pub group: String,
    pub trash: bool,
    pub total: usize,
    pub checked: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortRow {
    Group(GroupSummary),
    File(usize),
    UnmatchedHead { count: usize, expanded: bool },
    UnmatchedFile(String),
    SkippedNote { count: usize, first_reason: String },
    RecentHead,
    Recent(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    SelectFolder(usize),
    Scan,
    ToggleFile(String),
    ToggleGroup(String),
    ToggleExpand(String),
    ScrollSteps(i32),
    OpenFileMenu { path: String, name: String, unmatched: bool },
    CloseFileMenu,
    OpenFile(String),
    RevealFile(String),
    IgnoreFile(String),
    CreateRuleFromFile(String),
    PickFolder,
    PickDestFolder,
    OpenConfigFile,
    SortShelfFile(String),
    Apply,
    Undo(String),
    UndoFile { run_id: String, to: String },
    RecoverUndo(String),
    RecoverKeep(String),
    AddFolder(String),
    RemoveFolder(usize),
    SetWatch(usize, bool),
    AddRule { folder: usize, rule: Rule },
    UpdateRule { folder: usize, index: usize, rule: Rule },
    RemoveRule { folder: usize, index: usize },
    MoveRule { folder: usize, from: usize, to: usize },
    RuleSort { folder: usize, id: u64, step: Sorted },
    DragRule(u64, Sorted),
    FocusCondition(usize),
    TypeCondition(String),
    ToggleRule { folder: usize, index: usize },
    ApplyPreset { folder: usize, preset: Preset },
    ResetRules(usize),
    /// Bring back the rules from before the last preset, reset or deleted rule.
    RestoreRules,
    SetIgnore(Vec<String>),
    EditRule { folder: usize, index: Option<usize> },
    CloseEditor,
    EditorName(String),
    EditorAny(bool),
    EditorAddCond,
    EditorRemoveCond(usize),
    EditorCondField(usize, CondField),
    EditorCondOp(usize, CondOp),
    EditorCondValue(usize, String),
    EditorCondToggleKind(usize, Kind),
    EditorDestTrash(bool),
    EditorDestText(String),
    EditorInsertToken(&'static str),
    EditorSave,
    IgnoreDraft(String),
    AddIgnore,
    RemoveIgnore(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Load,
    SaveConfig(SortConfig),
    Scan { generation: u64, folder: Folder, ignore: Vec<String> },
    CountFolders { folders: Vec<Folder>, ignore: Vec<String> },
    Apply { generation: u64, plan: Plan, selected_ids: Vec<String> },
    Undo { generation: u64, run_id: String, only_to: Option<String> },
    Recover { generation: u64, run_id: String, rollback: bool },
    PickFolder,
    PickDestFolder,
    OpenConfig,
    SortSingleFile { path: String, folders: Vec<Folder>, ignore: Vec<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Batch {
    Loaded {
        config: SortConfig,
        history: Vec<HistoryEntry>,
        interrupted: Vec<HistoryEntry>,
        notices: HashMap<String, String>,
    },
    Scanned {
        generation: u64,
        plan: Option<Plan>,
        error: Option<String>,
    },
    Meta {
        generation: u64,
        folder: String,
        entries: Vec<Entry>,
        existing: HashMap<String, HashSet<String>>,
        existing_dirs: HashSet<String>,
        subdirs: Vec<String>,
        home_dir: String,
        icons: HashMap<String, Pic>,
    },
    Counts(HashMap<String, usize>),
    Icons(HashMap<String, Pic>),
    PickedFolder(Option<String>),
    PickedDestFolder(Option<String>),
    ShelfSorted {
        path: String,
        message: String,
        entry: Option<HistoryEntry>,
        history: Option<Vec<HistoryEntry>>,
    },
    Progress {
        generation: u64,
        text: String,
    },
    Applied {
        generation: u64,
        entry: HistoryEntry,
        auto: bool,
        history: Vec<HistoryEntry>,
    },
    Recovered {
        generation: u64,
        run_id: String,
        entry: Option<HistoryEntry>,
        history: Vec<HistoryEntry>,
        error: Option<String>,
    },
    WatchNotice {
        folder: String,
        message: Option<String>,
    },
    Error {
        generation: u64,
        message: String,
    },
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub config: SortConfig,
    pub selected: usize,
    pub plan: Option<Plan>,
    pub unticked: HashSet<String>,
    pub busy: bool,
    pub progress: String,
    pub last: Option<HistoryEntry>,
    pub just_done: Option<HistoryEntry>,
    pub history: Vec<HistoryEntry>,
    pub interrupted: Vec<HistoryEntry>,
    pub notices: HashMap<String, String>,
    pub error: Option<String>,
    pub generation: u64,
    pub pill_undo: Option<(String, Ms)>,
    pub entries: Vec<Entry>,
    pub existing: HashMap<String, HashSet<String>>,
    pub existing_dirs: HashSet<String>,
    pub subdirs: Vec<String>,
    pub home_dir: String,
    pub icons: HashMap<String, Pic>,
    pub folder_counts: HashMap<String, usize>,
    pub expanded: HashSet<String>,
    pub scroll_top: usize,
    pub file_menu: Option<SortFileMenu>,
    pub editor: Option<RuleEditor>,
    pub rule_ids: Vec<u64>,
    pub next_rule_id: u64,
    pub rule_sorting: Option<RuleSorting>,
    /// The rules of a folder before a preset, a reset or a deleted rule replaced them.
    pub rules_before: Option<(usize, Vec<Rule>)>,
    pub ignore_draft: String,
    pub ignore_turn: u32,
    pub active_condition: usize,
}

// ---- Bộ luật có sẵn ----

pub fn preset_by_kind() -> Vec<Rule> {
    [
        Kind::Document,
        Kind::Image,
        Kind::Video,
        Kind::Music,
        Kind::Archive,
        Kind::Installer,
    ]
    .into_iter()
    .map(|kind| Rule {
        name: kind.label().into(),
        on: true,
        any: false,
        when: vec![Cond::Kind(vec![kind])],
        to: To::Folder(kind.folder().into()),
    })
    .collect()
}

/// The preset these rules come from. Switching a rule off or moving it does not change that.
pub fn preset_of(rules: &[Rule]) -> Option<Preset> {
    [Preset::ByKind, Preset::ByMonth].into_iter().find(|p| {
        let usual = preset_rules(*p);
        usual.len() == rules.len() && usual.iter().all(|u| rules.iter().any(|r| r.when == u.when && r.to == u.to))
    })
}

/// Presets used to name folders in the language of Pilune. Those names become English,
/// except for a folder that is on disk already, so its files stay together.
pub fn english_folders(folders: &mut [Folder], exists: impl Fn(&str) -> bool) {
    for f in folders {
        for r in &mut f.rules {
            if let ([Cond::Kind(kinds)], To::Folder(to)) = (&r.when[..], &mut r.to)
                && let [kind] = kinds[..]
                && to == kind.label()
                && !exists(&format!("{}\\{to}", normalize_path(&f.path)))
            {
                *to = kind.folder().into();
            }
        }
    }
}

pub fn preset_by_month() -> Vec<Rule> {
    vec![Rule {
        name: crate::t!("Theo tháng", "By month").into(),
        on: true,
        any: false,
        when: vec![],
        to: To::Folder("{year}-{month}".into()),
    }]
}

pub fn preset_rules(preset: Preset) -> Vec<Rule> {
    match preset {
        Preset::ByKind => preset_by_kind(),
        Preset::ByMonth => preset_by_month(),
    }
}

// ---- Tiện ích tên, ngày, glob và đường dẫn ----

/// Tách `name.pdf` thành `("ten", ".pdf")`. File không có đuôi trả `(name, "")`.
pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    }
}

/// Đổi giây Unix sang `(năm, tháng, ngày)` UTC theo thuật toán Howard Hinnant.
pub fn unix_to_ymd(secs: i64) -> (i32, u8, u8) {
    let z = secs.div_euclid(DAY_SECS) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u8, d as u8)
}

/// So khớp mẫu `*` và `?` không phân biệt hoa thường, an toàn với mọi ký tự UTF-8.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi + 1, ti));
            pi += 1;
        } else if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some((after_star, from_t)) = star {
            let next_t = from_t + 1;
            star = Some((after_star, next_t));
            pi = after_star;
            ti = next_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Kiểm tra một thành phần tên file/thư mục có hợp lệ trên Windows không.
pub fn valid_win_segment(seg: &str) -> bool {
    if seg.is_empty() || seg == "." || seg == ".." {
        return false;
    }
    if seg.ends_with(['.', ' ']) {
        return false;
    }
    if seg.chars().any(|c| c < ' ' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        return false;
    }
    let stem = seg.split('.').next().unwrap_or(seg).trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit() && n.as_bytes()[0] != b'0')
    };
    !(matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DestKind {
    Relative(Vec<String>),
    Home(Vec<String>),
    Drive(char, Vec<String>),
}

fn parse_dest(raw: &str) -> Result<DestKind, String> {
    if raw.is_empty() || raw.trim().is_empty() {
        return Err(crate::t!("Thư mục đích không được để trống", "Destination cannot be empty").into());
    }
    if raw.contains('\0') {
        return Err(crate::t!("Đường dẫn đích chứa ký tự NUL", "Destination contains NUL").into());
    }
    if raw.starts_with(char::is_whitespace) || raw.ends_with(['.', ' ']) {
        return Err(crate::t!("Thư mục đích không được kết thúc bằng dấu chấm hay khoảng trắng", "Destination cannot end with a dot or space").into());
    }
    let unified = raw.replace('/', "\\");
    if unified.starts_with(r"\\") {
        return Err(crate::t!("Không hỗ trợ đường dẫn mạng UNC làm thư mục đích", "UNC network paths are unsupported").into());
    }
    let (kind_tag, rest): (u8, &str) = if unified == "~" {
        (1, "")
    } else if let Some(after) = unified.strip_prefix(r"~\") {
        (1, after)
    } else if unified.starts_with('\\') {
        return Err(crate::t!("Đường dẫn đích thiếu tên ổ đĩa", "Missing drive letter").into());
    } else if let Some(drive) = drive_letter_prefix(&unified) {
        let after = &unified[3..];
        (2 + drive as u8, after)
    } else if unified.as_bytes().get(1) == Some(&b':') {
        return Err(crate::t!("Đường dẫn ổ đĩa phải bắt đầu bằng dấu \\", "Drive path must start with \\").into());
    } else {
        (0, unified.as_str())
    };

    let mut segs = Vec::new();
    for part in rest.split('\\') {
        if part.is_empty() {
            continue;
        }
        if part == ".." {
            return Err(crate::t!("Thư mục đích không được chứa '..'", "Destination cannot contain '..'").into());
        }
        if !valid_win_segment(part) {
            return Err(crate::tf!("Tên thư mục đích không hợp lệ: {part}", "Invalid folder name: {part}"));
        }
        segs.push(part.to_string());
    }
    if kind_tag == 0 && segs.is_empty() {
        return Err(crate::t!("Thư mục đích tương đối không được rỗng", "Relative destination cannot be empty").into());
    }
    Ok(match kind_tag {
        0 => DestKind::Relative(segs),
        1 => DestKind::Home(segs),
        n => DestKind::Drive((n - 2) as char, segs),
    })
}

fn drive_letter_prefix(s: &str) -> Option<char> {
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
        .then(|| (b[0] as char).to_ascii_uppercase())
}

fn has_date_placeholder(seg: &str) -> bool {
    seg.contains("{year}") || seg.contains("{month}") || seg.contains("{day}")
}

fn expand_placeholders(seg: &str, (y, m, d): (i32, u8, u8)) -> String {
    if !has_date_placeholder(seg) {
        return seg.to_string();
    }
    seg.replace("{year}", &format!("{y:04}"))
        .replace("{month}", &format!("{m:02}"))
        .replace("{day}", &format!("{d:02}"))
}

/// Chuẩn hoá và kiểm tra chuỗi `To::Folder` (tương đối hoặc tuyệt đối).
/// The folder of a rule as it reads on this day, such as `Documents\\2027-01`.
pub fn dest_example(raw: &str, date: (i32, u8, u8)) -> String {
    expand_placeholders(raw, date).replace('/', "\\")
}

pub fn validate_dest_template(raw: &str) -> Result<String, String> {
    match parse_dest(raw)? {
        DestKind::Relative(segs) => Ok(segs.join("\\")),
        DestKind::Home(segs) => {
            if segs.is_empty() {
                Ok("~".into())
            } else {
                Ok(format!("~\\{}", segs.join("\\")))
            }
        }
        DestKind::Drive(drive, segs) => {
            if segs.is_empty() {
                Err(crate::t!("Không xếp trực tiếp vào gốc ổ đĩa", "Cannot sort to a drive root").into())
            } else {
                Ok(format!("{drive}:\\{}", segs.join("\\")))
            }
        }
    }
}

/// Chuẩn hoá đường dẫn Windows (thay `/` thành `\`, bỏ `\` cuối trừ gốc ổ).
pub fn normalize_path(path: &str) -> String {
    let s = path.trim().replace('/', "\\");
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if stripped.len() == 3 && drive_letter_prefix(stripped).is_some() {
        return stripped.to_string();
    }
    stripped.trim_end_matches('\\').to_string()
}

fn is_inside_home(path: &str, home_dir: &str) -> bool {
    if home_dir.is_empty() {
        return false;
    }
    let p = normalize_path(path).to_lowercase();
    let h = normalize_path(home_dir).to_lowercase();
    p == h || p.strip_prefix(&h).is_some_and(|rest| rest.starts_with('\\'))
}

struct ResolvedDest {
    /// Đường dẫn đầy đủ của thư mục đích.
    dir: String,
    /// Nhãn nhóm đích (tương đối nếu trong thư mục nguồn, đầy đủ nếu ở ngoài).
    group: String,
    /// Phần tĩnh đứng trước `{year}`/`{month}`/`{day}` nếu nằm ngoài thư mục người dùng.
    outside_base: Option<String>,
}

fn resolve_dest(folder_path: &str, template: &str, date: (i32, u8, u8), home_dir: &str) -> Result<ResolvedDest, String> {
    let parsed = parse_dest(template)?;
    let root = normalize_path(folder_path);
    match parsed {
        DestKind::Relative(segs) => {
            let expanded: Vec<String> = segs.iter().map(|s| expand_placeholders(s, date)).collect();
            for s in &expanded {
                if !valid_win_segment(s) {
                    return Err(crate::tf!("Tên thư mục sau khi thay ngày không hợp lệ: {s}", "Invalid folder after date expansion: {s}"));
                }
            }
            let rel = expanded.join("\\");
            let dir = format!("{root}\\{rel}");
            Ok(ResolvedDest { dir, group: rel, outside_base: None })
        }
        DestKind::Home(segs) => {
            if home_dir.is_empty() {
                return Err(crate::t!("Không xác định được thư mục người dùng", "Cannot find user folder").into());
            }
            let expanded: Vec<String> = segs.iter().map(|s| expand_placeholders(s, date)).collect();
            for s in &expanded {
                if !valid_win_segment(s) {
                    return Err(crate::tf!("Tên thư mục sau khi thay ngày không hợp lệ: {s}", "Invalid folder after date expansion: {s}"));
                }
            }
            let home = normalize_path(home_dir);
            let dir = if expanded.is_empty() { home } else { format!("{home}\\{}", expanded.join("\\")) };
            let group = relative_to_root(&root, &dir).unwrap_or_else(|| dir.clone());
            Ok(ResolvedDest { dir, group, outside_base: None })
        }
        DestKind::Drive(drive, segs) => {
            if segs.is_empty() {
                return Err(crate::t!("Không xếp trực tiếp vào gốc ổ đĩa", "Cannot sort to a drive root").into());
            }
            let static_segs: Vec<&str> = segs.iter().take_while(|s| !has_date_placeholder(s)).map(String::as_str).collect();
            let expanded: Vec<String> = segs.iter().map(|s| expand_placeholders(s, date)).collect();
            for s in &expanded {
                if !valid_win_segment(s) {
                    return Err(crate::tf!("Tên thư mục sau khi thay ngày không hợp lệ: {s}", "Invalid folder after date expansion: {s}"));
                }
            }
            let dir = format!("{drive}:\\{}", expanded.join("\\"));
            let base = if static_segs.is_empty() {
                format!("{drive}:\\")
            } else {
                format!("{drive}:\\{}", static_segs.join("\\"))
            };
            let outside_base = (!is_inside_home(&base, home_dir) && relative_to_root(&root, &dir).is_none()).then_some(base);
            let group = relative_to_root(&root, &dir).unwrap_or_else(|| dir.clone());
            Ok(ResolvedDest { dir, group, outside_base })
        }
    }
}

fn relative_to_root(root: &str, dir: &str) -> Option<String> {
    let r = root.to_lowercase();
    let d = dir.to_lowercase();
    if d == r {
        return Some(String::new());
    }
    if d.starts_with(&r) && d.as_bytes().get(r.len()) == Some(&b'\\') {
        // Cả `root` và `dir` đều đã chuẩn hoá nên độ dài UTF-8 của tiền tố khớp nhau theo từng ký tự.
        let skip = root.chars().count() + 1;
        let rel: String = dir.chars().skip(skip).collect();
        return Some(rel);
    }
    None
}

/// Danh sách các thư mục gốc ngoài thư mục người dùng mà luật tuyệt đối đòi hỏi phải có sẵn.
pub fn outside_bases(folder: &Folder, home_dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for rule in &folder.rules {
        if !rule.on {
            continue;
        }
        if let To::Folder(tmpl) = &rule.to
            && let Ok(res) = resolve_dest(&folder.path, tmpl, (2026, 1, 1), home_dir)
            && let Some(base) = res.outside_base
            && seen.insert(base.to_lowercase())
        {
            out.push(base);
        }
    }
    out
}

/// Danh sách mọi thư mục đích thực tế có thể nhận file trong đợt quét này, để `platform` đọc trước tên file đang có.
pub fn candidate_dest_dirs(folder: &Folder, entries: &[Entry], home_dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let dates: Vec<(i32, u8, u8)> = {
        let mut set = HashSet::new();
        for e in entries {
            set.insert(e.effective_date());
        }
        set.into_iter().collect()
    };
    for rule in &folder.rules {
        if !rule.on {
            continue;
        }
        let To::Folder(tmpl) = &rule.to else { continue };
        let needs_date = has_date_placeholder(tmpl);
        if needs_date {
            for &d in &dates {
                if let Ok(res) = resolve_dest(&folder.path, tmpl, d, home_dir)
                    && seen.insert(res.dir.to_lowercase())
                {
                    out.push(res.dir);
                }
            }
        } else if let Ok(res) = resolve_dest(&folder.path, tmpl, (2026, 1, 1), home_dir)
            && seen.insert(res.dir.to_lowercase())
        {
            out.push(res.dir);
        }
    }
    out
}

// ---- Khớp tên miền từ Zone.Identifier ----

fn extract_host(url: &str) -> Option<String> {
    let s = url.trim().to_ascii_lowercase();
    let s = s.strip_prefix("blob:").unwrap_or(&s);
    let (_, rest) = s.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if host_port.starts_with('[') {
        host_port.split(']').next()?.trim_start_matches('[')
    } else {
        host_port.split(':').next()?
    };
    let host = host.trim_end_matches('.');
    (!host.is_empty()).then(|| host.to_string())
}

fn normalize_domain(pat: &str) -> Option<String> {
    let s = pat.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let host = if s.contains("://") {
        extract_host(&s)?
    } else {
        let h = s.split(['/', '?', '#']).next().unwrap_or(&s);
        h.split(':').next().unwrap_or(h).to_string()
    };
    let host = host.trim_start_matches("*.").trim_start_matches('.').trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_string())
}

fn domain_matches(urls: &[String], patterns: &[String]) -> bool {
    if urls.is_empty() || patterns.is_empty() {
        return false;
    }
    urls.iter().filter_map(|u| extract_host(u)).any(|host| {
        patterns.iter().filter_map(|p| normalize_domain(p)).any(|pat| {
            host == pat || host.strip_suffix(&pat).is_some_and(|pre| pre.ends_with('.'))
        })
    })
}

// ---- Nhóm file đi chung ----

const PHOTOS: [&str; 4] = [".heic", ".heif", ".jpg", ".jpeg"];
const RAW_EXTS: [&str; 12] = [
    ".dng", ".cr2", ".cr3", ".nef", ".nrw", ".arw", ".raf", ".orf", ".rw2", ".pef", ".srw", ".3fr",
];
const VIDEOS: [&str; 8] = [".mp4", ".mov", ".mkv", ".avi", ".webm", ".m4v", ".mts", ".wmv"];
const SUBTITLES: [&str; 6] = [".srt", ".ass", ".ssa", ".sub", ".idx", ".vtt"];
const SIDECARS: [&str; 3] = [".aae", ".xmp", ".thm"];
const WEB_PAGES: [&str; 3] = [".html", ".htm", ".xhtml"];

fn is_camera_stem(stem_lower: &str) -> bool {
    let digits_only = |s: &str, min: usize| s.len() >= min && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(rest) = stem_lower.strip_prefix("img_") {
        let rest = rest.strip_prefix('e').unwrap_or(rest);
        return digits_only(rest, 4);
    }
    if let Some(rest) = stem_lower.strip_prefix("dsc_").or_else(|| stem_lower.strip_prefix("dsc")) {
        return digits_only(rest, 4);
    }
    if let Some(rest) = stem_lower.strip_prefix("pxl_").or_else(|| stem_lower.strip_prefix("mvimg_")) {
        let body: String = rest.chars().filter(|&c| c != '_').collect();
        return digits_only(&body, 8);
    }
    false
}

fn archive_first_ext(ext: &str) -> Option<&'static [&'static str]> {
    let rest = ext.strip_prefix('.')?;
    if (3..=4).contains(&rest.len()) && rest.as_bytes()[1..].iter().all(u8::is_ascii_digit) {
        match rest.as_bytes()[0] {
            b'r' => return Some(&[".rar"]),
            b'z' => return Some(&[".zip"]),
            _ => {}
        }
    }
    if rest.len() == 3 && rest.bytes().all(|b| b.is_ascii_digit()) {
        return Some(&[".7z", ".zip", ".rar"]);
    }
    None
}

fn leader_of_lower<'a>(
    name_lower: &str,
    is_dir: bool,
    files: &'a HashMap<String, &'a str>,
) -> Option<&'a str> {
    let find = |stem: &str, exts: &[&str]| -> Option<&'a str> {
        exts.iter().find_map(|ext| files.get(&format!("{stem}{ext}")).copied())
    };

    if is_dir {
        let stem = name_lower.strip_suffix("_files").or_else(|| name_lower.strip_suffix(".files"))?;
        return find(stem, &WEB_PAGES);
    }

    let (stem, ext) = split_ext(name_lower);
    if RAW_EXTS.contains(&ext) {
        return find(stem, &PHOTOS);
    }
    if ext == ".mov" {
        return find(stem, &PHOTOS[..2])
            .or_else(|| is_camera_stem(stem).then(|| find(stem, &PHOTOS[2..])).flatten());
    }
    if let Some(firsts) = archive_first_ext(ext) {
        if let Some(found) = find(stem, firsts) {
            return Some(found);
        }
        // Dạng tách mảnh `archive.7z.001`, `archive.7z.002`: mảnh sau đi theo `.001`.
        if ext != ".001"
            && ext.len() == 4
            && ext.as_bytes()[1..].iter().all(u8::is_ascii_digit)
            && let Some(first) = files.get(&format!("{stem}.001")).copied()
        {
            return Some(first);
        }
        return None;
    }
    if SIDECARS.contains(&ext) {
        if let Some(&exact) = files.get(stem) {
            let (_, e2) = split_ext(stem);
            if PHOTOS.contains(&e2) || RAW_EXTS.contains(&e2) || VIDEOS.contains(&e2) {
                return Some(exact);
            }
        }
        return [&RAW_EXTS[..], &PHOTOS, &VIDEOS].iter().find_map(|exts| find(stem, exts));
    }
    if SUBTITLES.contains(&ext) {
        // Hỗ trợ `Film.en.forced.srt` (tối đa 2 thẻ ngôn ngữ trước đuôi phụ đề).
        let mut cur = stem;
        for _ in 0..3 {
            if let Some(found) = find(cur, &VIDEOS) {
                return Some(found);
            }
            let (next, _) = split_ext(cur);
            if next == cur {
                break;
            }
            cur = next;
        }
    }
    None
}

/// Tìm file đi chung: ánh xạ `tên file phụ -> tên file chính`.
pub fn group_together(entries: &[Entry]) -> HashMap<String, String> {
    let mut files: HashMap<String, &str> = HashMap::with_capacity(entries.len());
    for e in entries {
        if !e.is_dir {
            files.insert(e.name.to_lowercase(), &e.name);
        }
    }
    let mut out = HashMap::new();
    for e in entries {
        let mut cur_lower = e.name.to_lowercase();
        let mut cur_dir = e.is_dir;
        let mut leader: Option<&str> = None;
        for _ in 0..4 {
            let Some(next) = leader_of_lower(&cur_lower, cur_dir, &files) else { break };
            if next.eq_ignore_ascii_case(&e.name) {
                break;
            }
            leader = Some(next);
            cur_lower = next.to_lowercase();
            cur_dir = false;
        }
        if let Some(lead) = leader
            && ending_after(lead, &e.name).is_some()
        {
            out.insert(e.name.clone(), lead.to_string());
        }
    }
    out
}

/// Phần đuôi đứng sau phần gốc tên của file chính (ví dụ `.vi.srt`, `_files`, `.MOV`).
pub fn ending_after<'a>(leader: &str, member: &'a str) -> Option<&'a str> {
    let (lead_stem, _) = split_ext(leader);
    let stem_chars = lead_stem.chars().count();
    let split_byte = member
        .char_indices()
        .nth(stem_chars)
        .map_or(member.len(), |(idx, _)| idx);
    let (head, tail) = member.split_at(split_byte);
    if head.to_lowercase() != lead_stem.to_lowercase() {
        return None;
    }
    if tail.starts_with('.') || tail.to_lowercase() == "_files" {
        Some(tail)
    } else {
        None
    }
}

// ---- Đánh giá luật & giải thích ----

enum CompiledCond {
    Name(Match, Vec<String>),
    Kind(Vec<Kind>),
    Older(u32),
    Newer(u32),
    Larger(u64),
    Smaller(u64),
    From(Vec<String>),
    Not(Box<CompiledCond>),
}

impl CompiledCond {
    fn compile(c: &Cond) -> Self {
        match c {
            Cond::Name(Match::Is, words) => CompiledCond::Name(Match::Is, words.clone()),
            Cond::Name(m, words) => CompiledCond::Name(*m, words.iter().map(|w| bare(w)).collect()),
            Cond::Kind(ks) => CompiledCond::Kind(ks.clone()),
            Cond::Older(d) => CompiledCond::Older(*d),
            Cond::Newer(d) => CompiledCond::Newer(*d),
            Cond::Larger(b) => CompiledCond::Larger(*b),
            Cond::Smaller(b) => CompiledCond::Smaller(*b),
            Cond::From(sites) => CompiledCond::From(sites.iter().filter_map(|s| normalize_domain(s)).collect()),
            Cond::Not(inner) => CompiledCond::Not(Box::new(Self::compile(inner))),
        }
    }

    fn eval(&self, entry: &Entry, name_bare: &str, kind: Option<Kind>, hosts: &[String], now_unix: i64) -> bool {
        match self {
            CompiledCond::Name(m, words) => match m {
                Match::Has => words.iter().any(|w| !w.is_empty() && name_bare.contains(w.as_str())),
                Match::Starts => words.iter().any(|w| !w.is_empty() && name_bare.starts_with(w.as_str())),
                Match::Ends => words.iter().any(|w| !w.is_empty() && name_bare.ends_with(w.as_str())),
                Match::Is => words.contains(&entry.name),
            },
            CompiledCond::Kind(ks) => kind.is_some_and(|k| ks.contains(&k)),
            CompiledCond::Older(days) => {
                let age = now_unix.saturating_sub(entry.arrived()).max(0) as u64;
                age >= u64::from(*days) * (DAY_SECS as u64)
            }
            CompiledCond::Newer(days) => {
                let age = now_unix.saturating_sub(entry.arrived()).max(0) as u64;
                age < u64::from(*days) * (DAY_SECS as u64)
            }
            CompiledCond::Larger(bytes) => entry.size > *bytes,
            CompiledCond::Smaller(bytes) => entry.size < *bytes,
            CompiledCond::From(pats) => {
                !pats.is_empty()
                    && hosts.iter().any(|h| {
                        pats.iter().any(|p| h == p || h.strip_suffix(p.as_str()).is_some_and(|pre| pre.ends_with('.')))
                    })
            }
            CompiledCond::Not(inner) => !inner.eval(entry, name_bare, kind, hosts, now_unix),
        }
    }
}

struct CompiledRule<'a> {
    index: usize,
    rule: &'a Rule,
    when: Vec<CompiledCond>,
}

impl<'a> CompiledRule<'a> {
    fn compile(index: usize, rule: &'a Rule) -> Self {
        Self {
            index,
            rule,
            when: rule.when.iter().map(CompiledCond::compile).collect(),
        }
    }

    fn matches(&self, entry: &Entry, name_bare: &str, kind: Option<Kind>, hosts: &[String], now_unix: i64) -> bool {
        if !self.rule.on {
            return false;
        }
        if self.when.is_empty() {
            return true;
        }
        if self.rule.any {
            self.when.iter().any(|c| c.eval(entry, name_bare, kind, hosts, now_unix))
        } else {
            self.when.iter().all(|c| c.eval(entry, name_bare, kind, hosts, now_unix))
        }
    }
}

fn eval_cond(c: &Cond, entry: &Entry, name_bare: &str, now_unix: i64) -> bool {
    match c {
        Cond::Name(Match::Has, words) => words.iter().any(|w| {
            let w = bare(w);
            !w.is_empty() && name_bare.contains(&w)
        }),
        Cond::Name(Match::Starts, words) => words.iter().any(|w| {
            let w = bare(w);
            !w.is_empty() && name_bare.starts_with(&w)
        }),
        Cond::Name(Match::Ends, words) => words.iter().any(|w| {
            let w = bare(w);
            !w.is_empty() && name_bare.ends_with(&w)
        }),
        Cond::Name(Match::Is, words) => words.contains(&entry.name),
        Cond::Kind(ks) => Kind::of_name(&entry.name).is_some_and(|k| ks.contains(&k)),
        Cond::Older(days) => {
            let age = now_unix.saturating_sub(entry.arrived()).max(0) as u64;
            age >= u64::from(*days) * (DAY_SECS as u64)
        }
        Cond::Newer(days) => {
            let age = now_unix.saturating_sub(entry.arrived()).max(0) as u64;
            age < u64::from(*days) * (DAY_SECS as u64)
        }
        Cond::Larger(bytes) => entry.size > *bytes,
        Cond::Smaller(bytes) => entry.size < *bytes,
        Cond::From(sites) => domain_matches(&entry.from, sites),
        Cond::Not(inner) => !eval_cond(inner, entry, name_bare, now_unix),
    }
}

fn cond_miss_reason(c: &Cond) -> String {
    match c {
        Cond::Name(Match::Has, _) => crate::t!("Tên không chứa từ khóa", "Missing keyword").into(),
        Cond::Name(Match::Starts, _) => crate::t!("Tên không bắt đầu đúng mẫu", "Wrong prefix").into(),
        Cond::Name(Match::Ends, _) => crate::t!("Tên không kết thúc đúng mẫu", "Wrong suffix").into(),
        Cond::Name(Match::Is, _) => crate::t!("Tên không khớp nguyên văn", "Name does not match").into(),
        Cond::Kind(_) => crate::t!("Không đúng loại file", "Wrong file type").into(),
        Cond::Older(d) => crate::tf!("Chưa cũ quá {d} ngày", "Not older than {d}d"),
        Cond::Newer(d) => crate::tf!("Cũ hơn {d} ngày", "Older than {d}d"),
        Cond::Larger(_) => crate::t!("Nhỏ hơn ngưỡng dung lượng", "Below size limit").into(),
        Cond::Smaller(_) => crate::t!("Lớn hơn ngưỡng dung lượng", "Above size limit").into(),
        Cond::From(_) => crate::t!("Không tải từ trang web này", "Different download site").into(),
        Cond::Not(_) => crate::t!("Khớp điều kiện loại trừ", "Excluded by rule").into(),
    }
}

/// Giải thích với một file: luật nào nhận nó và vì sao từng luật đứng trên không nhận.
pub fn explain(rules: &[Rule], entry: &Entry, now_unix: i64) -> Explain {
    let name_bare = bare(&entry.name);
    let mut missed = Vec::new();
    for (idx, rule) in rules.iter().enumerate() {
        if !rule.on {
            missed.push(MissedRule {
                index: idx,
                name: rule.name.clone(),
                reason: crate::t!("Luật đang tắt", "Rule disabled").into(),
            });
            continue;
        }
        if rule.when.is_empty() {
            return Explain { matched: Some(idx), rule_name: Some(rule.name.clone()), missed };
        }
        if rule.any {
            if rule.when.iter().any(|c| eval_cond(c, entry, &name_bare, now_unix)) {
                return Explain { matched: Some(idx), rule_name: Some(rule.name.clone()), missed };
            }
            missed.push(MissedRule {
                index: idx,
                name: rule.name.clone(),
                reason: crate::t!("Không khớp điều kiện nào", "No conditions matched").into(),
            });
        } else if let Some(failed) = rule.when.iter().find(|c| !eval_cond(c, entry, &name_bare, now_unix)) {
            missed.push(MissedRule {
                index: idx,
                name: rule.name.clone(),
                reason: cond_miss_reason(failed),
            });
        } else {
            return Explain { matched: Some(idx), rule_name: Some(rule.name.clone()), missed };
        }
    }
    Explain { matched: None, rule_name: None, missed }
}

// ---- Bộ lập kế hoạch thuần ----

/// Lập kế hoạch sắp xếp thuần từ danh sách file và tên đã có ở đích (không chạm ổ đĩa).
pub fn plan(input: &PlanInput<'_>) -> Plan {
    let root = normalize_path(&input.folder.path);
    let root_lower = root.to_lowercase();
    let compiled: Vec<CompiledRule<'_>> = input
        .folder
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| CompiledRule::compile(i, r))
        .collect();

    let together = group_together(input.entries);
    let mut followers_of: HashMap<&str, Vec<&Entry>> = HashMap::new();
    let mut leaders: Vec<&Entry> = Vec::new();
    for e in input.entries {
        if let Some(lead) = together.get(&e.name) {
            followers_of.entry(lead.as_str()).or_default().push(e);
        } else {
            leaders.push(e);
        }
    }

    let mut out = Plan { folder: root.clone(), ..Default::default() };
    // Đích -> tập tên chữ thường đã chiếm chỗ trong kế hoạch này.
    let mut used: HashMap<String, HashSet<String>> = HashMap::new();
    // (đích chữ thường, tên chính chữ thường) -> số thứ tự gần nhất đã cấp, để 10.000 file trùng tên vẫn O(1).
    let mut last_num: HashMap<(String, String), usize> = HashMap::new();

    for leader in leaders {
        let followers = followers_of.remove(leader.name.as_str()).unwrap_or_default();
        let name_bare = bare(&leader.name);
        let kind = Kind::of_name(&leader.name);
        let hosts: Vec<String> = leader.from.iter().filter_map(|u| extract_host(u)).collect();

        let Some(matched) = compiled.iter().find(|r| r.matches(leader, &name_bare, kind, &hosts, input.now_unix))
        else {
            out.unmatched.push(leader.name.clone());
            for f in followers {
                out.unmatched.push(f.name.clone());
            }
            continue;
        };

        let mut members: Vec<&Entry> = Vec::with_capacity(1 + followers.len());
        members.push(leader);
        members.extend(followers);

        match &matched.rule.to {
            To::Trash => {
                for m in members {
                    // Không tự đưa thư mục đi kèm (như `<tên>_files`) vào Thùng rác chỉ vì trùng tên.
                    if m.is_dir {
                        out.skipped.push(Skipped {
                            name: m.name.clone(),
                            reason: crate::t!("Không tự đưa thư mục đi kèm vào Thùng rác", "Cannot auto-delete a companion folder").into(),
                        });
                        continue;
                    }
                    let from = format!("{root}\\{}", m.name);
                    let is_lead = m.name == leader.name;
                    out.items.push(PlanItem {
                        id: make_item_id(&m.name, "trash"),
                        source: m.name.clone(),
                        from,
                        group: crate::t!("Thùng rác", "Recycle bin").into(),
                        to: String::new(),
                        trash: true,
                        is_dir: m.is_dir,
                        leader: (!is_lead).then(|| leader.name.clone()),
                        rule_index: matched.index,
                        rule_name: matched.rule.name.clone(),
                        size: m.size,
                        created: m.created,
                        modified: m.modified,
                        file_id: m.file_id,
                    });
                }
            }
            To::Folder(tmpl) => {
                let resolved = match resolve_dest(&root, tmpl, leader.effective_date(), input.home_dir) {
                    Ok(r) => r,
                    Err(reason) => {
                        for m in members {
                            out.skipped.push(Skipped { name: m.name.clone(), reason: reason.clone() });
                        }
                        continue;
                    }
                };
                if let Some(base) = &resolved.outside_base
                    && !input.existing_dirs.contains(&base.to_lowercase())
                {
                    let reason = crate::tf!("Thư mục đích chưa tồn tại: {base}", "Destination does not exist: {base}");
                    for m in members {
                        out.skipped.push(Skipped { name: m.name.clone(), reason: reason.clone() });
                    }
                    continue;
                }
                let dest_lower = resolved.dir.to_lowercase();
                // Đã nằm đúng thư mục đích thì ở yên.
                if dest_lower == root_lower {
                    continue;
                }

                let existing_in_dest = input.existing.get(&dest_lower);
                let used_in_dest = used.entry(dest_lower.clone()).or_default();
                let is_free = |cand: &str, used_set: &HashSet<String>| {
                    let k = cand.to_lowercase();
                    !used_set.contains(&k) && !existing_in_dest.is_some_and(|s| s.contains(&k))
                };

                let (lead_stem, lead_ext) = if leader.is_dir {
                    (leader.name.as_str(), "")
                } else {
                    split_ext(&leader.name)
                };
                let endings: Vec<&str> = members
                    .iter()
                    .enumerate()
                    .map(|(idx, m)| {
                        if idx == 0 {
                            lead_ext
                        } else {
                            ending_after(&leader.name, &m.name).unwrap_or_else(|| split_ext(&m.name).1)
                        }
                    })
                    .collect();

                let mut chosen: Vec<String> = members.iter().map(|m| m.name.clone()).collect();
                if chosen.iter().any(|c| !is_free(c, used_in_dest)) {
                    let key = (dest_lower.clone(), leader.name.to_lowercase());
                    let start = *last_num.get(&key).unwrap_or(&1) + 1;
                    let mut found = None;
                    for n in start..start.saturating_add(100_000) {
                        let cands: Vec<String> =
                            endings.iter().map(|end| format!("{lead_stem} {n}{end}")).collect();
                        if cands.iter().all(|c| is_free(c, used_in_dest)) {
                            last_num.insert(key, n);
                            found = Some(cands);
                            break;
                        }
                    }
                    let Some(cands) = found else {
                        for m in members {
                            out.skipped.push(Skipped {
                                name: m.name.clone(),
                                reason: crate::t!("Quá nhiều file trùng tên ở thư mục đích", "Too many duplicate names at destination").into(),
                            });
                        }
                        continue;
                    };
                    chosen = cands;
                }

                for (m, dest_name) in members.into_iter().zip(chosen) {
                    used_in_dest.insert(dest_name.to_lowercase());
                    let from = format!("{root}\\{}", m.name);
                    let to = format!("{}\\{dest_name}", resolved.dir);
                    let is_lead = m.name == leader.name;
                    out.items.push(PlanItem {
                        id: make_item_id(&m.name, &to),
                        source: m.name.clone(),
                        from,
                        group: resolved.group.clone(),
                        to,
                        trash: false,
                        is_dir: m.is_dir,
                        leader: (!is_lead).then(|| leader.name.clone()),
                        rule_index: matched.index,
                        rule_name: matched.rule.name.clone(),
                        size: m.size,
                        created: m.created,
                        modified: m.modified,
                        file_id: m.file_id,
                    });
                }
            }
        }
    }

    out
}

fn make_item_id(source: &str, dest: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.bytes().chain([0]).chain(dest.bytes()) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

// ---- Đọc và ghi `%APPDATA%\Pilune\sort.toml` ----

fn line_of(src: &str, byte_offset: usize) -> usize {
    let end = byte_offset.min(src.len());
    src.as_bytes()[..end].iter().filter(|&&b| b == b'\n').count() + 1
}

fn parse_size_item(item: &Item) -> Result<u64, String> {
    if let Some(n) = item.as_integer() {
        return u64::try_from(n).map_err(|_| crate::t!("Dung lượng phải lớn hơn hoặc bằng 0", "Size must be nonnegative").into());
    }
    let Some(text) = item.as_str() else {
        return Err(crate::t!("Dung lượng phải là số byte hoặc chuỗi như \"10 MB\"", "Use bytes or a size such as “10 MB”").into());
    };
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let num: f64 = text[..end].parse().map_err(|_| crate::tf!("Dung lượng không hợp lệ: {text}", "Invalid size: {text}"))?;
    let unit = text[end..].trim().to_ascii_lowercase();
    let scale: f64 = match unit.as_str() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" => 1_000.0,
        "kib" => 1_024.0,
        "m" | "mb" => 1_000_000.0,
        "mib" => 1_048_576.0,
        "g" | "gb" => 1_000_000_000.0,
        "gib" => 1_073_741_824.0,
        "t" | "tb" => 1_000_000_000_000.0,
        _ => return Err(crate::tf!("Đơn vị dung lượng không hợp lệ: {unit}", "Invalid size unit: {unit}")),
    };
    if !num.is_finite() || num < 0.0 || num * scale > u64::MAX as f64 {
        return Err(crate::tf!("Dung lượng ngoài phạm vi: {text}", "Size out of range: {text}"));
    }
    Ok((num * scale).round() as u64)
}

fn parse_str_list(item: &Item, field: &str) -> Result<Vec<String>, String> {
    let arr = item.as_array().ok_or_else(|| crate::tf!("Trường `{field}` phải là danh sách chuỗi", "Field `{field}` must be a string list"))?;
    let mut out = Vec::with_capacity(arr.len());
    for v in arr {
        let s = v.as_str().ok_or_else(|| crate::tf!("Phần tử của `{field}` phải là chuỗi", "`{field}` items must be strings"))?;
        out.push(s.to_string());
    }
    Ok(out)
}

fn parse_cond_table<'a, I>(entries: I) -> Result<Vec<Cond>, String>
where
    I: IntoIterator<Item = (&'a str, &'a Item)>,
{
    let mut out = Vec::new();
    for (k, v) in entries {
        match k {
            "type" => {
                let raw = parse_str_list(v, "type")?;
                let mut ks = Vec::with_capacity(raw.len());
                for s in raw {
                    let kind = Kind::from_key(&s).ok_or_else(|| crate::tf!("Loại file không hợp lệ: {s}", "Invalid file type: {s}"))?;
                    ks.push(kind);
                }
                out.push(Cond::Kind(ks));
            }
            "name_contains" => out.push(Cond::Name(Match::Has, parse_str_list(v, "name_contains")?)),
            "name_starts" => out.push(Cond::Name(Match::Starts, parse_str_list(v, "name_starts")?)),
            "name_ends" => out.push(Cond::Name(Match::Ends, parse_str_list(v, "name_ends")?)),
            "name_is" => out.push(Cond::Name(Match::Is, parse_str_list(v, "name_is")?)),
            "older_than" => {
                let n = v.as_integer().ok_or(crate::t!("Trường `older_than` phải là số ngày nguyên", "`older_than` must be whole days"))?;
                let d = u32::try_from(n).map_err(|_| crate::t!("Số ngày `older_than` không hợp lệ", "Invalid `older_than` days"))?;
                out.push(Cond::Older(d));
            }
            "newer_than" => {
                let n = v.as_integer().ok_or(crate::t!("Trường `newer_than` phải là số ngày nguyên", "`newer_than` must be whole days"))?;
                let d = u32::try_from(n).map_err(|_| crate::t!("Số ngày `newer_than` không hợp lệ", "Invalid `newer_than` days"))?;
                out.push(Cond::Newer(d));
            }
            "larger_than" => out.push(Cond::Larger(parse_size_item(v)?)),
            "smaller_than" => out.push(Cond::Smaller(parse_size_item(v)?)),
            "from_site" => out.push(Cond::From(parse_str_list(v, "from_site")?)),
            "not" => {
                if let Some(arr) = v.as_array() {
                    for elem in arr {
                        let tbl = elem
                            .as_inline_table()
                            .ok_or(crate::t!("Mỗi phần tử trong `not` phải là bảng điều kiện `{ ... }`", "Each `not` item must be a condition table"))?;
                        let sub = parse_cond_inline(tbl)?;
                        if sub.len() != 1 {
                            return Err(crate::t!("Mỗi mục trong `not` phải chứa đúng một điều kiện", "Each `not` item needs one condition").into());
                        }
                        out.push(Cond::Not(Box::new(sub.into_iter().next().unwrap())));
                    }
                } else if let Some(tbl) = v.as_inline_table() {
                    let sub = parse_cond_inline(tbl)?;
                    if sub.len() != 1 {
                        return Err(crate::t!("Trường `not` phải chứa đúng một điều kiện", "`not` needs one condition").into());
                    }
                    out.push(Cond::Not(Box::new(sub.into_iter().next().unwrap())));
                } else if let Some(tbl) = v.as_table() {
                    let sub = parse_cond_table(tbl.iter())?;
                    if sub.len() != 1 {
                        return Err(crate::t!("Trường `not` phải chứa đúng một điều kiện", "`not` needs one condition").into());
                    }
                    out.push(Cond::Not(Box::new(sub.into_iter().next().unwrap())));
                } else {
                    return Err(crate::t!("Trường `not` phải là bảng hoặc danh sách bảng điều kiện", "`not` must be a table or table list").into());
                }
            }
            other => return Err(crate::tf!("Không nhận ra khóa điều kiện `{other}`", "Unknown condition key `{other}`")),
        }
    }
    Ok(out)
}

fn parse_cond_inline(tbl: &InlineTable) -> Result<Vec<Cond>, String> {
    let mut items: Vec<(&str, Item)> = Vec::with_capacity(tbl.len());
    for (k, v) in tbl.iter() {
        items.push((k, Item::Value(v.clone())));
    }
    parse_cond_table(items.iter().map(|(k, v)| (*k, v)))
}

fn parse_rule_table(tbl: &Table) -> Result<Rule, String> {
    let mut name = String::new();
    let mut on = true;
    let mut any = false;
    let mut to_folder: Option<String> = None;
    let mut to_trash = false;
    let mut when = Vec::new();
    let mut flat_conds: Vec<(&str, &Item)> = Vec::new();

    for (k, v) in tbl.iter() {
        match k {
            "name" => name = v.as_str().ok_or(crate::t!("Trường `name` phải là chuỗi", "`name` must be a string"))?.to_string(),
            "enabled" => on = v.as_bool().ok_or(crate::t!("Trường `enabled` phải là true/false", "`enabled` must be true/false"))?,
            "any" => any = v.as_bool().ok_or(crate::t!("Trường `any` phải là true/false", "`any` must be true/false"))?,
            "to" => {
                let raw = v.as_str().ok_or(crate::t!("Trường `to` phải là chuỗi đường dẫn", "`to` must be a path string"))?;
                to_folder = Some(validate_dest_template(raw)?);
            }
            "recycle_bin" => to_trash = v.as_bool().ok_or(crate::t!("Trường `recycle_bin` phải là true/false", "`recycle_bin` must be true/false"))?,
            "when" => {
                let arr = v.as_array().ok_or(crate::t!("Trường `when` phải là danh sách bảng", "`when` must be a table list"))?;
                for elem in arr {
                    let sub = elem
                        .as_inline_table()
                        .ok_or(crate::t!("Mỗi phần tử `when` phải là bảng `{ ... }`", "Each `when` item must be a table"))?;
                    when.extend(parse_cond_inline(sub)?);
                }
            }
            _ => flat_conds.push((k, v)),
        }
    }
    when.extend(parse_cond_table(flat_conds)?);

    let to = match (to_folder, to_trash) {
        (Some(_), true) => return Err(crate::t!("Không thể đặt cả `to` và `recycle_bin = true` cùng lúc", "Cannot combine `to` and `recycle_bin = true`").into()),
        (None, false) => return Err(crate::t!("Luật thiếu đích `to` hoặc `recycle_bin = true`", "Missing `to` or `recycle_bin = true`").into()),
        (Some(dir), false) => To::Folder(dir),
        (None, true) => To::Trash,
    };
    if name.trim().is_empty() {
        name = match &to {
            To::Folder(dir) => dir.clone(),
            To::Trash => crate::t!("Thùng rác", "Recycle bin").into(),
        };
    }
    Ok(Rule { name, on, any, when, to })
}

/// Đọc `sort.toml`. Luật viết sai được ghi vào `SortConfig::broken` (tắt và giữ nguyên chữ), các luật khác vẫn chạy.
pub fn parse_toml(src: &str) -> SortConfig {
    let clean = src.strip_prefix('\u{feff}').unwrap_or(src);
    let doc = match clean.parse::<DocumentMut>() {
        Ok(d) => d,
        Err(err) => {
            let line = err.span().map(|r| line_of(clean, r.start)).unwrap_or(1);
            return SortConfig {
                ignore: vec![],
                folders: vec![],
                broken: vec![BrokenRule {
                    folder: None,
                    line,
                    reason: crate::tf!("Lỗi cú pháp TOML ở dòng {line}: {}", "TOML error on line {line}: {}", err.message()),
                    raw: clean.to_string(),
                }],
            };
        }
    };

    let mut cfg = SortConfig::default();
    if let Some(item) = doc.get("never_touch") {
        match parse_str_list(item, "never_touch") {
            Ok(list) => cfg.ignore = list,
            Err(reason) => cfg.broken.push(BrokenRule {
                folder: None,
                line: item.span().map(|r| line_of(clean, r.start)).unwrap_or(1),
                reason,
                raw: item.to_string(),
            }),
        }
    }

    if let Some(folders_item) = doc.get("folder") {
        let Some(folders) = folders_item.as_array_of_tables() else {
            cfg.broken.push(BrokenRule {
                folder: None,
                line: folders_item.span().map(|r| line_of(clean, r.start)).unwrap_or(1),
                reason: crate::t!("Mục `folder` phải là danh sách bảng `[[folder]]`", "Use a `[[folder]]` table list").into(),
                raw: folders_item.to_string(),
            });
            return cfg;
        };

        for f_tbl in folders.iter() {
            let path = match f_tbl.get("path").and_then(Item::as_str) {
                Some(p) if !p.trim().is_empty() => normalize_path(p),
                _ => {
                    let line = f_tbl.span().map(|r| line_of(clean, r.start)).unwrap_or(1);
                    cfg.broken.push(BrokenRule {
                        folder: None,
                        line,
                        reason: crate::t!("Thư mục thiếu `path` hợp lệ", "Missing valid `path`").into(),
                        raw: format!("[[folder]]\n{}", f_tbl),
                    });
                    continue;
                }
            };
            let watch = f_tbl.get("watch").and_then(Item::as_bool).unwrap_or(false);
            let folder_idx = cfg.folders.len();
            let mut rules = Vec::new();
            if let Some(rule_item) = f_tbl.get("rule") {
                if let Some(rule_arr) = rule_item.as_array_of_tables() {
                    for r_tbl in rule_arr.iter() {
                        match parse_rule_table(r_tbl) {
                            Ok(rule) => rules.push(rule),
                            Err(reason) => {
                                let line = r_tbl.span().map(|r| line_of(clean, r.start)).unwrap_or(1);
                                let raw = format!("[[folder.rule]]\n{}", r_tbl.to_string().trim());
                                cfg.broken.push(BrokenRule {
                                    folder: Some(folder_idx),
                                    line,
                                    reason,
                                    raw,
                                });
                            }
                        }
                    }
                } else {
                    let line = rule_item.span().map(|r| line_of(clean, r.start)).unwrap_or(1);
                    cfg.broken.push(BrokenRule {
                        folder: Some(folder_idx),
                        line,
                        reason: crate::t!("Mục `rule` phải là danh sách `[[folder.rule]]`", "Use a `[[folder.rule]]` table list").into(),
                        raw: rule_item.to_string(),
                    });
                }
            }
            cfg.folders.push(Folder { path, watch, rules });
        }
    }
    cfg
}

fn str_array_val(items: &[String]) -> Value {
    let mut arr = Array::new();
    for s in items {
        arr.push(s.as_str());
    }
    Value::Array(arr)
}

fn cond_key_tag(c: &Cond) -> u8 {
    match c {
        Cond::Kind(_) => 1,
        Cond::Name(Match::Has, _) => 2,
        Cond::Name(Match::Starts, _) => 3,
        Cond::Name(Match::Ends, _) => 4,
        Cond::Name(Match::Is, _) => 5,
        Cond::Older(_) => 6,
        Cond::Newer(_) => 7,
        Cond::Larger(_) => 8,
        Cond::Smaller(_) => 9,
        Cond::From(_) => 10,
        Cond::Not(_) => 11,
    }
}

fn cond_to_inline(c: &Cond) -> InlineTable {
    let mut t = InlineTable::new();
    match c {
        Cond::Kind(ks) => {
            let keys: Vec<String> = ks.iter().map(|k| k.key().to_string()).collect();
            t.insert("type", str_array_val(&keys));
        }
        Cond::Name(Match::Has, ws) => {
            t.insert("name_contains", str_array_val(ws));
        }
        Cond::Name(Match::Starts, ws) => {
            t.insert("name_starts", str_array_val(ws));
        }
        Cond::Name(Match::Ends, ws) => {
            t.insert("name_ends", str_array_val(ws));
        }
        Cond::Name(Match::Is, ws) => {
            t.insert("name_is", str_array_val(ws));
        }
        Cond::Older(d) => {
            t.insert("older_than", Value::from(i64::from(*d)));
        }
        Cond::Newer(d) => {
            t.insert("newer_than", Value::from(i64::from(*d)));
        }
        Cond::Larger(b) => {
            t.insert("larger_than", size_to_val(*b));
        }
        Cond::Smaller(b) => {
            t.insert("smaller_than", size_to_val(*b));
        }
        Cond::From(sites) => {
            t.insert("from_site", str_array_val(sites));
        }
        Cond::Not(inner) => {
            t.insert("not", Value::InlineTable(cond_to_inline(inner)));
        }
    }
    t
}

fn size_to_val(bytes: u64) -> Value {
    if let Ok(i) = i64::try_from(bytes) {
        Value::from(i)
    } else {
        Value::from(format!("{bytes} B"))
    }
}

fn format_rule_toml(rule: &Rule) -> String {
    let mut t = Table::new();
    t["name"] = toml_edit::value(rule.name.as_str());
    t["enabled"] = toml_edit::value(rule.on);
    if rule.any {
        t["any"] = toml_edit::value(true);
    }

    // Dùng khóa phẳng khi không có điều kiện trùng loại (trừ nhiều mục `khong` được gộp thành mảng).
    let mut seen_tags = HashSet::new();
    let can_flatten = rule.when.iter().all(|c| match c {
        Cond::Not(_) => true,
        _ => seen_tags.insert(cond_key_tag(c)),
    });

    if can_flatten {
        let mut nots = Array::new();
        for c in &rule.when {
            match c {
                Cond::Kind(ks) => {
                    let keys: Vec<String> = ks.iter().map(|k| k.key().to_string()).collect();
                    t["type"] = Item::Value(str_array_val(&keys));
                }
                Cond::Name(Match::Has, ws) => t["name_contains"] = Item::Value(str_array_val(ws)),
                Cond::Name(Match::Starts, ws) => t["name_starts"] = Item::Value(str_array_val(ws)),
                Cond::Name(Match::Ends, ws) => t["name_ends"] = Item::Value(str_array_val(ws)),
                Cond::Name(Match::Is, ws) => t["name_is"] = Item::Value(str_array_val(ws)),
                Cond::Older(d) => t["older_than"] = toml_edit::value(i64::from(*d)),
                Cond::Newer(d) => t["newer_than"] = toml_edit::value(i64::from(*d)),
                Cond::Larger(b) => t["larger_than"] = Item::Value(size_to_val(*b)),
                Cond::Smaller(b) => t["smaller_than"] = Item::Value(size_to_val(*b)),
                Cond::From(sites) => t["from_site"] = Item::Value(str_array_val(sites)),
                Cond::Not(inner) => nots.push(Value::InlineTable(cond_to_inline(inner))),
            }
        }
        if !nots.is_empty() {
            t["not"] = Item::Value(Value::Array(nots));
        }
    } else {
        let mut arr = Array::new();
        for c in &rule.when {
            arr.push(Value::InlineTable(cond_to_inline(c)));
        }
        t["when"] = Item::Value(Value::Array(arr));
    }

    match &rule.to {
        To::Folder(dir) => t["to"] = toml_edit::value(dir.as_str()),
        To::Trash => t["recycle_bin"] = toml_edit::value(true),
    }

    format!("[[folder.rule]]\n{}", t)
}

/// Xuất cấu hình ra chuỗi `sort.toml` có ghi chú tiếng Việt và giữ nguyên các luật sai đã ghi nhận.
pub fn format_toml(cfg: &SortConfig) -> String {
    let mut out = String::from(HEADER_COMMENT);
    let mut head = DocumentMut::new();
    head["never_touch"] = Item::Value(str_array_val(&cfg.ignore));
    out.push_str(&head.to_string());

    for (idx, folder) in cfg.folders.iter().enumerate() {
        out.push('\n');
        let mut ft = Table::new();
        ft["path"] = toml_edit::value(folder.path.as_str());
        ft["watch"] = toml_edit::value(folder.watch);
        out.push_str("[[folder]]\n");
        out.push_str(&ft.to_string());

        for rule in &folder.rules {
            out.push('\n');
            out.push_str(&format_rule_toml(rule));
        }
        for broken in cfg.broken.iter().filter(|b| b.folder == Some(idx)) {
            out.push('\n');
            out.push_str(&format!("# Luật viết sai (đã tắt): {}\n", broken.reason.replace('\n', " ")));
            out.push_str(broken.raw.trim());
            out.push('\n');
        }
    }
    out
}

// ---- Tiện ích hiển thị cho giao diện (thuần, không chạm đĩa) ----

fn parse_size_str(raw: &str) -> Result<u64, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(crate::t!("Nhập dung lượng (ví dụ 10 MB hoặc 500 KB)", "Enter size (e.g. 10 MB or 500 KB)").into());
    }
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(text.len());
    let num_str = text[..end].replace(',', ".");
    let num: f64 = num_str.parse().map_err(|_| crate::tf!("Dung lượng không hợp lệ: {text}", "Invalid size: {text}"))?;
    let unit = text[end..].trim().to_ascii_lowercase();
    let scale: f64 = match unit.as_str() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" => 1_000.0,
        "kib" => 1_024.0,
        "m" | "mb" => 1_000_000.0,
        "mib" => 1_048_576.0,
        "g" | "gb" => 1_000_000_000.0,
        "gib" => 1_073_741_824.0,
        "t" | "tb" => 1_000_000_000_000.0,
        _ => return Err(crate::tf!("Đơn vị dung lượng không hợp lệ: {unit}", "Invalid size unit: {unit}")),
    };
    if !num.is_finite() || num < 0.0 || num * scale > u64::MAX as f64 {
        return Err(crate::tf!("Dung lượng ngoài phạm vi: {text}", "Size out of range: {text}"));
    }
    Ok((num * scale).round() as u64)
}

pub fn format_size_short(bytes: u64) -> String {
    if bytes >= 1_000_000_000 && bytes.is_multiple_of(1_000_000_000) {
        format!("{} GB", bytes / 1_000_000_000)
    } else if bytes >= 1_000_000 && bytes.is_multiple_of(1_000_000) {
        format!("{} MB", bytes / 1_000_000)
    } else if bytes >= 1_000 && bytes.is_multiple_of(1_000) {
        format!("{} KB", bytes / 1_000)
    } else if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64).replace('.', crate::lang::decimal())
    } else if bytes >= 1 << 20 {
        format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64)
    } else if bytes >= 1 << 10 {
        format!("{:.0} KB", bytes as f64 / (1u64 << 10) as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Tên ngắn dễ đọc của thư mục nguồn (ví dụ Downloads -> "Tải xuống", Desktop -> "Màn hình nền").
pub fn folder_label(path: &str) -> String {
    let trimmed = normalize_path(path);
    let base = trimmed.rsplit('\\').next().unwrap_or(&trimmed);
    if base.is_empty() {
        return trimmed;
    }
    match base.to_ascii_lowercase().as_str() {
        "downloads" => crate::t!("Tải xuống", "Downloads").into(),
        "desktop" => crate::t!("Màn hình nền", "Desktop").into(),
        "documents" => crate::t!("Tài liệu", "Documents").into(),
        "pictures" => crate::t!("Ảnh", "Pictures").into(),
        "videos" => "Video".into(),
        "music" => crate::t!("Nhạc", "Music").into(),
        _ => base.to_string(),
    }
}

fn cond_summary(c: &Cond) -> String {
    match c {
        Cond::Kind(ks) => {
            let names: Vec<&str> = ks.iter().map(|k| k.label()).collect();
            if names.is_empty() { crate::t!("Loại bất kỳ", "Any type").into() } else { crate::tf!("Loại {}", "Type {}", names.join(", ")) }
        }
        Cond::Name(m, ws) => {
            let joined = ws.join(", ");
            match m {
                Match::Has => crate::tf!("Tên có {joined}", "Name contains {joined}"),
                Match::Starts => crate::tf!("Tên bắt đầu bằng {joined}", "Name starts with {joined}"),
                Match::Ends => crate::tf!("Tên kết thúc bằng {joined}", "Name ends with {joined}"),
                Match::Is => crate::tf!("Tên là {joined}", "Name is {joined}"),
            }
        }
        Cond::Older(d) => crate::tf!("cũ hơn {d} ngày", "older than {d}d"),
        Cond::Newer(d) => crate::tf!("mới hơn {d} ngày", "newer than {d}d"),
        Cond::Larger(b) => crate::tf!("lớn hơn {}", "larger than {}", format_size_short(*b)),
        Cond::Smaller(b) => crate::tf!("nhỏ hơn {}", "smaller than {}", format_size_short(*b)),
        Cond::From(sites) => crate::tf!("từ {}", "from {}", sites.join(", ")),
        Cond::Not(inner) => crate::tf!("không phải {}", "except {}", cond_summary(inner).to_lowercase()),
    }
}

/// Một dòng tóm tắt ngắn gọn các điều kiện của một luật để hiện trong danh sách luật.
pub fn rule_summary(rule: &Rule) -> String {
    if rule.when.is_empty() {
        return crate::t!("Mọi file còn lại", "All other files").into();
    }
    // The name of such a rule says the type already.
    if let [Cond::Kind(kinds)] = &rule.when[..]
        && let [kind] = kinds[..]
    {
        return format!("{}…", kind.extensions()[..6].join(", "));
    }
    let sep = if rule.any { crate::t!(" hoặc ", " or ") } else { " · " };
    let parts: Vec<String> = rule.when.iter().map(cond_summary).collect();
    parts.join(sep)
}

/// Chú thích khi trỏ vào một file trong danh sách xem trước: luật nào nhận và vì sao luật phía trên bỏ qua.
pub fn explain_tooltip(rules: &[Rule], entry: &Entry, now_unix: i64) -> String {
    let info = explain(rules, entry, now_unix);
    let mut lines = Vec::new();
    match info.rule_name {
        Some(name) => lines.push(crate::tf!("Nhận bởi luật \"{name}\"", "Matched rule “{name}”")),
        None => lines.push(crate::t!("Chưa có luật nào khớp file này", "No rule matched this file").into()),
    }
    if let Some(rule) = info.matched.and_then(|i| rules.get(i)) {
        lines.push(rule_summary(rule));
    }
    let active_missed: Vec<&MissedRule> = info
        .missed
        .iter()
        .filter(|m| rules.get(m.index).is_some_and(|r| r.on))
        .take(3)
        .collect();
    if !active_missed.is_empty() {
        lines.push(crate::t!("Các luật trên bỏ qua:", "Skipped by earlier rules:").into());
        for m in active_missed {
            lines.push(format!("• {}: {}", m.name, m.reason));
        }
    }
    lines.join("\n")
}

/// Tên file ở đích sau khi lập kế hoạch (kể cả số thứ tự nếu trùng tên).
pub fn dest_filename(item: &PlanItem) -> &str {
    if item.trash {
        return &item.source;
    }
    item.to.rsplit('\\').next().unwrap_or(&item.source)
}

/// Có phải file sẽ bị đổi tên để tránh trùng ở thư mục đích không.
pub fn is_renamed(item: &PlanItem) -> bool {
    !item.trash && dest_filename(item) != item.source
}

/// Khoá tra cứu icon thật của loại file trong `State::icons`.
pub fn icon_key_for_name(name: &str, is_dir: bool) -> String {
    if is_dir {
        return ICON_DIR.into();
    }
    let (_, ext) = split_ext(name);
    if ext.is_empty() { ICON_FILE.into() } else { ext.to_ascii_lowercase() }
}

/// Đuôi đại diện để lấy icon thật của một nhóm loại file trong danh sách luật.
pub const fn icon_key_for_kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Document => ".pdf",
        Kind::Image => ".jpg",
        Kind::Video => ".mp4",
        Kind::Music => ".mp3",
        Kind::Archive => ".zip",
        Kind::Installer => ".exe",
        Kind::Code => ".rs",
    }
}

/// Khoá icon loại file đứng đầu của một luật (để vẽ icon loại file -> icon nơi đến).
pub fn rule_lead_icon_key(rule: &Rule) -> String {
    for c in &rule.when {
        match c {
            Cond::Kind(ks) if !ks.is_empty() => return icon_key_for_kind(ks[0]).into(),
            Cond::Name(Match::Ends, ws) => {
                if let Some(w) = ws.first() {
                    let trimmed = w.trim();
                    if let Some(ext) = trimmed.strip_prefix('.') {
                        if !ext.is_empty() {
                            return format!(".{}", ext.to_ascii_lowercase());
                        }
                    } else if trimmed.len() <= 5 && trimmed.bytes().all(|b| b.is_ascii_alphanumeric()) {
                        return format!(".{}", trimmed.to_ascii_lowercase());
                    }
                }
            }
            _ => {}
        }
    }
    ICON_FILE.into()
}

fn single_dest_label(entry: &HistoryEntry) -> Option<String> {
    let first = entry.moves.first()?;
    if entry.moves.iter().all(|m| m.trash) {
        return Some(crate::t!("Thùng rác", "Recycle bin").into());
    }
    if entry.moves.iter().any(|m| m.trash) {
        return None;
    }
    let parent_name = |to: &str| -> Option<String> {
        let norm = normalize_path(to);
        let (dir, _) = norm.rsplit_once('\\')?;
        let base = dir.rsplit('\\').next().unwrap_or(dir);
        (!base.is_empty()).then(|| base.to_string())
    };
    let label = parent_name(&first.to)?;
    let same = entry
        .moves
        .iter()
        .all(|m| parent_name(&m.to).is_some_and(|p| p.eq_ignore_ascii_case(&label)));
    same.then_some(label)
}

/// Câu báo ngắn trên pill sau khi xếp xong: ưu tiên ghi đích nếu mọi file cùng vào một thư mục.
pub fn applied_pill_message(entry: &HistoryEntry) -> String {
    let count = entry.moves.len();
    match single_dest_label(entry) {
        Some(dest) => crate::tf!("Đã xếp {count} file vào {dest} · Hoàn tác", "Sorted {count} files to {dest} · Undo" | "Sorted {count} file to {dest} · Undo" if count == 1),
        None => crate::tf!("Đã xếp {count} file · Hoàn tác", "Sorted {count} files · Undo" | "Sorted {count} file · Undo" if count == 1),
    }
}

/// Tính cửa sổ dòng đang hiển thị cho danh sách dài (ảo hoá giống bảng tiến trình).
pub fn sort_window(total: usize, scroll_top: usize, viewport_h: f32, row_h: f32) -> SortWindow {
    let row_h = row_h.max(1.0);
    let visible = (viewport_h / row_h).floor().max(1.0) as usize;
    let max_top = total.saturating_sub(visible);
    let start = scroll_top.min(max_top);
    let end = (start + visible).min(total);
    let thumb_h = if total <= visible {
        viewport_h
    } else {
        ((visible as f32 / total as f32) * viewport_h).clamp(28.0, viewport_h)
    };
    let thumb_y = if max_top == 0 {
        0.0
    } else {
        (start as f32 / max_top as f32) * (viewport_h - thumb_h).max(0.0)
    };
    SortWindow { start, end, max_top, thumb_h, thumb_y }
}

// ---- Trạng thái trong App ----

impl State {
    pub fn current_folder(&self) -> Option<&Folder> {
        self.config.folders.get(self.selected)
    }

    pub fn pending_total(&self) -> usize {
        self.folder_counts.values().sum()
    }

    pub fn pending_for(&self, path: &str) -> usize {
        let key = normalize_path(path).to_lowercase();
        self.folder_counts
            .iter()
            .find(|(k, _)| normalize_path(k).to_lowercase() == key)
            .map_or(0, |(_, &v)| v)
    }

    pub fn set_folder_count(&mut self, path: &str, count: usize) {
        let key = normalize_path(path);
        self.folder_counts.retain(|k, _| !k.eq_ignore_ascii_case(&key));
        self.folder_counts.insert(key, count);
    }

    /// Đảm bảo mỗi luật của thư mục đang chọn có một mã kéo ổn định.
    pub fn sync_rule_ids(&mut self) {
        let want = self.current_folder().map_or(0, |f| f.rules.len());
        if self.rule_ids.len() > want {
            self.rule_ids.truncate(want);
        }
        while self.rule_ids.len() < want {
            self.next_rule_id = self.next_rule_id.wrapping_add(1).max(1);
            self.rule_ids.push(self.next_rule_id);
        }
    }

    pub fn rule_drag_ids(&mut self) -> Vec<u64> {
        self.sync_rule_ids();
        self.rule_ids.clone()
    }

    pub fn rule_id_at(&self, index: usize) -> u64 {
        self.rule_ids.get(index).copied().unwrap_or((index + 1) as u64)
    }

    pub fn icon_for_name(&self, full_path: Option<&str>, name: &str, is_dir: bool) -> Option<&Pic> {
        if let Some(p) = full_path
            && let Some(pic) = self.icons.get(&p.to_lowercase())
        {
            return Some(pic);
        }
        let key = icon_key_for_name(name, is_dir);
        self.icons.get(&key).or_else(|| self.icons.get(ICON_FILE))
    }

    pub fn icon_for_key(&self, key: &str) -> Option<&Pic> {
        self.icons.get(key).or_else(|| self.icons.get(ICON_FILE))
    }

    pub fn checked_count(&self) -> usize {
        self.plan
            .as_ref()
            .map_or(0, |p| p.items.iter().filter(|i| !self.unticked.contains(&i.id)).count())
    }

    /// Danh sách nhóm đích trong kế hoạch hiện tại (Thùng rác đứng cuối các nhóm có luật).
    pub fn groups(&self) -> Vec<GroupSummary> {
        let Some(plan) = &self.plan else { return Vec::new() };
        let mut order: Vec<String> = Vec::new();
        let mut map: HashMap<String, GroupSummary> = HashMap::new();
        for item in &plan.items {
            let entry = map.entry(item.group.clone()).or_insert_with(|| {
                order.push(item.group.clone());
                GroupSummary {
                    group: item.group.clone(),
                    trash: item.trash,
                    total: 0,
                    checked: 0,
                }
            });
            entry.total += 1;
            if !self.unticked.contains(&item.id) {
                entry.checked += 1;
            }
        }
        let mut out: Vec<GroupSummary> = order.into_iter().filter_map(|g| map.remove(&g)).collect();
        out.sort_by(|a, b| a.trash.cmp(&b.trash).then_with(|| a.group.to_lowercase().cmp(&b.group.to_lowercase())));
        out
    }

    /// Danh sách dòng phẳng để ảo hoá khi số file lớn (nhóm đích + file đang mở + "Chưa có luật").
    pub fn visible_rows(&self) -> Vec<SortRow> {
        let Some(plan) = &self.plan else { return Vec::new() };
        let mut rows = Vec::new();
        for g in self.groups() {
            let open = self.expanded.contains(&g.group);
            let name = g.group.clone();
            rows.push(SortRow::Group(g));
            if open {
                for (idx, item) in plan.items.iter().enumerate() {
                    if item.group == name {
                        rows.push(SortRow::File(idx));
                    }
                }
            }
        }
        if !plan.unmatched.is_empty() {
            let open = self.expanded.contains(UNMATCHED_GROUP);
            rows.push(SortRow::UnmatchedHead { count: plan.unmatched.len(), expanded: open });
            if open {
                for name in &plan.unmatched {
                    rows.push(SortRow::UnmatchedFile(name.clone()));
                }
            }
        }
        if !plan.skipped.is_empty() {
            rows.push(SortRow::SkippedNote {
                count: plan.skipped.len(),
                first_reason: plan.skipped[0].reason.clone(),
            });
        }
        let recent = self.recent_runs();
        if !recent.is_empty() {
            rows.push(SortRow::RecentHead);
            for (idx, h) in self.history.iter().enumerate() {
                if h.undo_of.is_none() && h.status == RunStatus::Done && !h.moves.is_empty() {
                    rows.push(SortRow::Recent(idx));
                    if rows.iter().filter(|r| matches!(r, SortRow::Recent(_))).count() >= 5 {
                        break;
                    }
                }
            }
        }
        rows
    }

    /// Lần xếp gần đây (tối đa 5 lần xếp thực, không gồm lần hoàn tác).
    pub fn recent_runs(&self) -> Vec<&HistoryEntry> {
        self.history
            .iter()
            .filter(|h| h.undo_of.is_none() && h.status == RunStatus::Done && !h.moves.is_empty())
            .take(5)
            .collect()
    }

    /// Kết quả thử ngay trong RAM khi đang sửa hoặc tạo luật ở trang Cài đặt → Sắp xếp file.
    pub fn live_preview(&self, now_unix: i64) -> LivePreview {
        let Some(folder) = self.current_folder() else {
            return LivePreview::default();
        };
        let folder_name = folder_label(&folder.path);
        let Some(editor) = &self.editor else {
            return LivePreview { folder_name, ..Default::default() };
        };
        let draft_rule = match editor.to_rule(true) {
            Ok(r) => r,
            Err(err) => {
                return LivePreview {
                    folder_name,
                    error: Some(err),
                    ..Default::default()
                };
            }
        };

        // Nếu đang sửa luật ở vị trí `idx`, giữ nguyên các luật đứng trên để biết file nào thực sự rơi tới luật này.
        let mut rules = Vec::new();
        let target_idx = match editor.index {
            Some(idx) => {
                let before = idx.min(folder.rules.len());
                rules.extend(folder.rules[..before].iter().cloned());
                let at = rules.len();
                rules.push(Rule { on: true, ..draft_rule.clone() });
                at
            }
            None => {
                rules.push(Rule { on: true, ..draft_rule.clone() });
                0
            }
        };

        let probe_folder = Folder { path: folder.path.clone(), watch: folder.watch, rules };
        let simulated = plan(&PlanInput {
            folder: &probe_folder,
            entries: &self.entries,
            existing: &self.existing,
            existing_dirs: &self.existing_dirs,
            home_dir: &self.home_dir,
            now_unix,
        });

        let mut matches = Vec::new();
        for item in &simulated.items {
            if item.rule_index != target_idx {
                continue;
            }
            let dest_name = dest_filename(item);
            let to_display = if item.trash {
                crate::t!("Thùng rác", "Recycle bin").into()
            } else {
                format!("{}\\{dest_name}", item.group)
            };
            matches.push(LiveMatch {
                source: item.source.clone(),
                to_display,
                trash: item.trash,
                renamed: is_renamed(item),
            });
        }

        // Đếm số file khớp riêng luật này nhưng bị luật đứng trên lấy mất trước.
        let shadowed = if target_idx > 0 {
            let solo = Folder {
                path: folder.path.clone(),
                watch: folder.watch,
                rules: vec![Rule { on: true, ..draft_rule }],
            };
            let solo_plan = plan(&PlanInput {
                folder: &solo,
                entries: &self.entries,
                existing: &self.existing,
                existing_dirs: &self.existing_dirs,
                home_dir: &self.home_dir,
                now_unix,
            });
            solo_plan.items.len().saturating_sub(matches.len())
        } else {
            0
        };

        let error = editor.to_rule(false).err();
        LivePreview { folder_name, matches, shadowed, error }
    }

    fn group_ids_for_file(&self, id: &str) -> Vec<String> {
        let Some(plan) = &self.plan else { return vec![id.to_string()] };
        let Some(item) = plan.items.iter().find(|i| i.id == id) else {
            return vec![id.to_string()];
        };
        let lead = item.leader.as_deref().unwrap_or(&item.source);
        plan.items
            .iter()
            .filter(|i| i.source == lead || i.leader.as_deref() == Some(lead))
            .map(|i| i.id.clone())
            .collect()
    }
}

impl App {
    pub(crate) fn sort_event(&mut self, now: Ms, batch: Batch, fx: &mut Vec<Effect>) {
        match batch {
            Batch::Loaded { config, history, interrupted, notices } => {
                self.sort.config = config;
                if self.sort.selected >= self.sort.config.folders.len() {
                    self.sort.selected = 0;
                }
                self.sort.sync_rule_ids();
                self.sort.last = history.first().cloned();
                self.sort.history = history;
                self.sort.interrupted = interrupted;
                self.sort.notices = notices;
                self.sort.busy = false;
                self.sort.progress.clear();
                if self.widgets.wanted.0.contains(&"file_sort")
                    || self.widgets.wanted.1 == Some("file_sort")
                    || self.settings.as_ref().is_some_and(|s| s.tab == settings::Tab::Sort)
                {
                    self.sort_count(fx);
                }
            }
            Batch::Scanned { generation, plan, error } => {
                if generation != self.sort.generation {
                    return;
                }
                self.sort.busy = false;
                self.sort.progress.clear();
                if let Some(p) = &plan {
                    self.sort.set_folder_count(&p.folder, p.items.len());
                }
                let old = std::mem::replace(&mut self.sort.plan, plan);
                // ID của dòng phụ thuộc đích. Đối chiếu cả tên nguồn và FileId để tránh nhận nhầm file mới.
                if let (Some(old), Some(new)) = (&old, &self.sort.plan)
                    && old.folder.eq_ignore_ascii_case(&new.folder)
                    && !self.sort.unticked.is_empty()
                {
                    let omitted: HashSet<_> = old.items.iter()
                        .filter(|i| self.sort.unticked.contains(&i.id))
                        .map(|i| (&i.source, i.file_id))
                        .collect();
                    let groups: HashSet<_> = new.items.iter()
                        .filter(|i| omitted.contains(&(&i.source, i.file_id)))
                        .map(|i| i.leader.as_ref().unwrap_or(&i.source))
                        .collect();
                    self.sort.unticked = new.items.iter()
                        .filter(|i| groups.contains(i.leader.as_ref().unwrap_or(&i.source)))
                        .map(|i| i.id.clone())
                        .collect();
                } else {
                    self.sort.unticked.clear();
                }
                self.sort.error = error;
                self.sort.scroll_top = 0;
            }
            Batch::Meta {
                generation,
                folder,
                entries,
                existing,
                existing_dirs,
                subdirs,
                home_dir,
                icons,
            } => {
                if generation != 0 && generation != self.sort.generation {
                    return;
                }
                if self
                    .sort
                    .current_folder()
                    .is_some_and(|f| normalize_path(&f.path).eq_ignore_ascii_case(&normalize_path(&folder)))
                {
                    self.sort.entries = entries;
                    self.sort.existing = existing;
                    self.sort.existing_dirs = existing_dirs;
                    self.sort.subdirs = subdirs;
                }
                if !home_dir.is_empty() {
                    self.sort.home_dir = home_dir;
                }
                self.sort.icons.extend(icons);
            }
            Batch::Counts(counts) => {
                self.sort.folder_counts = counts;
            }
            Batch::Icons(icons) => {
                self.sort.icons.extend(icons);
            }
            Batch::PickedFolder(Some(path)) => {
                self.sort_do(0, Do::AddFolder(path), fx);
            }
            Batch::PickedFolder(None) => {}
            Batch::PickedDestFolder(Some(path)) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.trash = false;
                    ed.dest = path;
                    ed.turn = ed.turn.wrapping_add(1);
                    ed.error = None;
                }
            }
            Batch::PickedDestFolder(None) => {}
            Batch::ShelfSorted { path, message, entry, history } => {
                if let Some(hist) = history {
                    self.sort.history = hist;
                }
                if let Some(ent) = entry {
                    if !ent.moves.iter().any(|m| m.from.eq_ignore_ascii_case(&path)) {
                        let reason = ent.skipped.first().map_or(crate::t!("File chưa được chuyển", "File not moved"), |s| s.reason.as_str());
                        self.state.pill.show_said(now, reason.to_string(), ERROR_MS);
                        return;
                    }
                    let key = path.to_lowercase();
                    self.shelf.retain(|item| item.path.to_lowercase() != key);
                    fx.push(Effect::ShelfRemove(path));
                    self.sort.last = Some(ent.clone());
                    let dur = self.config.pill.notice_ms();
                    self.state.pill.show_said(now, applied_pill_message(&ent), dur);
                    self.sort.pill_undo = Some((ent.id, now.saturating_add(dur)));
                } else {
                    self.state.pill.show_said(now, message, FEEDBACK_MS);
                }
            }
            Batch::Progress { generation, text } => {
                if generation == self.sort.generation {
                    self.sort.progress = text;
                }
            }
            Batch::Applied { generation, entry, auto, history } => {
                if !auto && generation == self.sort.generation {
                    self.sort.error = None;
                    self.sort.busy = false;
                    self.sort.progress.clear();
                    self.sort.plan = None;
                    self.sort.unticked.clear();
                    self.sort.just_done = Some(entry.clone());
                }
                if entry.undo_of.is_none() {
                    let cur = self.sort.pending_for(&entry.folder);
                    self.sort.set_folder_count(&entry.folder, cur.saturating_sub(entry.moves.len()));
                }
                self.sort.last = Some(entry.clone());
                self.sort.history = history;

                if entry.undo_of.is_none() && !entry.moves.is_empty() {
                    let dur = self.config.pill.notice_ms();
                    self.state.pill.show_said(now, applied_pill_message(&entry), dur);
                    self.sort.pill_undo = Some((entry.id, now.saturating_add(dur)));
                } else if entry.undo_of.is_some() {
                    if !entry.moves.is_empty() {
                        self.state.pill.show_said(
                            now,
                            crate::tf!("Đã hoàn tác {} file", "Undid {} files" | "Undid {} file" if entry.moves.len() == 1, entry.moves.len()),
                            FEEDBACK_MS,
                        );
                    } else if let Some(skip) = entry.skipped.first() {
                        self.state.pill.show_said(now, skip.reason.clone(), ERROR_MS);
                    }
                }
            }
            Batch::Recovered { generation, run_id, entry, history, error } => {
                let current = generation == self.sort.generation;
                if current {
                    self.sort.busy = false;
                    self.sort.progress.clear();
                    self.sort.error = error;
                }
                if let Some(e) = entry {
                    if e.status != RunStatus::Pending {
                        self.sort.interrupted.retain(|r| r.id != run_id);
                    }
                    if current && matches!(e.status, RunStatus::RolledBack | RunStatus::Pending) {
                        self.sort.plan = None;
                        self.sort.unticked.clear();
                        self.sort.just_done = Some(e.clone());
                    } else if current {
                        self.sort.just_done = None;
                    }
                    self.sort.last = Some(e);
                }
                self.sort.history = history;
            }
            Batch::WatchNotice { folder, message } => {
                let key = normalize_path(&folder);
                match message {
                    Some(msg) => {
                        self.sort.notices.insert(key, msg);
                    }
                    None => {
                        self.sort.notices.remove(&key);
                    }
                }
            }
            Batch::Error { generation, message } => {
                if generation == 0 || generation == self.sort.generation {
                    self.sort.busy = false;
                    self.sort.progress.clear();
                    self.sort.error = Some(message);
                }
            }
        }
    }

    pub(crate) fn sort_do(&mut self, mon: MonitorId, d: Do, fx: &mut Vec<Effect>) {
        match d {
            Do::SelectFolder(idx) => {
                if idx < self.sort.config.folders.len() {
                    self.sort.selected = idx;
                    self.sort.plan = None;
                    self.sort.entries.clear();
                    self.sort.subdirs.clear();
                    self.sort.unticked.clear();
                    self.sort.expanded.clear();
                    self.sort.scroll_top = 0;
                    self.sort.file_menu = None;
                    self.sort.just_done = None;
                    self.sort.editor = None;
                    self.sort.rule_ids.clear();
                    self.sort.sync_rule_ids();
                    self.sort.error = None;
                    self.sort_scan(fx);
                }
            }
            Do::Scan => {
                self.sort.just_done = None;
                self.sort.file_menu = None;
                self.sort_scan(fx);
            }
            Do::ToggleFile(id) => {
                let ids = self.sort.group_ids_for_file(&id);
                let untick = !self.sort.unticked.contains(&id);
                for x in ids {
                    if untick {
                        self.sort.unticked.insert(x);
                    } else {
                        self.sort.unticked.remove(&x);
                    }
                }
            }
            Do::ToggleGroup(group) => {
                let ids: Vec<String> = self
                    .sort
                    .plan
                    .as_ref()
                    .map(|p| p.items.iter().filter(|i| i.group == group).map(|i| i.id.clone()).collect())
                    .unwrap_or_default();
                let any_unticked = ids.iter().any(|id| self.sort.unticked.contains(id));
                // File đi chung luôn có cùng đích, không cần dò lại cả kế hoạch cho mỗi file.
                for id in ids {
                    if any_unticked {
                        self.sort.unticked.remove(&id);
                    } else {
                        self.sort.unticked.insert(id);
                    }
                }
            }
            Do::ToggleExpand(group) => {
                if !self.sort.expanded.remove(&group) {
                    self.sort.expanded.insert(group);
                }
            }
            Do::ScrollSteps(steps) => {
                // Dương là cuộn lên, âm là cuộn xuống (giống wheel ở TaskMgr).
                let total = self.sort.visible_rows().len();
                let delta = (-steps).saturating_mul(2);
                let next = (self.sort.scroll_top as isize + delta as isize).max(0) as usize;
                self.sort.scroll_top = next.min(total.saturating_sub(1));
            }
            Do::OpenFileMenu { path, name, unmatched } => {
                self.sort.file_menu = Some(SortFileMenu { path, name, unmatched });
            }
            Do::CloseFileMenu => {
                self.sort.file_menu = None;
            }
            Do::OpenFile(path) => {
                self.sort.file_menu = None;
                fx.push(Effect::OpenFile(path));
            }
            Do::RevealFile(path) => {
                self.sort.file_menu = None;
                fx.push(Effect::RevealFile(path));
            }
            Do::IgnoreFile(name) => {
                self.sort.file_menu = None;
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return;
                }
                if !self.sort.config.ignore.iter().any(|p| p.eq_ignore_ascii_case(trimmed)) {
                    self.sort.config.ignore.push(trimmed.to_string());
                    fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                }
                self.sort_scan(fx);
            }
            Do::CreateRuleFromFile(name) => {
                self.sort.active_condition = 0;
                self.sort.file_menu = None;
                let folder = self.sort.selected;
                self.sort.editor = Some(RuleEditor::from_file(folder, &name));
                self.settings_do(mon, settings::Do::Open(settings::Tab::Sort), fx);
            }
            Do::PickFolder => {
                fx.push(Effect::Sort(Ask::PickFolder));
            }
            Do::PickDestFolder => {
                fx.push(Effect::Sort(Ask::PickDestFolder));
            }
            Do::OpenConfigFile => {
                fx.push(Effect::Sort(Ask::OpenConfig));
            }
            Do::SortShelfFile(path) => {
                self.shelf_menu = None;
                fx.push(Effect::Sort(Ask::SortSingleFile {
                    path,
                    folders: self.sort.config.folders.clone(),
                    ignore: self.sort.config.ignore.clone(),
                }));
            }
            Do::Apply => {
                if self.sort.busy {
                    return;
                }
                let Some(plan) = self.sort.plan.clone() else { return };
                let selected_ids: Vec<String> = plan
                    .items
                    .iter()
                    .filter(|i| !self.sort.unticked.contains(&i.id))
                    .map(|i| i.id.clone())
                    .collect();
                if selected_ids.is_empty() {
                    return;
                }
                self.sort.busy = true;
                self.sort.just_done = None;
                self.sort.file_menu = None;
                self.sort.generation += 1;
                self.sort.error = None;
                self.sort.progress = crate::tf!("Đang chuyển {} file…", "Moving {} files…" | "Moving {} file…" if selected_ids.len() == 1, selected_ids.len());
                fx.push(Effect::Sort(Ask::Apply {
                    generation: self.sort.generation,
                    plan,
                    selected_ids,
                }));
            }
            Do::Undo(run_id) => {
                if self.sort.busy {
                    return;
                }
                self.sort.busy = true;
                self.sort.generation += 1;
                self.sort.error = None;
                self.sort.progress = crate::t!("Đang hoàn tác…", "Undoing…").into();
                fx.push(Effect::Sort(Ask::Undo {
                    generation: self.sort.generation,
                    run_id,
                    only_to: None,
                }));
            }
            Do::UndoFile { run_id, to } => {
                if self.sort.busy {
                    return;
                }
                self.sort.busy = true;
                self.sort.generation += 1;
                self.sort.error = None;
                self.sort.progress = crate::t!("Đang hoàn tác…", "Undoing…").into();
                fx.push(Effect::Sort(Ask::Undo {
                    generation: self.sort.generation,
                    run_id,
                    only_to: Some(to),
                }));
            }
            Do::RecoverUndo(run_id) => {
                if self.sort.busy {
                    return;
                }
                self.sort.busy = true;
                self.sort.generation += 1;
                self.sort.error = None;
                self.sort.progress = crate::t!("Đang trả file về chỗ cũ…", "Restoring files…").into();
                fx.push(Effect::Sort(Ask::Recover {
                    generation: self.sort.generation,
                    run_id,
                    rollback: true,
                }));
            }
            Do::RecoverKeep(run_id) => {
                if self.sort.busy {
                    return;
                }
                self.sort.busy = true;
                self.sort.generation += 1;
                self.sort.error = None;
                fx.push(Effect::Sort(Ask::Recover {
                    generation: self.sort.generation,
                    run_id,
                    rollback: false,
                }));
            }
            Do::AddFolder(path) => {
                let norm = normalize_path(&path);
                if norm.is_empty() {
                    return;
                }
                if let Some(pos) = self
                    .sort
                    .config
                    .folders
                    .iter()
                    .position(|f| f.path.eq_ignore_ascii_case(&norm))
                {
                    self.sort_do(mon, Do::SelectFolder(pos), fx);
                    return;
                }
                self.sort.config.folders.push(Folder {
                    path: norm,
                    watch: false,
                    rules: preset_by_kind(),
                });
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                self.sort_do(mon, Do::SelectFolder(self.sort.config.folders.len() - 1), fx);
            }
            Do::RemoveFolder(idx) => {
                if idx >= self.sort.config.folders.len() {
                    return;
                }
                self.sort.rules_before = None;
                let removed = self.sort.config.folders.remove(idx);
                self.sort.notices.remove(&removed.path);
                self.sort.folder_counts.retain(|k, _| !k.eq_ignore_ascii_case(&removed.path));
                self.sort.config.broken.retain_mut(|b| match b.folder {
                    Some(f) if f == idx => false,
                    Some(f) if f > idx => {
                        b.folder = Some(f - 1);
                        true
                    }
                    _ => true,
                });
                if self.sort.selected >= self.sort.config.folders.len() {
                    self.sort.selected = self.sort.config.folders.len().saturating_sub(1);
                }
                self.sort.plan = None;
                self.sort.entries.clear();
                self.sort.unticked.clear();
                self.sort.editor = None;
                self.sort.rule_ids.clear();
                self.sort.sync_rule_ids();
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
            }
            Do::SetWatch(idx, on) => {
                let Some(f) = self.sort.config.folders.get_mut(idx) else { return };
                f.watch = on;
                if !on {
                    self.sort.notices.remove(&f.path);
                }
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
            }
            Do::AddRule { folder, rule } => {
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                f.rules.insert(0, rule);
                if folder == self.sort.selected {
                    self.sort.next_rule_id = self.sort.next_rule_id.wrapping_add(1).max(1);
                    self.sort.rule_ids.insert(0, self.sort.next_rule_id);
                    self.sort.sync_rule_ids();
                }
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if folder == self.sort.selected && self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::UpdateRule { folder, index, rule } => {
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                let Some(slot) = f.rules.get_mut(index) else { return };
                *slot = rule;
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if folder == self.sort.selected && self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::RemoveRule { folder, index } => {
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                if index >= f.rules.len() {
                    return;
                }
                self.sort.rules_before = Some((folder, f.rules.clone()));
                f.rules.remove(index);
                if folder == self.sort.selected {
                    if index < self.sort.rule_ids.len() {
                        self.sort.rule_ids.remove(index);
                    }
                    self.sort.sync_rule_ids();
                    if self.sort.editor.as_ref().is_some_and(|e| e.folder == folder && e.index == Some(index)) {
                        self.sort.editor = None;
                    }
                }
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if folder == self.sort.selected && self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::MoveRule { folder, from, to } => {
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                if from >= f.rules.len() || to >= f.rules.len() || from == to {
                    return;
                }
                let rule = f.rules.remove(from);
                f.rules.insert(to, rule);
                if folder == self.sort.selected && from < self.sort.rule_ids.len() && to < self.sort.rule_ids.len() {
                    let rid = self.sort.rule_ids.remove(from);
                    self.sort.rule_ids.insert(to, rid);
                }
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if folder == self.sort.selected && self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::RuleSort { folder, id, step } => self.sort_rule_drag(folder, id, step, fx),
            Do::DragRule(id, step) => self.sort_rule_drag(self.sort.selected, id, step, fx),
            Do::FocusCondition(index) => self.sort.active_condition = index,
            Do::TypeCondition(value) => self.sort_do(mon, Do::EditorCondValue(self.sort.active_condition, value), fx),
            Do::ToggleRule { folder, index } => {
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                let Some(rule) = f.rules.get_mut(index) else { return };
                rule.on = !rule.on;
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if folder == self.sort.selected && self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::ApplyPreset { folder, preset } => self.replace_rules(folder, preset_rules(preset), fx),
            Do::ResetRules(folder) => self.replace_rules(folder, vec![], fx),
            Do::RestoreRules => {
                if let Some((folder, rules)) = self.sort.rules_before.take() {
                    self.replace_rules(folder, rules, fx);
                    self.sort.rules_before = None;
                }
            }
            Do::SetIgnore(ignore) => {
                self.sort.config.ignore = ignore;
                fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                if self.sort.plan.is_some() {
                    self.sort_scan(fx);
                }
            }
            Do::EditRule { folder, index } => {
                self.sort.active_condition = 0;
                let Some(f) = self.sort.config.folders.get(folder) else { return };
                self.sort.editor = match index {
                    Some(i) => f.rules.get(i).map(|r| RuleEditor::from_rule(folder, i, r)),
                    None => Some(RuleEditor::new_blank(folder)),
                };
            }
            Do::CloseEditor => {
                self.sort.editor = None;
            }
            Do::EditorName(name) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.name = name;
                    ed.error = None;
                }
            }
            Do::EditorAny(any) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.any = any;
                }
            }
            Do::EditorAddCond => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.conds.push(CondDraft::new_default());
                    self.sort.active_condition = ed.conds.len() - 1;
                    ed.turn = ed.turn.wrapping_add(1);
                }
            }
            Do::EditorRemoveCond(idx) => {
                if let Some(ed) = &mut self.sort.editor
                    && idx < ed.conds.len()
                {
                    ed.conds.remove(idx);
                    self.sort.active_condition = 0;
                    ed.turn = ed.turn.wrapping_add(1);
                }
            }
            Do::EditorCondField(idx, field) => {
                if let Some(ed) = &mut self.sort.editor
                    && let Some(c) = ed.conds.get_mut(idx)
                    && c.field != field
                {
                    c.field = field;
                    self.sort.active_condition = idx;
                    c.op = field.default_op();
                    c.value.clear();
                    c.kinds = if field == CondField::Kind { vec![Kind::Document] } else { vec![] };
                    ed.turn = ed.turn.wrapping_add(1);
                    ed.error = None;
                    ed.suggest_folder();
                }
            }
            Do::EditorCondOp(idx, op) => {
                if let Some(ed) = &mut self.sort.editor
                    && let Some(c) = ed.conds.get_mut(idx)
                {
                    c.op = op;
                    ed.error = None;
                }
            }
            Do::EditorCondValue(idx, val) => {
                if let Some(ed) = &mut self.sort.editor
                    && let Some(c) = ed.conds.get_mut(idx)
                {
                    c.value = val;
                    ed.error = None;
                }
            }
            Do::EditorCondToggleKind(idx, kind) => {
                if let Some(ed) = &mut self.sort.editor
                    && let Some(c) = ed.conds.get_mut(idx)
                {
                    if let Some(pos) = c.kinds.iter().position(|&k| k == kind) {
                        if c.kinds.len() > 1 {
                            c.kinds.remove(pos);
                        }
                    } else {
                        c.kinds.push(kind);
                    }
                    ed.error = None;
                    ed.suggest_folder();
                }
            }
            Do::EditorDestTrash(trash) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.trash = trash;
                    ed.error = None;
                }
            }
            Do::EditorDestText(dest) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.trash = false;
                    ed.dest = dest;
                    ed.error = None;
                }
            }
            Do::EditorInsertToken(token) => {
                if let Some(ed) = &mut self.sort.editor {
                    ed.trash = false;
                    ed.dest.push_str(token);
                    ed.turn = ed.turn.wrapping_add(1);
                    ed.error = None;
                }
            }
            Do::EditorSave => {
                let Some(ed) = self.sort.editor.clone() else { return };
                match ed.to_rule(false) {
                    Ok(rule) => {
                        self.sort.editor = None;
                        match ed.index {
                            Some(index) => self.sort_do(mon, Do::UpdateRule { folder: ed.folder, index, rule }, fx),
                            None => self.sort_do(mon, Do::AddRule { folder: ed.folder, rule }, fx),
                        }
                    }
                    Err(err) => {
                        if let Some(cur) = &mut self.sort.editor {
                            cur.error = Some(err);
                        }
                    }
                }
            }
            Do::IgnoreDraft(val) => {
                self.sort.ignore_draft = val;
            }
            Do::AddIgnore => {
                let pat = self.sort.ignore_draft.trim().to_string();
                if pat.is_empty() {
                    return;
                }
                self.sort.ignore_draft.clear();
                self.sort.ignore_turn = self.sort.ignore_turn.wrapping_add(1);
                if !self.sort.config.ignore.iter().any(|x| x.eq_ignore_ascii_case(&pat)) {
                    self.sort.config.ignore.push(pat);
                    fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                    if self.sort.plan.is_some() {
                        self.sort_scan(fx);
                    }
                }
            }
            Do::RemoveIgnore(pat) => {
                let before = self.sort.config.ignore.len();
                self.sort.config.ignore.retain(|x| !x.eq_ignore_ascii_case(&pat));
                if self.sort.config.ignore.len() != before {
                    fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                    if self.sort.plan.is_some() {
                        self.sort_scan(fx);
                    }
                }
            }
        }
    }

    fn replace_rules(&mut self, folder: usize, rules: Vec<Rule>, fx: &mut Vec<Effect>) {
        let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
        self.sort.rules_before = Some((folder, std::mem::replace(&mut f.rules, rules)));
        if folder == self.sort.selected {
            self.sort.editor = None;
            self.sort.rule_ids.clear();
            self.sort.sync_rule_ids();
        }
        fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
        if folder == self.sort.selected && self.sort.plan.is_some() {
            self.sort_scan(fx);
        }
    }

    fn sort_rule_drag(&mut self, folder: usize, carried: u64, step: Sorted, fx: &mut Vec<Effect>) {
        if folder != self.sort.selected {
            return;
        }
        self.sort.sync_rule_ids();
        if step == Sorted::Start {
            if self.sort.rule_ids.contains(&carried)
                && let Some(f) = self.sort.config.folders.get(folder)
            {
                self.sort.rule_sorting = Some(RuleSorting {
                    folder,
                    drag_id: carried,
                    before_rules: f.rules.clone(),
                    before_ids: self.sort.rule_ids.clone(),
                });
            }
            return;
        }
        let Some(sorting) = &self.sort.rule_sorting else { return };
        if sorting.folder != folder || sorting.drag_id != carried {
            return;
        }
        match step {
            Sorted::Start | Sorted::Over(_) | Sorted::Away => {}
            Sorted::Near(slot, after) => {
                let Some(from) = self.sort.rule_ids.iter().position(|&x| x == carried) else {
                    return;
                };
                let Some(f) = self.sort.config.folders.get_mut(folder) else { return };
                if from >= f.rules.len() {
                    return;
                }
                let rule = f.rules.remove(from);
                let rid = self.sort.rule_ids.remove(from);
                let at = self
                    .sort
                    .rule_ids
                    .iter()
                    .position(|&x| x == slot)
                    .map_or(f.rules.len(), |i| i + usize::from(after));
                let at = at.min(f.rules.len());
                f.rules.insert(at, rule);
                self.sort.rule_ids.insert(at, rid);
            }
            Sorted::Cancel => {
                if let Some(s) = self.sort.rule_sorting.take()
                    && let Some(f) = self.sort.config.folders.get_mut(folder)
                {
                    f.rules = s.before_rules;
                    self.sort.rule_ids = s.before_ids;
                }
            }
            Sorted::Drop => {
                if let Some(s) = self.sort.rule_sorting.take() {
                    let changed = self
                        .sort
                        .config
                        .folders
                        .get(folder)
                        .is_some_and(|f| f.rules != s.before_rules);
                    if changed {
                        if let Some(ed) = &mut self.sort.editor
                            && let Some(index) = ed.index
                            && let Some(id) = s.before_ids.get(index)
                        {
                            ed.index = self.sort.rule_ids.iter().position(|v|v == id);
                        }
                        fx.push(Effect::Sort(Ask::SaveConfig(self.sort.config.clone())));
                        if self.sort.plan.is_some() {
                            self.sort_scan(fx);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn sort_scan(&mut self, fx: &mut Vec<Effect>) {
        let Some(folder) = self.sort.config.folders.get(self.sort.selected).cloned() else {
            return;
        };
        self.sort.busy = true;
        self.sort.generation += 1;
        self.sort.error = None;
        self.sort.progress.clear();
        fx.push(Effect::Sort(Ask::Scan {
            generation: self.sort.generation,
            folder,
            ignore: self.sort.config.ignore.clone(),
        }));
    }

    pub(crate) fn sort_count(&self, fx: &mut Vec<Effect>) {
        if self.sort.config.folders.is_empty() {
            return;
        }
        fx.push(Effect::Sort(Ask::CountFolders {
            folders: self.sort.config.folders.clone(),
            ignore: self.sort.config.ignore.clone(),
        }));
    }

    pub(crate) fn sort_after(&mut self) {
        if self.sort.pill_undo.as_ref().is_some_and(|(_, end)| self.now >= *end) {
            self.sort.pill_undo = None;
        }
    }

    pub(crate) fn sort_pill_click(&mut self, now: Ms, fx: &mut Vec<Effect>) -> bool {
        if self.open.as_ref().is_some_and(|o| matches!(o.place, crate::msg::Place::Panel(_))) {
            return false;
        }
        let Some((id, until)) = self.sort.pill_undo.clone() else {
            return false;
        };
        if now >= until || !matches!(&self.pill, Pill::Said(s) if s.starts_with("Đã xếp ") || s.starts_with("Sorted ")) {
            return false;
        }
        self.sort.pill_undo = None;
        self.state.pill.clear_said();
        self.sort_do(0, Do::Undo(id), fx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msg::{Action, Event, Msg};

    const DAY: i64 = 86_400;
    const NOW: i64 = 1_798_243_200; // 2026-12-26 00:00:00 UTC

    fn entry(name: &str) -> Entry {
        Entry {
            name: name.into(),
            size: 1024,
            created: NOW - DAY,
            modified: NOW - DAY,
            date: (2026, 12, 25),
            ..Default::default()
        }
    }

    fn folder(rules: Vec<Rule>) -> Folder {
        Folder { path: r"C:\Users\demo\Downloads".into(), watch: false, rules }
    }

    #[test]
    fn conditions_and_or_any_not_empty_and_vietnamese_bare() {
        let rules = vec![
            Rule {
                name: "Đang tắt".into(),
                on: false,
                any: false,
                when: vec![],
                to: To::Folder("Tắt".into()),
            },
            Rule {
                name: "Hoá đơn PDF".into(),
                on: true,
                any: false,
                when: vec![
                    Cond::Name(Match::Has, vec!["hóa đơn".into(), "invoice".into()]),
                    Cond::Kind(vec![Kind::Document]),
                    Cond::Not(Box::new(Cond::Name(Match::Starts, vec!["nháp".into()]))),
                ],
                to: To::Folder("Kế toán".into()),
            },
            Rule {
                name: "Tên chính xác".into(),
                on: true,
                any: false,
                when: vec![Cond::Name(Match::Is, vec!["Đọc.txt".into()])],
                to: To::Folder("Chính xác".into()),
            },
            Rule {
                name: "Ảnh hoặc lớn".into(),
                on: true,
                any: true,
                when: vec![Cond::Kind(vec![Kind::Image]), Cond::Larger(10_000)],
                to: To::Folder("Lớn hoặc ảnh".into()),
            },
            Rule {
                name: "Còn lại".into(),
                on: true,
                any: false,
                when: vec![],
                to: To::Folder("Khác".into()),
            },
        ];

        // Bỏ dấu và chữ hoa/thường cho Has, cả dựng sẵn và tổ hợp (NFD).
        let mut e1 = entry("HOA DON thang 12.pdf");
        assert_eq!(explain(&rules, &e1, NOW).matched, Some(1));
        e1.name = "Ho\u{0301}a Đo\u{031b}n 2026.pdf".into();
        assert_eq!(explain(&rules, &e1, NOW).matched, Some(1));

        // Phủ định Not: bắt đầu bằng "nháp" thì luật 1 không nhận, rơi xuống "Còn lại".
        let e_draft = entry("Nháp hóa đơn.pdf");
        assert_eq!(explain(&rules, &e_draft, NOW).matched, Some(4));

        // Is phải khớp nguyên văn có dấu và hoa/thường.
        assert_eq!(explain(&rules, &entry("Đọc.txt"), NOW).matched, Some(2));
        assert_eq!(explain(&rules, &entry("doc.txt"), NOW).matched, Some(4));
        assert_eq!(explain(&rules, &entry("đọc.txt"), NOW).matched, Some(4));

        // any = true: file thường nhưng lớn hơn 10_000 byte vẫn khớp luật 3.
        let mut big = entry("du-lieu.bin");
        big.size = 20_000;
        assert_eq!(explain(&rules, &big, NOW).matched, Some(3));
    }

    #[test]
    fn age_uses_later_of_created_and_modified() {
        let rules = vec![
            Rule {
                name: "Cũ".into(),
                on: true,
                any: false,
                when: vec![Cond::Older(30)],
                to: To::Folder("Cũ".into()),
            },
            Rule {
                name: "Mới".into(),
                on: true,
                any: false,
                when: vec![Cond::Newer(7)],
                to: To::Folder("Mới".into()),
            },
        ];

        // File tải về mang giờ sửa từ 2 năm trước nhưng mới tới thư mục hôm qua -> tuổi là 1 ngày.
        let downloaded = Entry {
            name: "old-content.pdf".into(),
            size: 100,
            created: NOW - DAY,
            modified: NOW - 700 * DAY,
            date: (2026, 12, 25),
            ..Default::default()
        };
        assert_eq!(explain(&rules, &downloaded, NOW).matched, Some(1));

        // File tạo 60 ngày trước, sửa 45 ngày trước -> tuổi là 45 ngày (>= 30).
        let aged = Entry {
            name: "aged.pdf".into(),
            size: 100,
            created: NOW - 60 * DAY,
            modified: NOW - 45 * DAY,
            date: (2026, 11, 10),
            ..Default::default()
        };
        assert_eq!(explain(&rules, &aged, NOW).matched, Some(0));

        // File tạo 60 ngày trước nhưng mới sửa 2 ngày trước -> tuổi là 2 ngày.
        let edited = Entry {
            name: "edited.pdf".into(),
            size: 100,
            created: NOW - 60 * DAY,
            modified: NOW - 2 * DAY,
            date: (2026, 12, 24),
            ..Default::default()
        };
        assert_eq!(explain(&rules, &edited, NOW).matched, Some(1));
    }

    #[test]
    fn from_matches_domain_and_subdomains_only() {
        let rules = vec![Rule {
            name: "GitHub".into(),
            on: true,
            any: false,
            when: vec![Cond::From(vec!["github.com".into()])],
            to: To::Folder("GitHub".into()),
        }];
        for ok in [
            "https://github.com/a/b.zip",
            "https://objects.github.com:443/x?y=1",
            "blob:https://release-assets.github.com/123",
        ] {
            let mut e = entry("a.zip");
            e.from = vec![ok.into()];
            assert_eq!(explain(&rules, &e, NOW).matched, Some(0), "{ok}");
        }
        for bad in [
            "https://notgithub.com/a.zip",
            "https://evil.com/github.com",
            "https://github.com@evil.com/a.zip",
            "",
        ] {
            let mut e = entry("a.zip");
            e.from = vec![bad.into()];
            assert_eq!(explain(&rules, &e, NOW).matched, None, "{bad}");
        }
    }

    #[test]
    fn destination_placeholders_validation_and_outside_home_check() {
        for bad in [
            "",
            ".",
            "..",
            "a/../b",
            "CON",
            "con.txt",
            "LPT1",
            "aux.log",
            "a<b",
            "a|b",
            "a?",
            "a*",
            "a.",
            "a ",
            "C:rel",
            r"\\server\share",
        ] {
            assert!(validate_dest_template(bad).is_err(), "{bad:?}");
        }
        for good in ["Tài liệu", "Ảnh/{year}/{month}", "{year}-{month}-{day}", r"D:\Kho\{year}", r"~\Pictures"] {
            assert!(validate_dest_template(good).is_ok(), "{good:?}");
        }

        let rules = vec![
            Rule {
                name: "Theo ngày".into(),
                on: true,
                any: false,
                when: vec![Cond::Kind(vec![Kind::Image])],
                to: To::Folder("{year}/{month}-{day}".into()),
            },
            Rule {
                name: "Ổ ngoài".into(),
                on: true,
                any: false,
                when: vec![Cond::Kind(vec![Kind::Video])],
                to: To::Folder(r"D:\KhoVideo\{year}".into()),
            },
        ];
        let f = folder(rules);
        let entries = vec![entry("anh.jpg"), entry("phim.mp4")];
        let existing = HashMap::new();
        let existing_dirs = HashSet::new();
        let p = plan(&PlanInput {
            folder: &f,
            entries: &entries,
            existing: &existing,
            existing_dirs: &existing_dirs,
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].to, r"C:\Users\demo\Downloads\2026\12-25\anh.jpg");
        assert_eq!(p.skipped.len(), 1);
        assert_eq!(p.skipped[0].name, "phim.mp4");

        // Khi D:\KhoVideo đã tồn tại thì phim.mp4 được lập kế hoạch.
        let mut dirs = HashSet::new();
        dirs.insert(r"d:\khovideo".into());
        let p2 = plan(&PlanInput {
            folder: &f,
            entries: &entries,
            existing: &existing,
            existing_dirs: &dirs,
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        assert_eq!(p2.items.len(), 2);
        assert_eq!(p2.items[1].to, r"D:\KhoVideo\2026\phim.mp4");
    }

    #[test]
    fn collisions_and_together_groups_share_number() {
        let f = folder(preset_by_kind());
        let entries = vec![
            entry("bao-cao.pdf"),
            entry("IMG_2041.JPG"),
            entry("IMG_2041.MOV"),
            entry("DSC_1000.jpg"),
            entry("DSC_1000.NEF"),
            entry("phim.mkv"),
            entry("phim.vi.srt"),
            entry("nen.rar"),
            entry("nen.r00"),
            entry("trang.html"),
            Entry { name: "trang_files".into(), is_dir: true, ..entry("trang_files") },
            entry("Demo.jpg"),
            entry("Demo.mov"),
            entry("la.xyz"),
        ];
        let mut existing: HashMap<String, HashSet<String>> = HashMap::new();
        existing.insert(
            r"c:\users\demo\downloads\documents".into(),
            ["BAO-CAO.PDF".to_lowercase()].into_iter().collect(),
        );
        existing.insert(
            r"c:\users\demo\downloads\images".into(),
            ["img_2041.mov".into()].into_iter().collect(),
        );
        let p = plan(&PlanInput {
            folder: &f,
            entries: &entries,
            existing: &existing,
            existing_dirs: &HashSet::new(),
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        let dest = |name: &str| p.items.iter().find(|i| i.source == name).map(|i| i.to.as_str());
        assert_eq!(dest("bao-cao.pdf"), Some(r"C:\Users\demo\Downloads\Documents\bao-cao 2.pdf"));
        // IMG_2041.MOV trùng ở đích -> cả JPG và MOV cùng nhận số 2 và cùng vào Images.
        assert_eq!(dest("IMG_2041.JPG"), Some(r"C:\Users\demo\Downloads\Images\IMG_2041 2.JPG"));
        assert_eq!(dest("IMG_2041.MOV"), Some(r"C:\Users\demo\Downloads\Images\IMG_2041 2.MOV"));
        // RAW đi theo JPEG vào Images.
        assert_eq!(dest("DSC_1000.NEF"), Some(r"C:\Users\demo\Downloads\Images\DSC_1000.NEF"));
        // Phụ đề đi theo phim vào Video.
        assert_eq!(dest("phim.vi.srt"), Some(r"C:\Users\demo\Downloads\Video\phim.vi.srt"));
        // .r00 đi theo .rar vào Archives.
        assert_eq!(dest("nen.r00"), Some(r"C:\Users\demo\Downloads\Archives\nen.r00"));
        // Demo.mov không phải tên máy ảnh -> đi theo luật Video, KHÔNG đi theo Demo.jpg.
        assert_eq!(dest("Demo.jpg"), Some(r"C:\Users\demo\Downloads\Images\Demo.jpg"));
        assert_eq!(dest("Demo.mov"), Some(r"C:\Users\demo\Downloads\Video\Demo.mov"));
        // trang.html thuộc Code (không nằm trong preset_by_kind) -> ở yên cùng trang_files.
        assert!(p.unmatched.contains(&"la.xyz".to_string()));
        assert!(p.unmatched.contains(&"trang.html".to_string()));
        assert!(p.unmatched.contains(&"trang_files".to_string()));
    }

    #[test]
    fn saved_web_page_and_split_001_move_together_when_leader_matches() {
        let mut rules = preset_by_kind();
        rules.push(Rule {
            name: "Trang web".into(),
            on: true,
            any: false,
            when: vec![Cond::Name(Match::Ends, vec![".html".into()])],
            to: To::Folder("Web".into()),
        });
        let f = folder(rules);
        let entries = vec![
            entry("bai-viet.html"),
            Entry { name: "bai-viet_files".into(), is_dir: true, ..entry("bai-viet_files") },
            entry("backup.7z"),
            entry("backup.001"),
            entry("data.zip"),
            entry("data.z01"),
        ];
        let p = plan(&PlanInput {
            folder: &f,
            entries: &entries,
            existing: &HashMap::new(),
            existing_dirs: &HashSet::new(),
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        let dest = |name: &str| p.items.iter().find(|i| i.source == name).map(|i| i.to.as_str());
        assert_eq!(dest("bai-viet.html"), Some(r"C:\Users\demo\Downloads\Web\bai-viet.html"));
        assert_eq!(dest("bai-viet_files"), Some(r"C:\Users\demo\Downloads\Web\bai-viet_files"));
        assert_eq!(dest("backup.001"), Some(r"C:\Users\demo\Downloads\Archives\backup.001"));
        assert_eq!(dest("data.z01"), Some(r"C:\Users\demo\Downloads\Archives\data.z01"));
    }

    #[test]
    fn presets_and_explain_report_missed_reasons() {
        let by_kind = preset_by_kind();
        assert_eq!(by_kind.len(), 6);
        let by_month = preset_by_month();
        assert_eq!(by_month.len(), 1);
        assert_eq!(by_month[0].to, To::Folder("{year}-{month}".into()));

        let ex = explain(&by_kind, &entry("nhac.mp3"), NOW);
        assert_eq!(ex.matched, Some(3));
        assert_eq!(ex.rule_name.as_deref(), Some("Nhạc"));
        assert_eq!(ex.missed.len(), 3);
        assert!(ex.missed.iter().all(|m| !m.reason.is_empty()));
    }

    #[test]
    fn toml_roundtrip_and_broken_rule_kept_disabled() {
        let cfg = SortConfig {
            ignore: vec!["*.bak".into(), "bi-mat-?.txt".into()],
            folders: vec![Folder {
                path: r"C:\Users\demo\Downloads".into(),
                watch: true,
                rules: vec![
                    Rule {
                        name: "Hóa đơn cũ".into(),
                        on: true,
                        any: false,
                        when: vec![
                            Cond::Kind(vec![Kind::Document]),
                            Cond::Name(Match::Has, vec!["hóa đơn".into()]),
                            Cond::Older(30),
                            Cond::Larger(1024),
                            Cond::From(vec!["github.com".into()]),
                            Cond::Not(Box::new(Cond::Name(Match::Starts, vec!["nháp".into()]))),
                        ],
                        to: To::Folder("Kế toán\\{year}".into()),
                    },
                    Rule {
                        name: "Bỏ rác".into(),
                        on: false,
                        any: true,
                        when: vec![Cond::Smaller(10), Cond::Newer(1)],
                        to: To::Trash,
                    },
                ],
            }],
            broken: vec![],
        };
        let text = format_toml(&cfg);
        assert!(text.starts_with("# "));
        let back = parse_toml(&text);
        assert_eq!(back, cfg);

        // Chèn một luật viết sai: các luật khác vẫn đọc, luật sai bị tắt và giữ nguyên chữ.
        let with_broken = format!(
            "{text}\n[[folder.rule]]\nname = \"Luật hỏng\"\ntype = [\"no_such_type\"]\nto = \"../thoat\"\n"
        );
        let parsed = parse_toml(&with_broken);
        assert_eq!(parsed.folders.len(), 1);
        assert_eq!(parsed.folders[0].rules.len(), 2);
        assert_eq!(parsed.broken.len(), 1);
        assert_eq!(parsed.broken[0].folder, Some(0));
        assert!(parsed.broken[0].raw.contains("no_such_type"));
        // Lưu lại không làm mất chữ của luật hỏng.
        let saved = format_toml(&parsed);
        assert!(saved.contains("no_such_type"));
    }

    #[test]
    fn v38_late_results_keep_new_scan() {
        let mut app = App::new(Default::default(), Default::default());
        app.sort.config.folders = vec![folder(vec![]), folder(vec![])];
        app.sort.config.folders[1].path = r"D:\B".into();
        app.on(1, Msg::Do(0, Action::Sort(Do::SelectFolder(1))));
        let rec = HistoryEntry {
            id: "run".into(), folder: app.sort.config.folders[0].path.clone(),
            at: NOW, auto: false, undo_of: None, status: RunStatus::Done,
            moves: vec![MoveRecord {
                from: "a".into(), to: "b".into(), trash: false, trashed: String::new(),
                is_dir: false, size: 1, modified: NOW,
                file_id: FileId { volume: 1, index: 1 }, undone: false,
            }],
            created_dirs: vec![], skipped: vec![],
        };
        app.sort.interrupted.push(rec.clone());
        app.on(2, Msg::Event(Event::Sort(Batch::Recovered {
            generation: 0, run_id: rec.id.clone(), entry: Some(rec.clone()),
            history: vec![rec.clone()], error: None,
        })));
        let recovered = app.sort.interrupted.is_empty() && app.sort.history.len() == 1;
        app.sort.history.clear();
        app.on(3, Msg::Event(Event::Sort(Batch::Applied {
            generation: 0, entry: rec.clone(), auto: false, history: vec![rec],
        })));
        assert!(app.sort.busy && app.sort.just_done.is_none());
        assert!(recovered && app.sort.history.len() == 1 && app.sort.pill_undo.is_some());
    }

    #[test]
    fn v38_ignore_preserves_only_same_files() {
        let mut app = App::new(Default::default(), Default::default());
        let f = folder(preset_by_kind());
        app.sort.config.folders.push(f.clone());
        let mut p = plan(&PlanInput {
            folder: &f, entries: &[entry("a.pdf"), entry("b.pdf"), entry("c.pdf")],
            existing: &HashMap::new(), existing_dirs: &HashSet::new(), home_dir: "", now_unix: NOW,
        });
        app.sort.plan = Some(p.clone());
        for i in &p.items {
            app.on(1, Msg::Do(0, Action::Sort(Do::ToggleFile(i.id.clone()))));
        }
        app.on(2, Msg::Do(0, Action::Sort(Do::IgnoreFile("b.pdf".into()))));
        p.items.retain(|i| i.source != "b.pdf");
        p.items[1].file_id.index += 1;
        let kept = p.items[0].id.clone();
        app.on(3, Msg::Event(Event::Sort(Batch::Scanned {
            generation: app.sort.generation, plan: Some(p), error: None,
        })));
        assert_eq!(app.sort.unticked, HashSet::from([kept]));
    }

    #[test]
    fn app_sort_lifecycle_untick_together_and_pill_undo() {
        let mut app = App::new(Default::default(), Default::default());
        let cfg = SortConfig {
            ignore: vec![],
            folders: vec![folder(preset_by_kind())],
            broken: vec![],
        };
        app.on(
            100,
            Msg::Event(Event::Sort(Batch::Loaded {
                config: cfg,
                history: vec![],
                interrupted: vec![],
                notices: HashMap::new(),
            })),
        );

        let fx = app.on(110, Msg::Do(0, Action::Sort(Do::Scan)));
        assert!(matches!(fx.first(), Some(Effect::Sort(Ask::Scan { generation: 1, .. }))));

        let entries = vec![entry("IMG_2041.JPG"), entry("IMG_2041.MOV"), entry("doc.pdf")];
        let p = plan(&PlanInput {
            folder: &app.sort.config.folders[0],
            entries: &entries,
            existing: &HashMap::new(),
            existing_dirs: &HashSet::new(),
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        let jpg_id = p.items.iter().find(|i| i.source == "IMG_2041.JPG").unwrap().id.clone();
        let mov_id = p.items.iter().find(|i| i.source == "IMG_2041.MOV").unwrap().id.clone();
        let pdf_id = p.items.iter().find(|i| i.source == "doc.pdf").unwrap().id.clone();
        app.on(120, Msg::Event(Event::Sort(Batch::Scanned { generation: 1, plan: Some(p), error: None })));

        // Bỏ tick một file trong nhóm đi chung sẽ bỏ tick cả nhóm.
        app.on(130, Msg::Do(0, Action::Sort(Do::ToggleFile(jpg_id.clone()))));
        assert!(app.sort.unticked.contains(&jpg_id));
        assert!(app.sort.unticked.contains(&mov_id));
        assert!(!app.sort.unticked.contains(&pdf_id));

        // Bấm Xếp chỉ gửi file còn được tick.
        let fx = app.on(140, Msg::Do(0, Action::Sort(Do::Apply)));
        assert!(fx.iter().any(|e| matches!(
            e,
            Effect::Sort(Ask::Apply { selected_ids, .. }) if selected_ids == &vec![pdf_id.clone()]
        )));

        // Hoàn tất lần xếp thủ công trước đó (generation 2), rồi nhận tin tự động xếp 3 file.
        let manual_rec = HistoryEntry {
            id: "run-0".into(),
            folder: r"C:\Users\demo\Downloads".into(),
            at: NOW,
            auto: false,
            undo_of: None,
            status: RunStatus::Done,
            moves: vec![],
            created_dirs: vec![],
            skipped: vec![],
        };
        app.on(
            180,
            Msg::Event(Event::Sort(Batch::Applied {
                generation: 2,
                entry: manual_rec,
                auto: false,
                history: vec![],
            })),
        );

        // Khi tự động xếp xong 3 file, pill hiện "Đã xếp 3 file · Hoàn tác" và bấm pill thì Hoàn tác.
        let entry_rec = HistoryEntry {
            id: "run-1".into(),
            folder: r"C:\Users\demo\Downloads".into(),
            at: NOW,
            auto: true,
            undo_of: None,
            status: RunStatus::Done,
            moves: vec![
                MoveRecord {
                    from: "a".into(),
                    to: "b".into(),
                    trash: false,
                    trashed: String::new(),
                    is_dir: false,
                    size: 1,
                    modified: NOW,
                    file_id: FileId { volume: 1, index: 1 },
                    undone: false,
                };
                3
            ],
            created_dirs: vec![],
            skipped: vec![],
        };
        app.on(
            200,
            Msg::Event(Event::Sort(Batch::Applied {
                generation: 0,
                entry: entry_rec.clone(),
                auto: true,
                history: vec![entry_rec],
            })),
        );
        assert!(matches!(&app.pill, Pill::Said(s) if s.contains("Đã xếp 3 file") && s.contains("Hoàn tác")));
        let fx = app.on(250, Msg::Do(0, Action::PillClick));
        assert!(fx.iter().any(|e| matches!(
            e,
            Effect::Sort(Ask::Undo { run_id, only_to: None, .. }) if run_id == "run-1"
        )));

        // Thêm thư mục mới bắt đầu bằng bộ luật "Theo loại", đổi thứ tự và bật/tắt luật.
        let fx = app.on(300, Msg::Do(0, Action::Sort(Do::AddFolder(r"D:\DuAnTam".into()))));
        assert_eq!(app.sort.config.folders.len(), 2);
        assert_eq!(app.sort.config.folders[1].rules, preset_by_kind());
        assert!(fx.iter().any(|e| matches!(e, Effect::Sort(Ask::SaveConfig(_)))));

        app.on(310, Msg::Do(0, Action::Sort(Do::MoveRule { folder: 1, from: 0, to: 2 })));
        assert_eq!(app.sort.config.folders[1].rules[2].name, "Tài liệu");
        app.on(320, Msg::Do(0, Action::Sort(Do::ToggleRule { folder: 1, index: 2 })));
        assert!(!app.sort.config.folders[1].rules[2].on);
        app.on(330, Msg::Do(0, Action::Sort(Do::SetWatch(1, true))));
        assert!(app.sort.config.folders[1].watch);
        app.on(340, Msg::Do(0, Action::Sort(Do::RemoveFolder(1))));
        assert_eq!(app.sort.config.folders.len(), 1);
    }

    #[test]
    fn glob_handles_unicode_stars_and_question_marks() {
        assert!(glob_match("*.tmp", "báo cáo.TMP"));
        assert!(glob_match("ảnh-?.png", "Ảnh-1.png"));
        assert!(!glob_match("ảnh-?.png", "Ảnh-12.png"));
        assert!(glob_match("*hóa*đơn*", "2026_Hóa_Đơn_01.pdf"));
        assert!(!glob_match("abc", "abcd"));
    }

    #[test]
    fn plan_ten_thousand_files_is_fast() {
        let exts = ["pdf", "jpg", "mp4", "mp3", "zip", "exe"];
        let entries: Vec<Entry> = (0..10_000usize)
            .map(|i| entry(&format!("f{i:05}.{}", exts[i % exts.len()])))
            .collect();
        let f = folder(preset_by_kind());
        let p = plan(&PlanInput {
            folder: &f,
            entries: &entries,
            existing: &HashMap::new(),
            existing_dirs: &HashSet::new(),
            home_dir: r"C:\Users\demo",
            now_unix: NOW,
        });
        assert_eq!(p.items.len(), 10_000);
        assert!(p.skipped.is_empty());
        assert!(p.unmatched.is_empty());
    }

    #[test]
    fn presets_name_folders_in_english_and_old_names_move_when_nothing_is_there() {
        for rule in preset_by_kind() {
            assert!(matches!(&rule.to, To::Folder(to) if to.is_ascii()), "{rule:?}");
        }
        let mut f = folder(preset_by_kind());
        assert_eq!(preset_of(&f.rules), Some(Preset::ByKind));
        assert_eq!(preset_of(&preset_by_month()), Some(Preset::ByMonth));
        for (rule, old) in f.rules.iter_mut().zip(["Tài liệu", "Ảnh", "Video", "Nhạc", "File nén", "Bộ cài"]) {
            rule.to = To::Folder(old.into());
        }
        f.rules.push(Rule { to: To::Folder("Tài liệu".into()), ..f.rules[1].clone() });
        english_folders(std::slice::from_mut(&mut f), |path| path.ends_with("Ảnh"));
        let names: Vec<_> = f.rules.iter().map(|r| match &r.to { To::Folder(to) => to.as_str(), To::Trash => "" }).collect();
        // The folder for pictures holds files already, and the last rule is the user's own.
        assert_eq!(names, ["Documents", "Ảnh", "Video", "Music", "Archives", "Installers", "Tài liệu"]);
        assert_eq!(preset_of(&f.rules), None);
    }

    #[test]
    fn a_new_rule_suggests_the_folder_of_its_types_and_a_preset_can_be_undone() {
        let mut app = App::new(Default::default(), Default::default());
        app.sort.config.folders = vec![folder(vec![])];
        let go = |app: &mut App, what: Do| { app.on(10, Msg::Do(0, Action::Sort(what))) };
        go(&mut app, Do::EditRule { folder: 0, index: None });
        let dest = |app: &App| app.sort.editor.as_ref().unwrap().dest.clone();
        assert_eq!(dest(&app), "Documents");
        go(&mut app, Do::EditorCondToggleKind(0, Kind::Music));
        go(&mut app, Do::EditorCondToggleKind(0, Kind::Document));
        assert_eq!(dest(&app), "Music");
        go(&mut app, Do::EditorDestText("Songs".into()));
        go(&mut app, Do::EditorCondToggleKind(0, Kind::Video));
        assert_eq!(dest(&app), "Songs");
        go(&mut app, Do::EditorSave);
        let own = app.sort.config.folders[0].rules.clone();
        assert_eq!((own.len(), own[0].name.as_str()), (1, "Nhạc, Video"));
        go(&mut app, Do::ApplyPreset { folder: 0, preset: Preset::ByMonth });
        assert_eq!(app.sort.config.folders[0].rules, preset_by_month());
        let fx = go(&mut app, Do::RestoreRules);
        assert_eq!(app.sort.config.folders[0].rules, own);
        assert!(fx.iter().any(|e| matches!(e, Effect::Sort(Ask::SaveConfig(_)))) && app.sort.rules_before.is_none());
    }

    #[test]
    fn ui_helpers_summaries_tooltips_and_pill_toast() {
        assert_eq!(folder_label(r"C:\Users\demo\Downloads"), "Tải xuống");
        assert_eq!(folder_label(r"C:\Users\demo\Desktop"), "Màn hình nền");
        assert_eq!(folder_label(r"D:\CongViec\TaiLieu"), "TaiLieu");

        let rule = Rule {
            name: "Hoá đơn cũ".into(),
            on: true,
            any: false,
            when: vec![
                Cond::Name(Match::Has, vec!["hoá đơn".into(), "invoice".into()]),
                Cond::Older(30),
            ],
            to: To::Folder("Tài liệu/{year}".into()),
        };
        let sum = rule_summary(&rule);
        assert!(sum.contains("hoá đơn, invoice"), "{sum}");
        assert!(sum.contains("cũ hơn 30 ngày"), "{sum}");

        let tip = explain_tooltip(&[rule], &entry("hoa-don-t12.pdf"), NOW + 35 * DAY);
        assert!(tip.contains("Hoá đơn cũ"), "{tip}");

        let entry_rec = HistoryEntry {
            id: "run-2".into(),
            folder: r"C:\Users\demo\Downloads".into(),
            at: NOW,
            auto: true,
            undo_of: None,
            status: RunStatus::Done,
            moves: vec![
                MoveRecord {
                    from: r"C:\Users\demo\Downloads\a.pdf".into(),
                    to: r"C:\Users\demo\Downloads\Tài liệu\a.pdf".into(),
                    trash: false,
                    trashed: String::new(),
                    is_dir: false,
                    size: 100,
                    modified: NOW,
                    file_id: FileId { volume: 1, index: 1 },
                    undone: false,
                };
                3
            ],
            created_dirs: vec![],
            skipped: vec![],
        };
        assert_eq!(applied_pill_message(&entry_rec), "Đã xếp 3 file vào Tài liệu · Hoàn tác");
    }

    #[test]
    fn editing_a_rule_preserves_exact_conditions() {
        for c in [
            Cond::Larger(1_048_576),
            Cond::Not(Box::new(Cond::Older(7))),
            Cond::Not(Box::new(Cond::Name(Match::Ends, vec![".pdf".into()]))),
            Cond::Name(Match::Is, vec!["a, b.pdf".into()]),
        ] {
            assert_eq!(CondDraft::from_cond(&c).to_cond(), Ok(c));
        }
    }

    #[test]
    fn skipped_shelf_file_stays_on_shelf() {
        let mut app = App::new(Default::default(), Default::default());
        let path = r"C:\Demo\a.pdf".to_string();
        app.shelf.push(crate::data::ShelfItem {
            path: path.clone(), name: "a.pdf".into(), folder: "Demo".into(), size: Some(1), exists:true, icon: None,
        });
        let run = HistoryEntry {
            id:"skip".into(), folder:r"C:\Demo".into(), at:NOW, auto:false, undo_of:None, status:RunStatus::Done,
            moves:vec![], created_dirs:vec![], skipped:vec![Skipped{name:"a.pdf".into(),reason:"File đã thay đổi".into()}],
        };
        let fx = app.on(10, Msg::Event(Event::Sort(Batch::ShelfSorted {
            path, message:String::new(), entry:Some(run), history:None,
        })));
        assert!(!fx.iter().any(|e| matches!(e,Effect::ShelfRemove(_))));
        assert_eq!(app.shelf.len(),1);
    }

    #[test]
    fn rule_editor_live_preview_and_drag_reorder_work() {
        let mut app = App::new(Default::default(), Default::default());
        let cfg = SortConfig {
            ignore: vec!["*.bak".into()],
            folders: vec![folder(preset_by_kind())],
            broken: vec![],
        };
        app.on(10, Msg::Event(Event::Sort(Batch::Loaded {
            config: cfg,
            history: vec![],
            interrupted: vec![],
            notices: HashMap::new(),
        })));
        app.sort.generation = 1;
        let entries = vec![
            entry("hoá đơn 01.pdf"),
            entry("hoa don 02.pdf"),
            entry("invoice-march.pdf"),
            entry("invoice-april.pdf"),
            entry("anh.jpg"),
        ];
        app.on(20, Msg::Event(Event::Sort(Batch::Meta {
            generation: 1,
            folder: r"C:\Users\demo\Downloads".into(),
            entries,
            existing: HashMap::new(),
            existing_dirs: HashSet::new(),
            subdirs: vec!["Tài liệu".into(), "Kế toán".into()],
            home_dir: r"C:\Users\demo".into(),
            icons: HashMap::new(),
        })));

        // Tạo luật mới: Tên có chứa "hoá đơn, invoice" -> Kế toán/{year}.
        app.on(30, Msg::Do(0, Action::Sort(Do::EditRule { folder: 0, index: None })));
        app.on(31, Msg::Do(0, Action::Sort(Do::EditorName("Hoá đơn".into()))));
        app.on(32, Msg::Do(0, Action::Sort(Do::EditorCondField(0, CondField::Name))));
        app.on(33, Msg::Do(0, Action::Sort(Do::EditorCondValue(0, "hoá đơn, invoice".into()))));
        app.on(34, Msg::Do(0, Action::Sort(Do::EditorDestText("Kế toán/".into()))));
        app.on(35, Msg::Do(0, Action::Sort(Do::EditorInsertToken("{year}"))));
        let live = app.sort.live_preview(NOW);
        assert_eq!(live.matches.len(), 4, "phải khớp đúng 4 file hoá đơn/invoice: {live:?}");
        assert!(live.matches[0].to_display.contains("Kế toán\\2026"));

        let fx = app.on(36, Msg::Do(0, Action::Sort(Do::EditorSave)));
        assert!(fx.iter().any(|e| matches!(e, Effect::Sort(Ask::SaveConfig(_)))));
        assert_eq!(app.sort.config.folders[0].rules[0].name, "Hoá đơn");

        // Kéo đổi thứ tự luật như trang Pill: Start -> Near -> Cancel trả lại; Start -> Near -> Drop thì lưu.
        let ids = app.sort.rule_drag_ids();
        assert_eq!(ids.len(), 7);
        let first_id = ids[0];
        let third_id = ids[2];
        app.on(40, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Start })));
        app.on(41, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Near(third_id, true) })));
        assert_eq!(app.sort.config.folders[0].rules[2].name, "Hoá đơn");
        let fx_cancel = app.on(42, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Cancel })));
        assert!(!fx_cancel.iter().any(|e| matches!(e, Effect::Sort(Ask::SaveConfig(_)))));
        assert_eq!(app.sort.config.folders[0].rules[0].name, "Hoá đơn");

        app.on(50, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Start })));
        app.on(51, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Near(third_id, true) })));
        let fx_drop = app.on(52, Msg::Do(0, Action::Sort(Do::RuleSort { folder: 0, id: first_id, step: crate::msg::Sorted::Drop })));
        assert!(fx_drop.iter().any(|e| matches!(e, Effect::Sort(Ask::SaveConfig(_)))));
        assert_eq!(app.sort.config.folders[0].rules[2].name, "Hoá đơn");

        // Cửa sổ ảo hoá cho danh sách 500 dòng.
        let w = sort_window(500, 10, 320.0, 38.0);
        assert_eq!(w.start, 10);
        assert!(w.end - w.start <= 12, "chỉ dựng dòng đang thấy: {w:?}");
        assert!(w.max_top > 400);
    }
}

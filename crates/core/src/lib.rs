//! Logic thuần của Pilune. Không gọi Windows, nên kiểm thử được ở mọi nơi.
//!
//! Luồng dữ liệu: nguồn gửi [`msg::Event`], người dùng tạo [`msg::Action`], [`app::App::on`] đổi trạng thái
//! rồi trả về các [`msg::Effect`] để `platform` thực hiện. Giao diện chỉ đọc [`app::App`].

pub mod agents;
pub mod games;
pub mod artwork;
pub mod ask;
pub mod mcp;
pub mod math;
mod voice_float;
pub mod app;
pub mod bluetooth;
pub mod clip_fix;
pub mod clip_kind;
pub mod code;
pub mod coding;
pub mod color;
pub mod config;
pub mod control;
mod corners;
pub mod presets;
pub mod modes;
pub mod binds;
pub mod data;
mod daylight;
pub mod desks;
pub mod glaze;
pub mod tiling;
pub mod lang;
pub mod discord;
pub mod dock;
pub mod drawer;
pub mod emoji;
pub mod fmt;
pub mod focus;
pub mod layout;
pub mod look;
pub mod lyrics;
pub mod meters;
mod peek;
pub mod msg;
pub mod music_timer;
pub mod record;
mod pill;
pub mod plugin;
pub mod procs;
pub mod qr;
pub mod quota;
pub mod sample;
pub mod search;
pub mod settings;
pub mod folders;
pub mod shelf;
pub mod snap;
pub mod start;
pub mod switch;
pub mod taskmgr;
pub mod tiles;
pub mod desktop;
pub mod photo;
pub mod update;
pub mod when;
pub mod widget;
pub mod wifi;
pub mod windows_pages;
pub mod term;
pub mod touchpad;

pub mod sweep;
pub mod sort;

pub use widget::jalali;

use super::*;
use pilune_core::{
    data::PowerMode,
    modes::{EditMode, ICONS, MAX, Mode},
};

fn edit(e: EditMode) -> Action {
    act(Do::Mode(e))
}
fn draft(m: Mode) -> Action {
    edit(EditMode::Draft(Box::new(m)))
}

fn examples(id: u32) -> [Mode; 3] {
    [
        Mode {
            id,
            name: t!("Làm việc", "Work").into(),
            quiet: Some(true),
            awake: Some(true),
            ..Default::default()
        },
        Mode {
            id,
            name: t!("Chơi game", "Gaming").into(),
            icon: 1,
            quiet: Some(true),
            power: Some(PowerMode::Performance),
            hide: Some(true),
            ..Default::default()
        },
        Mode {
            id,
            name: t!("Ban đêm", "Night").into(),
            icon: 2,
            dark: Some(true),
            power: Some(PowerMode::Saver),
            ..Default::default()
        },
    ]
}

pub(super) fn groups(cx: &Cx, s: &Settings) -> Vec<N> {
    let list = &cx.app.config.modes;
    let title = t!("Chế độ", "Modes");
    let mut rows = vec![];
    for v in list {
        let active = cx.app.active_mode() == Some(v.id);
        let status = if active {
            t!("Đang bật", "On")
        } else {
            &v.shortcut
        };
        rows.push(
            line(vec![
                icon(v.glyph(), 19.).color(if active { cx.theme().accent } else { MUTED }),
                words(&v.name, status),
                button(t!("Sửa", "Edit"), draft(v.clone())),
                button(t!("Xoá", "Delete"), edit(EditMode::Delete(v.id))),
            ])
            .h(Len::Px(52.)),
        );
    }
    if list.len() < MAX {
        let id = (1..).find(|id| list.iter().all(|m| m.id != *id)).unwrap();
        let mut items = vec![button(
            t!("Thêm", "Add"),
            draft(Mode {
                id,
                name: t!("Mới", "New").into(),
                ..Default::default()
            }),
        )];
        items.extend(
            examples(id)
                .into_iter()
                .filter(|m| !list.iter().any(|v| v.name == m.name))
                .map(|m| {
                    let name = m.name.clone();
                    row([icon(m.glyph(), 16.), text(&name, 13., 600)])
                        .gap(6.)
                        .pad(11., 0., 11., 0.)
                        .h(Len::Px(30.))
                        .radius(9.)
                        .bg(CHIP)
                        .hover(CHIP_HOVER)
                        .button(name, draft(m))
                }),
        );
        rows.push(line(items));
    }
    let mut out = vec![group(title, rows)];
    let Some(m) = s.mode.as_ref() else { return out };
    let mut fields = vec![editable(
        cx,
        s,
        t!("Tên", "Name"),
        &m.name,
        title,
        Slot::ModeName,
    )];
    let icons = ICONS
        .iter()
        .enumerate()
        .map(|(i, &glyph)| {
            let mut next = m.clone();
            next.icon = i as u8;
            row([icon(glyph, 18.)])
                .center()
                .size(34., 30.)
                .bg(if glyph == m.glyph() {
                    cx.theme().accent.alpha(0.36)
                } else {
                    CHIP
                })
                .radius(9.)
                .hover(HOVER)
                .button(
                    format!("{} {}", t!("Biểu tượng", "Icons"), i + 1),
                    draft(next),
                )
        })
        .collect::<Vec<_>>();
    fields.push(setting(t!("Biểu tượng", "Icons"), "", row(icons).gap(5.)));
    type Flag = fn(&mut Mode) -> &mut Option<bool>;
    let flags: [(&str, Flag); 4] = [
        (t!("Chế độ yên lặng", "Quiet mode"), |m| {
            &mut m.quiet
        }),
        (
            t!("Nền tối cho ứng dụng", "Dark mode for apps"),
            |m| &mut m.dark,
        ),
        (t!("Giữ máy thức", "Stay awake"), |m| &mut m.awake),
        (t!("Tự ẩn thanh", "Auto-hide bar"), |m| &mut m.hide),
    ];
    for (name, get) in flags {
        let options = [
            (t!("Giữ nguyên", "Keep"), None),
            (t!("Bật", "On"), Some(true)),
            (t!("Tắt", "Off"), Some(false)),
        ]
        .map(|(label, value)| {
            let mut next = m.clone();
            let field = get(&mut next);
            let selected = *field == value;
            *field = value;
            (label, selected, draft(next))
        });
        fields.push(setting(name, "", segments(cx, name, &options)));
    }
    let keep = || t!("Giữ nguyên", "Keep").to_string();
    let with = |change: &dyn Fn(&mut Mode)| {
        let mut next = m.clone();
        change(&mut next);
        draft(next)
    };
    let mut powers = vec![(keep(), m.power.is_none(), with(&|m| m.power = None))];
    powers.extend(
        [
            (PowerMode::Saver, t!("Tiết kiệm pin", "Power saver")),
            (PowerMode::Balanced, t!("Cân bằng", "Balanced")),
            (PowerMode::Performance, t!("Hiệu năng", "Performance")),
        ]
        .map(|(power, label)| {
            let on = m.power == Some(power);
            (label.into(), on, with(&|m| m.power = Some(power)))
        }),
    );
    fields.push(one_of(cx, t!("Nguồn", "Power"), powers));
    let missing = || t!("Thiếu", "Missing").to_string();
    let presets = &cx.app.saved.sound_presets;
    let mut sounds = vec![(keep(), m.sound.is_none(), with(&|m| m.sound = None))];
    sounds.extend(presets.iter().map(|p| {
        let on = m.sound.as_ref() == Some(&p.name);
        (p.name.clone(), on, with(&|m| m.sound = Some(p.name.clone())))
    }));
    if m.sound.is_some() && !sounds.iter().any(|v| v.1) {
        sounds.push((missing(), true, draft(m.clone())));
    }
    fields.push(one_of(cx, t!("Cấu hình âm thanh", "Sound presets"), sounds));
    let mut layouts = vec![(keep(), m.layout.is_none(), with(&|m| m.layout = None))];
    layouts.extend(cx.app.saved.layouts.iter().map(|l| {
        let on = m.layout == Some(l.id);
        (l.name.clone(), on, with(&|m| m.layout = Some(l.id)))
    }));
    if m.layout.is_some() && !layouts.iter().any(|v| v.1) {
        layouts.push((missing(), true, draft(m.clone())));
    }
    fields.push(one_of(cx, t!("Bố cục cửa sổ", "Window layouts"), layouts));
    apps(cx, s, m, &mut fields);
    out.push(group(&m.name, fields));
    let mut next = m.clone();
    next.shortcut.clear();
    let (hint, record) = if let Some(keys) = &s.recording {
        let chord = keys.label();
        (
            if chord.is_empty() {
                t!("Nhấn tổ hợp phím", "Press a shortcut").into()
            } else {
                chord
            },
            button(t!("Huỷ", "Cancel"), act(Do::Escape)),
        )
    } else {
        (
            if m.shortcut.is_empty() {
                t!("Tắt", "Off").into()
            } else {
                m.shortcut.clone()
            },
            button(t!("Ghi", "Record"), act(Do::RecordShortcut("mode"))),
        )
    };
    let mut keys = vec![record];
    if !m.shortcut.is_empty() {
        keys.push(button(t!("Xoá", "Delete"), draft(next)))
    }
    let mut rows = vec![setting(
        t!("Phím tắt", "Keyboard shortcuts"),
        &hint,
        row(keys).gap(6.),
    )];
    let mut next = m.clone();
    next.schedule = m.schedule.is_none().then(Default::default);
    let auto = t!("Tự động", "Automatic");
    rows.push(setting(
        auto,
        "",
        onoff(cx, auto, m.schedule.is_some(), draft(next)),
    ));
    if let Some(v) = m.schedule {
        rows.push(editable(
            cx,
            s,
            t!("Thời gian", "Time"),
            &v.time(),
            "09:00 – 17:00",
            Slot::ModeTime,
        ));
        let days = (0..7)
            .map(|i| {
                let mut next = m.clone();
                let mask = 1 << i;
                next.schedule.as_mut().unwrap().days ^= mask;
                let name = pilune_core::fmt::weekday(i);
                let on = v.days & mask != 0;
                row([text(name, 13., 600).color(if on {
                    pilune_core::color::LIGHT_INK
                } else {
                    WHITE
                })])
                .grow()
                .center()
                .h(Len::Px(31.))
                .radius(9.)
                .bg(if on { cx.theme().accent } else { CHIP })
                .hover(HOVER)
                .button(name, draft(next))
                .control(pilune_ui::node::Control::Toggle(on))
            })
            .collect::<Vec<_>>();
        rows.push(line(days).gap(5.));
    }
    rows.push(line(vec![
        space(),
        button(t!("Huỷ", "Cancel"), edit(EditMode::Cancel)),
        button(t!("Lưu", "Save"), edit(EditMode::Save)),
    ]));
    out.push(group(
        t!("Thời gian và phím tắt", "Time and shortcut"),
        rows,
    ));
    out
}
/// A name with its choices below it, on more lines when they are many.
fn one_of(cx: &Cx, name: &str, options: Vec<(String, bool, Action)>) -> N {
    if options.len() == 1 {
        let none = text(t!("Chưa có", "none yet"), 13., 500).color(MUTED);
        return setting(name, "", none);
    }
    let chips = options.into_iter().map(|(label, on, a)| {
        let (bg, ink) = if on {
            (cx.theme().accent.alpha(0.36), WHITE)
        } else {
            (CHIP, MUTED)
        };
        row([ellipsis(&label, 13., 600).max_w(220.).color(ink)])
            .center()
            .pad(11., 0., 11., 0.)
            .h(Len::Px(30.))
            .radius(9.)
            .bg(bg)
            .hover(CHIP_HOVER)
            .button(format!("{name}: {label}"), a)
    });
    let chips = wrapped_row(cx, chips.collect(), full_w() - 28.);
    col([ellipsis(name, 14., 600), chips])
        .gap(8.)
        .pad(15., 9., 13., 9.)
        .w(Len::Px(full_w()))
}
fn apps(cx: &Cx, s: &Settings, m: &Mode, rows: &mut Vec<N>) {
    let all = || {
        cx.app
            .apps
            .iter()
            .map(|a| (&a.id, &a.name))
            .chain(cx.app.start.apps.iter().map(|a| (&a.id, &a.name)))
    };
    for id in &m.apps {
        let mut next = m.clone();
        next.apps.retain(|a| a != id);
        let name = all()
            .find(|v| v.0 == id)
            .map_or(t!("Thiếu", "Missing"), |v| v.1.as_str());
        rows.push(setting(name, "", button(t!("Bỏ", "Remove"), draft(next))));
    }
    if s.editing != Some(Slot::ModeApps) {
        rows.push(setting(
            t!("Ứng dụng", "Apps"),
            "",
            button(
                t!("Thêm app", "Add app"),
                act(Do::Edit(Some(Slot::ModeApps))),
            ),
        ));
        return;
    }
    rows.push(typing_with(
        cx,
        s,
        t!(
            "Tìm app đang mở hoặc đã cài",
            "Find an open or installed app"
        ),
        false,
        t!("Xong", "Done"),
    ));
    let q = s.text.to_lowercase();
    let mut seen = std::collections::HashSet::new();
    for (id, name) in all()
        .filter(|(id, name)| {
            !m.apps.contains(id) && name.to_lowercase().contains(&q) && seen.insert(*id)
        })
        .take(10)
    {
        let mut next = m.clone();
        next.apps.push(id.clone());
        rows.push(setting(name, "", button(t!("Thêm", "Add"), draft(next))));
    }
}

#[test]
fn modes_pictures() {
    use pilune_core::{lang, sample};
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let dir = std::env::var_os("PILUNE_OUT").map(std::path::PathBuf::from);
    if let Some(path) = &dir {
        std::fs::create_dir_all(path).unwrap();
    }
    for language in ["de", "vi"] {
        if dir.is_some() {
            lang::set(language);
        }
        let mut m = examples(1)[0].clone();
        m.shortcut = "Ctrl+Shift+K".into();
        m.schedule = Some(Default::default());
        app.config.modes = vec![m.clone()];
        let s = Settings {
            tab: Tab::Focus,
            mode: Some(m),
            ..Default::default()
        };
        for light in [false, true] {
            let cx = Cx::new(&app, 0, &ink);
            let mut n = col(groups(&cx, &s)).color(WHITE);
            if light {
                crate::frames::light_content(&mut n);
            }
            let n =
                n.pad(24., 24., 24., 4.)
                    .bg(Color::rgb(if light { 0xe8edf4 } else { 0x162035 }));
            let l = layout(&ink, &n, full_w() + 48., 2000.);
            assert!(l.rect.h > 600. && l.rect.h < 1800.);
            if let Some(path) = &dir {
                let tone = if light { "light" } else { "dark" };
                save_png(
                    &paint(&ink, &n, &l, 1.),
                    &path.join(format!("modes-{language}-{tone}.png")),
                )
                .unwrap();
            }
        }
        if dir.is_none() {
            break;
        }
    }
    if dir.is_some() {
        lang::set("vi");
    }
}

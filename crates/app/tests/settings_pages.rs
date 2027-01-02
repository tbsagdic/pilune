use pilune::view::{Cx, settings::search_index_hits};
use pilune_core::settings::Tab;
use pilune_ui::{Ink, sample_pic};

#[test]
fn common_queries_land_on_the_right_control() {
    let ink = Ink::new().unwrap();
    let app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    let cx = Cx::new(&app, 0, &ink);
    for (query, name) in [
        ("alt tab", "Dùng bảng chuyển cửa sổ Alt+Tab của Pilune"),
        ("xem trước", "Kiểu Alt+Tab"),
        ("preview", "Kiểu Alt+Tab"),
        ("cỡ", "Cỡ Alt+Tab"),
        ("size", "Cỡ Alt+Tab"),
    ] {
        assert!(search_index_hits(&cx, query).contains(&(Tab::Switch, name.to_owned())), "{query}");
    }
    for (query, tab, name) in [
        ("drag widgets anywhere", Tab::Desktop, "Kéo tiện ích đến mọi nơi"),
        ("keo tien ich", Tab::Desktop, "Kéo tiện ích đến mọi nơi"),
        ("ngon ngu", Tab::Language, "Ngôn ngữ"),
        ("language", Tab::Language, "Ngôn ngữ"),
        ("hide bar", Tab::Bar, "Tự ẩn thanh"),
        ("mute app", Tab::Alerts, "Ứng dụng không hiện thông báo"),
        ("bigger text", Tab::Text, "Cỡ chữ và giao diện"),
        ("lich google", Tab::Calendar, "Nối lịch Google, Outlook hoặc iCal"),
        ("chan app", Tab::Alerts, "Ứng dụng không hiện thông báo"),
        ("dat lai tu dau", Tab::Backup, "Đặt lại từ đầu"),
        ("to chu", Tab::Text, "Cỡ chữ và giao diện"),
        ("ẩn thanh", Tab::Bar, "Tự ẩn thanh"),
        ("notch", Tab::Pill, "Dáng Pill / Notch"),
        ("chỉnh notch", Tab::Pill, "Dáng Pill / Notch"),
        ("tai thỏ", Tab::Pill, "Dáng Pill / Notch"),
        ("tat nhac", Tab::Music, "Hiện lời bài hát chạy theo nhạc"),
        ("thong bao", Tab::Alerts, "Chỉ hiện thông báo trên pill"),
    ] {
        assert_eq!(search_index_hits(&cx, query).first(), Some(&(tab, name.to_owned())), "{query}");
    }
}

// Các cặp mục/khoá ghi trực tiếp trong giao diện trước khi chia trang.
// So cả các nhánh cần tài khoản, ứng dụng ẩn, hoặc thiết bị phụ mới hiện.
#[test]
fn original_literal_config_keys_remain_in_the_settings_view() {
    let before = "
        updates auto
        screenshot tool print_screen auto_name
        record fps sound microphone pointer countdown
        dev_ports extra
        dock middle_click_closes labels magnify split_windows previews
        cleanup ignored project_days
        ram excluded quiet_windows
        clock seconds two_lines pattern twelve_hour date weekday
        appearance font_weight motion size language motion_speed
        world_clock places
        github enabled
        clipboard enabled
        calendar mode lunar chime week_start final_reminder early_reminder
        color accent follow_app
        music motion_cover cover_quality lyrics album_background videos_on_pill
        quick_commands commands
        keys volume ctrl_shift_esc block_win_in_games win_a win_b win_n win_s win_v win_x
        pill hide_banners notice_icon notice_pop hide_after ignored_apps reserve_space shape notice_seconds stay_for_music reveal_for_music edge open_by panel_menu download_notices steam_downloads epic_downloads cs2 league rustcord
        permissions admin
        start alt_tab_this_screen alt_tab alt_tab_delay alt_tab_style alt_tab_titles alt_tab_hints pinned_only search_engines project_folders win_key from_button terminal web_search
        t3code enabled
        task_manager history
        downloads use_hyperdownload
        terminal enabled height font font_size shortcut admin shell
        bar apps_per_screen desktop_corner locked wheel notices_on fullscreen reveal_delay slide auto_hide position
        coding_time apps enabled
        screen_time enabled
        weather place
        news sources
        chat api enabled provider claude_model codex_model cursor_model command_code_model
    ";
    let source: String = concat!(
        include_str!("../src/view/settings.rs"),
        include_str!("../src/view/settings/overview.rs"),
        include_str!("../src/view/settings/discord.rs")
    )
        .replace(".into()", "")
        .split_whitespace()
        .collect();
    // One button writes `hidden_screens` and `other_screens` together.
    assert!(source.contains("Do::BarScreens("));
    // One function draws the shortcuts of screenshots and of recordings.
    for section in [r#""screenshot",&ch.shortcut"#, r#""record",&r.shortcut"#] { assert!(source.contains(section)); }
    // One function draws the rows that choose a folder.
    let rows: Vec<String> = source.split("folder_row(").skip(1).map(|r| r.chars().take(260).collect()).collect();
    for section in ["screenshot", "record", "wallpaper", "downloads", "chat"] {
        assert!(rows.iter().any(|r| r.contains(&format!(r#","{section}""#))), "{section}.folder");
    }
    for line in before.trim().lines() {
        let mut words = line.split_whitespace();
        let section = words.next().unwrap();
        for key in words {
            assert!(source.contains(&format!(r#""{section}","{key}""#)), "{section}.{key}");
        }
    }
}

#[test]
fn page_reset_and_undo_are_reachable_from_rendered_buttons() {
    use pilune::view::settings::settings;
    use pilune_core::{
        config::{Edit, edit, parse},
        msg::{Action, Effect, Msg},
        settings::Do,
    };
    use pilune_ui::node::{Kind, Node};

    fn has(n: &Node<Action>, action: &Do) -> bool {
        n.on.iter().any(|(_, a)| matches!(a, Action::Settings(d) if d == action))
            || match &n.kind {
                Kind::Row(v) | Kind::Col(v) | Kind::Stack(v) => v.iter().any(|node| has(node, action)),
                _ => false,
            }
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    let mut src = "[music]\nlyrics=false\n[pill]\nnotice_seconds=9\n".to_owned();
    app.config = parse(&src).unwrap();
    app.on(10, Msg::Do(0, Action::Settings(Do::Open(Tab::Music))));
    for (step, action) in [(11, Do::ResetPage), (12, Do::UndoPage)] {
        let n = settings(&Cx::new(&app, 0, &ink), app.settings.as_ref().unwrap());
        assert!(has(&n, &action));
        let effects = app.on(step, Msg::Do(0, Action::Settings(action)));
        let op = effects
            .iter()
            .find_map(|e| match e {
                Effect::EditConfig(op @ Edit::Page(..)) => Some(op),
                _ => None,
            })
            .unwrap();
        src = edit(&src, op).unwrap();
        app.config = parse(&src).unwrap();
        assert_eq!(app.config.music.lyrics, step == 11);
        assert_eq!(app.config.pill.notice_seconds, 9);
    }
}

/// The page about desktop widgets holds dozens of pictures of them. A clock that ticks repaints only itself.
#[test]
fn a_tick_repaints_one_picture_of_the_desktop_page() {
    use pilune_core::{msg::{Action, Event, Msg}, settings::Do};
    use pilune_ui::{layer::{LayerOp, diff, extract}, layout, node::Key};
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.config.clock.seconds = true;
    app.themes[0].thumb = Some(sample_pic(&ink, "cole-small"));
    app.on(app.now, Msg::Do(0, Action::Settings(Do::Open(Tab::Desktop))));
    // The window keeps the last frame, and with it the pictures of glass.
    let tree = |app: &pilune_core::app::App| {
        let f = pilune::frames::settings(&Cx::new(app, 0, &ink), app.settings.as_ref().unwrap());
        (extract(Key::of("page"), &f.content, &layout(&ink, &f.content, f.rect.w, f.rect.h)), f)
    };
    let (old, _shown) = tree(&app);
    let digits = app.bar_time();
    app.on(app.now + 1000, Msg::Event(Event::Wake));
    assert_ne!(app.bar_time(), digits);
    let (new, _) = tree(&app);
    let painted: f32 = diff(&old, &new).iter().filter_map(|op| match op {
        LayerOp::Repaint { key, .. } | LayerOp::FadeIn { key, .. } => new.layers.iter().find(|l| l.key == *key),
        _ => None,
    }).map(|l| l.rect.w * l.rect.h).sum();
    // The clock is on the stage and among those to add.
    assert!(painted > 0. && painted < 4. * 164. * 164., "{painted} square pixels");
}

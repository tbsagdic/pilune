use pilune::{frames, view::Cx};
use pilune_core::{
    look::{Brightness, Material},
    msg::{Action, Card, ControlPage, Msg},
    presets, sample,
    settings::Do,
};
use pilune_ui::{Ink, layout, paint, sample_pic, save_png};

#[test]
fn sound_presets() {
    let ink = Ink::new().unwrap();
    for mode in [Brightness::Light, Brightness::Dark] {
        let mut app = sample::control(&|name| sample_pic(&ink, name), ControlPage::Sound);
        app.on(1, Msg::Do(0, Action::Settings(Do::SetBrightness(mode))));
        app.on(
            2,
            Msg::Do(0, Action::Settings(Do::SetMaterial(Material::Solid))),
        );
        app.on(
            3,
            Msg::Do(0, Action::Preset(presets::Do::Name("Studio".into()))),
        );
        app.on(4, Msg::Do(0, Action::Preset(presets::Do::Save)));
        assert_eq!(app.saved.sound_presets.len(), 1);
        let frame = frames::pop(
            &Cx::new(&app, 0, &ink),
            &pilune_core::msg::Place::Card(Card::Control(ControlPage::Sound)),
            1920.,
            pilune_ui::RectF {
                x: 1700.,
                y: 10.,
                w: 120.,
                h: 34.,
            },
        )
        .unwrap();
        let mut node = frame.content;
        if node.fill.is_none() {
            node.fill = Some(frame.fill);
        }
        let laid = layout(&ink, &node, 400., 1080.);
        assert!(laid.rect.w <= 380.);
        if let Ok(dir) = std::env::var("PILUNE_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            save_png(
                &paint(&ink, &node, &laid, 1.),
                &std::path::Path::new(&dir).join(format!("sound-{mode:?}.png")),
            )
            .unwrap();
        }
    }
}

#[test]
fn privacy_switch_and_corners() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    for mode in [Brightness::Light, Brightness::Dark] {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        app.on(1, Msg::Do(0, Action::Settings(Do::SetBrightness(mode))));
        app.on(
            2,
            Msg::Do(0, Action::Settings(Do::SetMaterial(Material::Solid))),
        );
        assert!(!app.config.screenshot.hide_pilune);
        app.config.screenshot.hide_pilune = true;
        app.config.bar.screen_corners =
            app.with_corner(0, 0, pilune_core::config::BlankAction::Start);
        for (tab, name) in [(Tab::Privacy, "privacy"), (Tab::Displays, "corners")] {
            let frame = frames::settings(
                &Cx::new(&app, 0, &ink),
                &Settings {
                    tab,
                    ..Settings::default()
                },
            );
            let mut node = frame.content;
            node.fill = Some(frame.fill);
            let laid = layout(&ink, &node, frame.rect.w, frame.rect.h);
            if let Ok(dir) = std::env::var("PILUNE_OUT") {
                std::fs::create_dir_all(&dir).unwrap();
                save_png(
                    &paint(&ink, &node, &laid, 1.),
                    &std::path::Path::new(&dir).join(format!("{name}-{mode:?}.png")),
                )
                .unwrap();
            }
        }
    }
}

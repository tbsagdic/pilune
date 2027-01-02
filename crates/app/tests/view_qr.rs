//! QR codes as drawn, read back the way a phone would.
use pilune::{frames, view::{self, Cx}};
use pilune_core::{
    app::App,
    coding::{ClipBody, ClipDo},
    color::{Color, WHITE},
    config::Config,
    control::Hotspot,
    data::{Bitmap, Clip, ClipKind, Saved, Secret},
    msg::{Action, ControlPage, Event, Msg, Page, Place},
    sample,
    wifi::KeyView,
};
use pilune_ui::{Ink, layout, node::{Node, col}, paint, sample_pic, save_png};

fn read(bmp: &Bitmap) -> Vec<String> {
    let w = bmp.w as usize;
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, bmp.h as usize, |x, y| bmp.px[(y * w + x) * 4 + 1]);
    image.detect_grids().iter().filter_map(|g| g.decode().ok()).map(|(_, text)| text).collect()
}

/// Draws the page in both themes and at two sizes of Windows, and returns what a reader finds.
fn scan(ink: &Ink, name: &str, w: f32, node: &dyn Fn() -> Node<Action>) -> Option<String> {
    let mut found = vec![];
    for light in [false, true] {
        let mut page = node();
        if light { frames::light_content(&mut page); }
        let back = if light { Color::rgb(0xf4f0ee) } else { Color::rgb(0x1c1c20) };
        let page = col([page]).pad(16., 16., 16., 16.).bg(back).color(if light { Color::rgb(0x1a1a1e) } else { WHITE });
        let laid = layout(ink, &page, w + 32., 1400.);
        for scale in [1., 1.5] {
            let bmp = paint(ink, &page, &laid, scale);
            if let Some(out) = std::env::var_os("PILUNE_OUT") && scale == 1.5 {
                let name = format!("qr-{name}-{}.png", if light { "light" } else { "dark" });
                save_png(&bmp, &std::path::PathBuf::from(out).join(name)).unwrap();
            }
            found.push(read(&bmp));
        }
    }
    assert!(found.iter().all(|f| f == &found[0]), "{name}: {found:?}");
    found.swap_remove(0).pop()
}

#[test]
fn a_phone_joins_the_network_only_while_its_password_is_shown() {
    let ink = Ink::new().unwrap();
    let mut app = sample::control(&|name| sample_pic(&ink, name), ControlPage::Wifi);
    let wifi = |app: &App| scan(&ink, "wifi", 380., &|| view::control(&Cx::new(app, 0, &ink), ControlPage::Wifi));
    assert_eq!(wifi(&app), None);
    app.control.wifi_ui.key = KeyView::Shown(Secret("cửa;sổ:12\"3".into()));
    let read = wifi(&app).unwrap();
    assert!(read.starts_with("WIFI:T:WPA;S:") && read.ends_with(";P:cửa\\;sổ\\:12\\\"3;;"), "{read}");

    let spot = |app: &App| scan(&ink, "hotspot", 380., &|| view::control(&Cx::new(app, 0, &ink), ControlPage::Hotspot));
    app.control.sharing.hotspot = Hotspot::On(Some(1));
    app.control.sharing.name = Some("Sample hotspot".into());
    assert_eq!(spot(&app), None);
    app.control.hotspot_key = Some(Secret("sample-password".into()));
    assert_eq!(spot(&app).as_deref(), Some("WIFI:T:WPA;S:Sample hotspot;P:sample-password;;"));
}

#[test]
fn a_copied_link_goes_to_the_phone() {
    let ink = Ink::new().unwrap();
    let mut app = App::new(Config::default(), Saved::default());
    app.coding.clips = vec![Clip { id: 7, kind: ClipKind::Text, line: "link".into(), thumb: None, at: 0, pinned: false }];
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Clips))));
    app.on(1, Msg::Do(0, Action::Clip(ClipDo::Preview(7))));
    let page = |app: &App, name: &str| scan(&ink, name, 438., &|| view::panel(&Cx::new(app, 0, &ink), Page::Clips));
    let body = |text: String| Msg::Event(Event::ClipBody(7, Some(ClipBody::Text { text, cut: false })));
    let link = "https://github.com/JunnDung/pilune/releases/latest";
    app.on(2, body(link.into()));
    assert_eq!(page(&app, "clip-text"), None);
    app.on(3, Msg::Do(0, Action::Clip(ClipDo::Qr)));
    assert_eq!(page(&app, "clip").as_deref(), Some(link));
    // The longest text that still gets a code, and one that gets none.
    let long = "Sáng nay phố gấp đôi. ".repeat(40).chars().take(430).collect::<String>();
    assert!((500..=600).contains(&long.trim_end().len()), "{}", long.len());
    app.on(4, body(long.trim_end().into()));
    assert_eq!(page(&app, "clip-long").as_deref(), Some(long.trim_end()));
    app.on(5, body("a".repeat(601)));
    assert_eq!(page(&app, "clip-too-long"), None);
}

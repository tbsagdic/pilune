use pilune::view::{Cx, sort};
use pilune_core::{
    app::App,
    msg::{Action, Msg},
    sample,
    settings::{self, Tab},
    sort::*,
};
use pilune_ui::{
    Ink, layout,
    node::{Fill, Kind as NodeKind, Node},
    paint, sample_pic, save_png,
};

fn draw(ink: &Ink, n: Node<Action>, w: f32, h: f32, name: &str) {
    let l = layout(ink, &n, w, h);
    assert!(l.rect.h <= h + 0.5, "{name} {:?}", l.rect);
    if let Some(out) = std::env::var_os("ANH_23") {
        std::fs::create_dir_all(&out).unwrap();
        save_png(
            &paint(ink, &n, &l, 1.),
            &std::path::Path::new(&out).join(format!("{name}.png")),
        )
        .unwrap();
    }
}
fn has(n: &Node<Action>, word: &str) -> bool {
    match &n.kind {
        NodeKind::Text(s, _) => s.contains(word),
        NodeKind::Row(k) | NodeKind::Col(k) | NodeKind::Stack(k) => k.iter().any(|c| has(c, word)),
        _ => false,
    }
}
#[test]
fn sort_pages() {
    let ink = Ink::new().unwrap();
    let mut a = sample::app(&|n| sample_pic(&ink, n));
    let now = a.unix();
    let s = &mut a.sort;
    s.home_dir = r"C:\Demo".into();
    s.config.folders = ["Downloads", "Desktop"]
        .map(|n| Folder {
            path: format!(r"C:\Demo\{n}"),
            watch: false,
            rules: preset_by_kind(),
        })
        .to_vec();
    s.sync_rule_ids();
    s.icons = pilune_platform::sort::load_base_icons();
    s.entries = [
        "Báo cáo.pdf",
        "Hợp đồng.pdf",
        "Ghi chú.txt",
        "Lịch họp.docx",
        "Đà Lạt.jpg",
        "Mùa hè.jpg",
        "Hướng dẫn.mp4",
        "Dự án.zip",
        "Mẫu.xyz",
        "Bản vẽ.abc",
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| Entry {
        name: n.to_string(),
        size: 4096,
        created: now,
        modified: now,
        date: (2026, 12, 25),
        is_dir: false,
        from: vec![],
        file_id: FileId {
            volume: 1,
            index: i as _,
        },
    })
    .collect();
    s.existing.insert(
        r"c:\demo\downloads\documents".into(),
        ["báo cáo.pdf".into()].into(),
    );
    let f = &s.config.folders[0];
    s.plan = Some(plan(&PlanInput {
        folder: f,
        entries: &s.entries,
        existing: &s.existing,
        existing_dirs: &s.existing_dirs,
        home_dir: &s.home_dir,
        now_unix: now,
    }));
    let run = HistoryEntry {
        id: "1".into(),
        folder: f.path.clone(),
        at: now - 600,
        auto: false,
        undo_of: None,
        status: RunStatus::Done,
        moves: vec![MoveRecord {
            from: "C:\\Demo\\Downloads\\Ảnh.jpg".into(),
            to: "C:\\Demo\\Downloads\\Ảnh\\Ảnh.jpg".into(),
            trash: false,
            trashed: String::new(),
            is_dir: false,
            size: 42,
            modified: now,
            file_id: FileId {
                volume: 1,
                index: 55,
            },
            undone: false,
        }],
        created_dirs: vec![],
        skipped: vec![],
    };
    s.history.push(run.clone());
    s.set_folder_count(r"C:\Demo\Desktop", 3);
    let page = |a: &App, h, name| {
        let cx = Cx::new(a, 0, &ink);
        draw(
            &ink,
            sort::page_sort(&cx, h)
                .fill(Fill::Down(vec![(0., cx.theme().top), (h, cx.theme().deep)]))
                .radius(30.),
            438.,
            h,
            name,
        );
    };
    page(&a, 600., "list");
    a.sort.expanded.insert("Documents".into());
    page(&a, 600., "open-group");
    page(&a, 520., "panel-520");
    {
        use pilune_core::{
            app::Open,
            config::Edge,
            msg::{Page, Place},
        };
        a.config.bar.position = Edge::Bottom;
        a.monitors[0].rect.h = 768;
        a.monitors[0].rect.w = 1366;
        a.open = Some(Open {
            monitor: 0,
            place: Place::Panel(Page::Sort),
            held: true,
        });
        for scale in [1., 1.25, 1.5] {
            a.monitors[0].scale = scale;
            let cx = Cx::new(&a, 0, &ink);
            let f = pilune::frames::pill(&cx, 1366. / scale).remove(0);
            assert!(f.rect.y >= 0. && f.rect.y + f.rect.h <= 768. / scale + 0.5);
            let layout = layout(&ink, &f.content, f.rect.w, f.rect.h);
            fn check(n: &Node<Action>, l: &pilune_ui::Laid, h: f32) -> bool {
                match &n.kind {
                    NodeKind::Text(t, _) if t == "Chuyển 8 file" => {
                        l.rect.y >= 0. && l.rect.y + l.rect.h <= h && l.rect.h > 0.
                    }
                    NodeKind::Row(k) | NodeKind::Col(k) | NodeKind::Stack(k) => {
                        k.iter().zip(&l.kids).any(|(c, b)| check(c, b, h))
                    }
                    _ => false,
                }
            }
            assert!(
                check(&f.content, &layout, f.rect.h),
                "Nút chuyển bị khuất ở {scale}"
            );
        }
        a.monitors[0].scale = 1.;
        a.open = None;
        page(&a, 664., "bottom-bar-768");
    }
    a.sort.file_menu = Some(SortFileMenu {
        path: r"C:\Demo\Downloads\Báo cáo.pdf".into(),
        name: "Báo cáo.pdf".into(),
        unmatched: false,
    });
    page(&a, 600., "menu");
    a.sort.file_menu = None;
    a.sort.expanded.clear();
    a.sort.expanded.insert(UNMATCHED_GROUP.into());
    page(&a, 600., "no-rules");
    a.sort.expanded.clear();
    a.sort.interrupted.push(run.clone());
    page(&a, 600., "unfinished");
    a.sort.interrupted.clear();
    a.sort.busy = true;
    a.sort.progress = "Đang chuyển 8 file…".into();
    page(&a, 600., "moving");
    a.sort.busy = false;
    let saved = a.sort.plan.take();
    a.sort.just_done = Some(run);
    page(&a, 600., "moved");
    let done = a.sort.just_done.as_mut().unwrap();
    done.status = RunStatus::Pending;
    done.moves.clear();
    done.skipped = vec![
        Skipped {
            name: "Ảnh.jpg".into(),
            reason: "Không khoá được file".into(),
        },
        Skipped {
            name: "Tài liệu.pdf".into(),
            reason: "File có luồng phụ".into(),
        },
    ];
    a.sort.interrupted.push(done.clone());
    page(&a, 600., "restore-unfinished");
    a.sort.interrupted.clear();
    a.sort.just_done = None;
    a.sort.error = Some("Thư mục chứa dự án mã nguồn.".into());
    page(&a, 600., "refused");
    a.sort.error = None;
    page(&a, 600., "trong");
    a.sort.plan = saved;
    a.on(
        1,
        Msg::Do(0, Action::Settings(settings::Do::Open(Tab::Sort))),
    );
    let rules = |a: &App, name| {
        let cx = Cx::new(a, 0, &ink);
        let n = pilune::view::settings::settings(&cx, a.settings.as_ref().unwrap());
        draw(&ink, n.clone(), 900., 640., name);
        if a.sort.editor.is_none() {
            assert!(has(&n, "Thêm luật") && has(&n, "8 file đang chờ") && has(&n, "Documents"));
        } else {
            assert!(has(&n, "4 file trong Tải xuống khớp"));
        }
    };
    rules(&a, "rule");
    a.on(
        2,
        Msg::Do(
            0,
            Action::Sort(Do::EditRule {
                folder: 0,
                index: Some(0),
            }),
        ),
    );
    rules(&a, "edit-rule");
    a.sort.editor = None;
    a.on(
        3,
        Msg::Do(
            0,
            Action::Settings(settings::Do::PickTheme("deep-tide".into())),
        ),
    );
    rules(&a, "luat-deep-tide");
    page(&a, 600., "deep-tide");
}

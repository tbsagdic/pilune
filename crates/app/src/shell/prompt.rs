//! Chỉ tồn tại khi người dùng mở Nhắc lời.
use super::{Item, Queue};
use pilune_core::{
    color::{BLACK, Color, WHITE},
    data::MonitorInfo,
    t,
};
use pilune_platform::files::{Files, write_atomic_file};
use pilune_ui::{Frame, Input, RectF, Shadow, Surface, Ui, Win, node::*};
use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionStretch, CompositionSurfaceBrush},
    Win32::{
        Media::Audio::{
            Endpoints::IAudioMeterInformation, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
            eConsole,
        },
        System::Com::{CLSCTX_ALL, CoCreateInstance},
        UI::WindowsAndMessaging::*,
    },
    core::{Result, h},
};

#[derive(Default, serde::Serialize, serde::Deserialize, Clone)]
struct Script {
    name: String,
    body: String,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Book {
    scripts: Vec<Script>,
    share: bool,
    voice: bool,
}
#[derive(Clone, PartialEq)]
pub(super) enum Cmd {
    Name(String),
    Body(String),
    Pick(usize),
    New,
    Delete,
    Save,
    Share,
    Voice,
    Start,
    Play,
    Back,
    Speed(i32),
    Size(i32),
    Edit,
    Close,
    Tick,
}

struct Roll {
    bytes: usize,
    brush: CompositionSurfaceBrush,
    end: f32,
    pos: f32,
    since: Option<Instant>,
    meter: Option<IAudioMeterInformation>,
    last_sound: Instant,
}
impl std::ops::Drop for Roll {
    fn drop(&mut self) {
        let _ = self.brush.StopAnimation(h!("Offset.Y"));
        pilune_ui::painter::note_freed(self.bytes);
    }
}
impl Roll {
    fn pause(&mut self, speed: i32) {
        if let Some(time) = self.since.take() {
            self.pos = (self.pos + time.elapsed().as_secs_f32() * speed as f32).min(self.end);
        }
        let _ = self.brush.StopAnimation(h!("Offset.Y"));
        let _ = self
            .brush
            .SetOffset(windows::Foundation::Numerics::Vector2 {
                x: 0.,
                y: -self.pos,
            });
    }
    fn play(&mut self, ui: &Ui, speed: i32) -> Result<()> {
        if self.pos >= self.end {
            self.pos = 0.;
        }
        let anim = ui.compositor().CreateScalarKeyFrameAnimation()?;
        anim.InsertKeyFrame(0., -self.pos)?;
        anim.InsertKeyFrameWithEasingFunction(
            1.,
            -self.end,
            &ui.compositor().CreateLinearEasingFunction()?,
        )?;
        anim.SetDuration(TimeSpan {
            duration: (((self.end - self.pos) / speed as f32 * 1e7) as i64).max(10000),
        })?;
        self.brush.StartAnimation(h!("Offset.Y"), &anim)?;
        self.since = Some(Instant::now());
        Ok(())
    }
    fn new(ui: &Ui, body: &str, size: i32, scale: f32) -> Result<Self> {
        let style = TextStyle {
            lines: 2000,
            ..TextStyle::new(size as f32, 550)
        };
        let shaped = pilune_ui::text::shape(body, style, 480.)?;
        let end = shaped.height;
        if scale * (end + 160.) > 8000. {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        if shaped.trimmed || scale < 0.75 {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let (ds, width, height) =
            ui.painter()
                .paint_surface(520., end + 160., 0, scale, &|rt| {
                    pilune_ui::paint::draw_text_in(
                        rt,
                        body,
                        style,
                        RectF {
                            x: 20.,
                            y: 80.,
                            w: 480.,
                            h: end + 1.,
                        },
                        Align::Center,
                        Align::Start,
                        WHITE,
                    );
                })?;
        let brush = ui.compositor().CreateSurfaceBrushWithSurface(&ds)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.)?;
        brush.SetVerticalAlignmentRatio(0.)?;
        Ok(Self {
            bytes: width as usize * height as usize * 4,
            brush,
            end: end * scale,
            pos: 0.,
            since: None,
            meter: None,
            last_sound: Instant::now(),
        })
    }
}
pub(super) struct Prompt {
    reading: Rc<std::cell::Cell<bool>>,
    pub win: Win<Cmd>,
    ui: Rc<Ui>,
    book: Book,
    index: usize,
    draft: Script,
    turn: u32,
    roll: Option<Roll>,
    speed: i32,
    size: i32,
    scale: f32,
    status: &'static str,
    confirm: bool,
}
fn button(label: &str, cmd: Cmd) -> Node<Cmd> {
    row([text(label, 13., 550)])
        .pad(10., 7., 10., 7.)
        .bg(WHITE.alpha(0.10))
        .hover(WHITE.alpha(0.18))
        .radius(9.)
        .button(label, cmd)
}
fn field(name: &str, s: &str, lines: u32, turn: u32, typed: fn(String) -> Cmd) -> Node<Cmd> {
    Node::new(Kind::Input {
        hint: name.into(),
        style: TextStyle {
            lines,
            ..TextStyle::new(15., 450)
        },
        make: typed,
        live: Some(Live {
            value: s.into(),
            turn,
            typed,
            nav: |key| matches!(key, pilune_core::msg::Nav::Enter { .. }).then_some(Cmd::Save),
        }),
        secret: false,
    })
    .h(Len::Px(19. * lines as f32 + 16.))
    .pad(10., 8., 10., 8.)
    .bg(WHITE.alpha(0.07))
    .radius(9.)
    .key(Key::of(name), Motion::Jump)
}
impl std::ops::Drop for Prompt {
    fn drop(&mut self) {
        self.timer(false);
        for script in self.book.scripts.iter().chain([&self.draft]) {
            pilune_ui::text::forget_text(&script.body);
            pilune_ui::text::forget_text(&script.name);
        }
    }
}
impl Prompt {
    pub fn open(ui: &Rc<Ui>, mon: &MonitorInfo, q: &Arc<Queue>) -> Result<Self> {
        let queue = q.clone();
        let win = Win::new(ui, true, move |i| match i {
            Input::Do(c) => queue.push(Item::Prompt(c)),
            Input::Escape | Input::Close => queue.push(Item::Prompt(Cmd::Close)),
            _ => {}
        })?;
        let queue = q.clone();
        let reading = Rc::new(std::cell::Cell::new(false));
        let active = reading.clone();
        win.raw_input(move |msg, w, _| {
            if !active.get() {
                return false;
            }
            let c = match (msg, w) {
                (WM_TIMER, 9876) => Cmd::Tick,
                (WM_KEYDOWN, 32) => Cmd::Play,
                (WM_KEYDOWN, 37) => Cmd::Back,
                (WM_KEYDOWN, 38) => Cmd::Speed(5),
                (WM_KEYDOWN, 40) => Cmd::Speed(-5),
                (WM_KEYDOWN, 39) => Cmd::Play,
                _ => return false,
            };
            queue.push(Item::Prompt(c));
            true
        });
        let book: Book = match std::fs::read(Files::local_dir().join("scripts.json")) {
            Ok(data) => serde_json::from_slice(&data).map_err(|_| {
                windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG)
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
            Err(_) => {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_FAIL,
                ));
            }
        };
        let scale = mon
            .scale
            .min(mon.rect.w as f32 / 560.)
            .min(mon.rect.h as f32 / 500.);
        win.origin(
            mon.rect.x + (mon.rect.w - (544. * scale) as i32) / 2,
            mon.rect.y + (8. * scale) as i32,
            scale,
        );
        let draft = book.scripts.first().cloned().unwrap_or_default();
        let mut p = Self {
            reading,
            win,
            ui: ui.clone(),
            book,
            draft,
            index: 0,
            turn: 1,
            roll: None,
            speed: 35,
            size: 28,
            scale,
            status: "",
            confirm: false,
        };
        p.draw();
        p.win.visible(true);
        p.win.bring();
        Ok(p)
    }
    fn save(&mut self) -> bool {
        let path = Files::local_dir().join("scripts.json");
        let ok = serde_json::to_vec(&self.book)
            .is_ok_and(|data| write_atomic_file(&path, &data).is_ok());
        self.status = if ok {
            t!("Đã lưu", "Saved")
        } else {
            t!("Không lưu được", "Save failed")
        };
        ok
    }
    fn pick(&mut self, i: usize) {
        self.index = i;
        self.draft = self.book.scripts.get(i).cloned().unwrap_or_default();
        self.turn = self.turn.wrapping_add(1);
    }
    fn timer(&self, on: bool) {
        // SAFETY: Cửa sổ riêng còn sống, không truyền callback.
        unsafe {
            if on {
                SetTimer(Some(self.win.hwnd()), 9876, 125, None);
            } else {
                let _ = KillTimer(Some(self.win.hwnd()), 9876);
            }
        }
    }
    fn toggle(&mut self) -> Result<()> {
        let Some(r) = &mut self.roll else {
            return Ok(());
        };
        if r.since.is_some() || r.meter.is_some() {
            r.pause(self.speed);
            r.meter = None;
            self.timer(false);
            return Ok(());
        }
        if self.book.voice {
            // SAFETY: COM đã khởi tạo trên luồng giao diện, chỉ đọc đỉnh âm lượng.
            unsafe {
                let devices: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                r.meter = Some(
                    devices
                        .GetDefaultAudioEndpoint(eCapture, eConsole)?
                        .Activate(CLSCTX_ALL, None)?,
                );
            }
            r.last_sound = Instant::now();
        }
        r.play(&self.ui, self.speed)?;
        self.timer(true);
        Ok(())
    }
    pub fn handle(&mut self, c: Cmd) -> bool {
        use Cmd::*;
        if !matches!(c, Delete | Tick) {
            self.confirm = false;
        }
        match c {
            Close => return false,
            Name(s) => {
                pilune_ui::text::forget_text(&self.draft.name);
                self.draft.name = s;
                self.status = "";
            }
            Body(s) => {
                pilune_ui::text::forget_text(&self.draft.body);
                self.draft.body = s;
                self.status = "";
            }
            Pick(i) => self.pick(i),
            New => self.pick(self.book.scripts.len()),
            Delete if !self.confirm => self.confirm = true,
            Delete if self.index < self.book.scripts.len() => {
                let old = self.book.scripts.remove(self.index);
                if self.save() {
                    self.pick(0);
                } else {
                    self.book.scripts.insert(self.index, old);
                }
                self.confirm = false;
            }
            Delete => {}
            Save | Start => {
                if self.draft.body.trim().is_empty() {
                    self.status = t!("Hãy nhập kịch bản", "Enter a script");
                } else {
                    if self.draft.name.trim().is_empty() {
                        self.draft.name = self.draft.body.trim().chars().take(24).collect();
                        self.turn += 1;
                    }
                    if self.index == self.book.scripts.len() {
                        self.book.scripts.push(self.draft.clone())
                    } else {
                        self.book.scripts[self.index] = self.draft.clone()
                    }
                    if self.save() && c == Start {
                        match Roll::new(&self.ui, &self.draft.body, self.size, self.scale) {
                            Ok(r) => {
                                self.roll = Some(r);
                                if self.toggle().is_err() {
                                    self.roll = None;
                                    self.status =
                                        t!("Không mở được micro", "Microphone unavailable");
                                }
                            }
                            Err(_) => {
                                self.status =
                                    t!("Hãy chia kịch bản ngắn hơn", "Split into shorter scripts")
                            }
                        }
                    }
                }
            }
            Share => {
                self.book.share = !self.book.share;
                self.save();
            }
            Voice => {
                self.book.voice = !self.book.voice;
                self.save();
            }
            Edit => {
                self.roll = None;
                self.timer(false);
                self.turn += 1;
            }
            Play => {
                if self.toggle().is_err() {
                    self.roll = None;
                    self.status = t!("Không mở được micro", "Microphone unavailable");
                }
            }
            Tick => {
                let Some(r) = &mut self.roll else { return true };
                if r.since.is_some_and(|at| {
                    r.pos + at.elapsed().as_secs_f32() * self.speed as f32 >= r.end
                }) {
                    r.pause(self.speed);
                    r.meter = None;
                    self.timer(false);
                } else {
                    if let Some(m) = &r.meter {
                        // SAFETY: Interface thuộc luồng hiện tại, thả ngay khi dừng.
                        if unsafe { m.GetPeakValue() }.unwrap_or_default() > 0.018 {
                            r.last_sound = Instant::now();
                        }
                        let talk = r.last_sound.elapsed() < Duration::from_millis(700);
                        if !talk && r.since.is_some() {
                            r.pause(self.speed)
                        } else if talk && r.since.is_none() {
                            let _ = r.play(&self.ui, self.speed);
                        }
                    }
                    return true;
                }
            }
            Back | Speed(_) | Size(_) => {
                let Some(r) = &mut self.roll else { return true };
                let running = r.since.is_some();
                r.pause(self.speed);
                match c {
                    Back => r.pos = 0.,
                    Speed(d) => self.speed = (self.speed + d).clamp(10, 120),
                    Size(d) => {
                        let size = (self.size + d).clamp(18, 48);
                        if let Ok(mut next) =
                            Roll::new(&self.ui, &self.draft.body, size, self.scale)
                        {
                            next.pos = r.pos / r.end * next.end;
                            next.meter = r.meter.take();
                            *r = next;
                            self.size = size;
                            self.turn += 1;
                        }
                    }
                    _ => {}
                }
                r.pause(self.speed);
                if running {
                    let _ = r.play(&self.ui, self.speed);
                }
            }
        }
        self.draw();
        true
    }
    fn draw(&mut self) {
        if self.win.private_capture(!self.book.share).is_err()
            && !self.book.share
        {
            self.status = t!(
                "Không ẩn được khi chia sẻ",
                "Capture protection unavailable"
            );
            self.roll = None;
            self.timer(false);
        }
        self.reading.set(self.roll.is_some());
        self.win.set(vec![self.frame()]);
    }
    pub(super) fn refresh_theme(&self) {
        self.win.set(vec![self.frame()]);
    }

    fn frame(&self) -> Frame<Cmd> {
        use Cmd::*;
        let (content, height) = if let Some(r) = &self.roll {
            let mut surf = Surface::cover(self.turn as u64, Some(r.brush.clone()));
            surf.edge_fade = true;
            surf.vertical_fade = true;
            let active = r.since.is_some() || r.meter.is_some();
            (
                col([
                    surface(surf, 520., 160.).bg(Color::rgb(0x191a20)).key(Key::of("roll"), Motion::Jump),
                    row([
                        button(t!("Sửa", "Edit"), Edit),
                        button(t!("Từ đầu", "Restart", "start over"), Back),
                        button(
                            if active {
                                t!("Dừng", "Pause")
                            } else {
                                t!("Phát", "Play")
                            },
                            Play,
                        ),
                        space(),
                        button("−", Speed(-5)),
                        text(pilune_core::tf!("Tốc độ {}", "Speed {}", self.speed), 13., 500),
                        button("+", Speed(5)),
                        button("A−", Size(-2)),
                        button("A+", Size(2)),
                        button("×", Close),
                    ])
                    .align(Align::Center)
                    .gap(6.),
                ])
                .gap(8.),
                224.,
            )
        } else {
            let mut list = vec![button(t!("Bản mới", "New script"), New)];
            for (i, s) in self.book.scripts.iter().enumerate() {
                let item = button(&s.name, Pick(i));
                list.push(if i == self.index { item.bg(WHITE.alpha(0.24)) } else { item });
            }
            let check = |yes: bool, label: &str, c| {
                button(&format!("{} {label}", if yes { "✓" } else { "○" }), c)
            };
            (
                col([
                    row([
                        icon("f-document", 18.),
                        text(t!("Nhắc lời", "Teleprompter"), 17., 600),
                        space(),
                        text(self.status, 12., 500),
                        button("×", Close),
                    ])
                    .gap(8.)
                    .align(Align::Center),
                    row([
                        col(list)
                            .gap(5.)
                            .w(Len::Px(134.))
                            .h(Len::Px(262.))
                            .key(Key::of("scripts"), Motion::Jump)
                            .scroll(),
                        col([
                            field(
                                t!("Tên kịch bản", "Title"),
                                &self.draft.name,
                                1,
                                self.turn,
                                Name,
                            ),
                            field(
                                t!("Dán hoặc gõ kịch bản…", "Paste or type a script…"),
                                &self.draft.body,
                                10,
                                self.turn,
                                Body,
                            ),
                            text(
                                t!(
                                    "Shift + Enter để xuống dòng",
                                    "Shift + Enter for a new line"
                                ),
                                12.,
                                450,
                            ),
                        ])
                        .gap(8.)
                        .grow(),
                    ])
                    .gap(10.),
                    row([
                        check(
                            !self.book.share,
                            t!("Ẩn khi chia sẻ màn hình", "Hide during screen sharing"),
                            Share,
                        ),
                        check(
                            self.book.voice,
                            t!("Dừng khi tôi ngừng nói", "Pause when I stop speaking"),
                            Voice,
                        ),
                    ])
                    .gap(8.),
                    row([
                        button(
                            if self.confirm {
                                t!("Xác nhận xoá", "Confirm delete")
                            } else {
                                t!("Xoá", "Delete")
                            },
                            Delete,
                        ),
                        space(),
                        button(t!("Lưu", "Save"), Save),
                        row([text(t!("Bắt đầu", "Start"), 13., 600).color(BLACK)])
                            .pad(12., 7., 12., 7.)
                            .bg(if self.ui.light() { pilune_core::color::LIGHT_INK } else { WHITE })
                            .hover(WHITE.alpha(0.85))
                            .radius(9.)
                            .button(t!("Bắt đầu", "Start"), Start),
                    ])
                    .gap(8.),
                ])
                .gap(10.),
                414.,
            )
        };
        let mut content = content;
        let bg = if self.ui.light() {
            crate::frames::light_content(&mut content);
            Color::rgb(0xf2f4f8)
        } else {
            Color::rgb(0x191a20)
        };
        Frame {
            id: Key::of("prompt"),
            rect: RectF {
                x: 0.,
                y: 0.,
                w: 544.,
                h: height,
            },
            radius: [18.; 4],
            fill: Fill::Color(bg),
            shadow: Shadow::None,
            background_opacity: 1.,
            opacity: 1.,
            from: None,
            into: None,
            content: content.pad(12., 12., 12., 12.),
            enter: None,
            leave: None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_scripts() {
        let mut b = Book::default();
        assert!(!b.voice && !b.share);
        b.scripts.push(Script {
            name: "Demo".into(),
            body: "Một\nHai".into(),
        });
        let data = serde_json::to_vec(&b).unwrap();
        let mut copy: Book = serde_json::from_slice(&data).unwrap();
        assert_eq!(copy.scripts[0].body, "Một\nHai");
        copy.scripts[0].name = "Demo 2".into();
        copy.scripts.remove(0);
        assert!(copy.scripts.is_empty());
    }
    #[test]
    #[ignore = "Dựng ảnh mẫu và đo trong cửa sổ ẩn"]
    fn preview() {
        fn measure(label: &str, mut tick: impl FnMut()) {
            use windows::Win32::{
                Foundation::FILETIME,
                System::Threading::{GetCurrentProcess, GetProcessTimes},
            };
            let cpu = || {
                let mut a = FILETIME::default();
                let mut b = a;
                let mut k = a;
                let mut u = a;
                // SAFETY: Đo tiến trình thử hiện tại, bốn vùng ghi độc lập.
                unsafe {
                    GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap();
                }
                let ticks =
                    |x: FILETIME| (u64::from(x.dwHighDateTime) << 32) + u64::from(x.dwLowDateTime);
                ticks(k) + ticks(u)
            };
            let start = cpu();
            let at = Instant::now();
            for _ in 0..24 {
                std::thread::sleep(Duration::from_millis(125));
                tick();
                // SAFETY: Chỉ xử lý tin của luồng thử, không chạm cửa sổ của người dùng.
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
            }
            let bytes = pilune_platform::snap::process_memory_bytes();
            println!(
                "{label}: private={} working={} cpu={:.3}%",
                bytes.0,
                bytes.1,
                (cpu() - start) as f64 / 100000. / at.elapsed().as_secs_f64()
            );
        }
        let ui = Ui::new().unwrap();

        for pass in 0..3 {
            let win = Win::new(&ui, true, |_| {}).unwrap();
            let mut p=Prompt{reading:Default::default(),win,ui:ui.clone(),book:Book::default(),draft:Script{name:"Bản tin".into(),body:"Chào buổi sáng! Hôm nay, chúng ta cùng tìm hiểu cách chuẩn bị cho một buổi thuyết trình. ".repeat(5)},index:0,turn:1,roll:None,speed:35,size:28,scale:1.,status:"",confirm:false};
            p.book.scripts.push(p.draft.clone());
            let path = std::path::PathBuf::from(std::env::var_os("PILUNE_PREVIEW").unwrap());
            std::fs::create_dir_all(&path).unwrap();
            let save = |frame: Frame<Cmd>, name: &str| {
                let node = frame
                    .content
                    .size(frame.rect.w, frame.rect.h)
                    .fill(frame.fill)
                    .radius(18.);
                let laid = pilune_ui::layout(ui.ink(), &node, frame.rect.w, frame.rect.h);
                pilune_ui::save_png(
                    &pilune_ui::paint(ui.ink(), &node, &laid, 1.),
                    &path.join(name),
                )
                .unwrap();
            };
            if pass == 0 {
                save(p.frame(), "editor.png");
                measure("editor", || {});
            }
            p.roll = Some(Roll::new(&ui, &p.draft.body, 28, 1.).unwrap());
            p.roll.as_mut().unwrap().play(&ui, 35).unwrap();
            if pass == 0 {
                let mut frame = p.frame();
                let Kind::Col(children) = &mut frame.content.kind else {
                    unreachable!()
                };
                let sample: Node<Cmd> = Node::new(Kind::Text(
                    p.draft.body.clone(),
                    TextStyle {
                        lines: 10,
                        ..TextStyle::new(28., 550)
                    },
                ))
                .size(520., 160.)
                .pad(20., 0., 20., 0.)
                .center();
                let laid = pilune_ui::layout(ui.ink(), &sample, 520., 160.);
                let bitmap = pilune_ui::paint(ui.ink(), &sample, &laid, 1.);
                if let Kind::Surface(s) = &mut children[0].kind {
                    s.preview = Some(pilune_core::data::Pic(Arc::new(bitmap)));
                }
                save(frame, "roll.png");
            }
            p.win.set(vec![p.frame()]);
            measure("playing", || {
                p.handle(Cmd::Tick);
            });
            p.roll.as_mut().unwrap().pause(35);
            assert!(p.roll.as_ref().unwrap().pos >= 100.);
            drop(p);
            measure("closed", || {});
        }
        for _ in 0..5 {
            measure("idle", || {});
        }
    }
}

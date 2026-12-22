use deviceout_i18n::{fill, Lang, Preference};
use deviceout_update::outbox::FeedbackKind;
use nih_plug_egui::egui::{
    self, epaint::TextShape, pos2, Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape,
};

use super::panel::*;
use super::wave::Sound;
use super::{draw, fonts};

const DEVICE_CHIP: Pos2 = pos2(90.0, 428.0);
const RULER_MIDDLE: Pos2 = pos2(500.0, 355.0);
const GEAR: Pos2 = pos2(733.0, 24.0);
const LONG_NAME: &str =
    "扬声器 Realtek High Definition Audio Universal Service 7.1 Surround Output";

struct Stage {
    ctx: egui::Context,
    panel: Panel,
    lang: Lang,
    scale: f32,
    now_s: f64,
    latency_ms: u32,
    device: &'static str,
    status: Status,
    alert: Option<Alert>,
    update: UpdateRow,
    note: String,
    actions: Vec<Action>,
    shapes: Vec<Shape>,
}

fn context(lang: Lang) -> egui::Context {
    let ctx = egui::Context::default();
    fonts::install(&ctx, lang.script());
    egui_extras::install_image_loaders(&ctx);
    ctx
}

impl Stage {
    fn new(lang: Lang, scale: f32) -> Self {
        let mut stage = Self {
            ctx: context(lang),
            panel: Panel::default(),
            lang,
            scale,
            now_s: 0.0,
            latency_ms: 200,
            device: "S82",
            status: Status::Running,
            alert: None,
            update: UpdateRow {
                text: fill(lang.strings().up_to_date, &[("version", "1.2.1")]),
                tip: None,
                button: UpdateButton::Check,
            },
            note: String::new(),
            actions: Vec::new(),
            shapes: Vec::new(),
        };
        stage.wait(0.1);
        stage
    }

    fn reopen(&mut self) {
        self.ctx = context(self.lang);
        self.panel.reopen(false);
        self.now_s = 0.0;
        self.wait(0.1);
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.now_s += 0.015;
        let t = self.lang.strings();
        let row = |id: &str, name: &str, maker: &str| DeviceRow {
            id: id.into(),
            name: name.into(),
            maker: maker.into(),
            is_default: id == "2",
        };
        let view = View {
            t,
            preference: Preference::Fixed(self.lang),
            lang: self.lang,
            status: self.status,
            device_id: "1".into(),
            device: self.device.into(),
            devices: vec![
                row("1", self.device, "NVIDIA High Definition Audio"),
                row("2", LONG_NAME, "2- Realtek(R) Audio"),
            ],
            latency_ms: self.latency_ms,
            floor_ms: 97,
            ceiling_ms: 1_000,
            period_ms: 10.0,
            queue_periods: 4,
            queue_steps: &[1, 2, 3, 4],
            exclusive: true,
            alert: self.alert.clone(),
            format: fill(
                t.mix_format,
                &[
                    ("rate", "192000"),
                    ("channels", "2"),
                    ("sample", t.sample_f32),
                ],
            ),
            telemetry: true,
            update: self.update.clone(),
            feedback_in_app: true,
            feedback_note: self.note.clone(),
            feedback_busy: false,
            sound: Sound {
                now_s: self.now_s,
                heard_s: self.now_s - 0.2,
                host: &|_| Some((-0.5, 0.5)),
                device: &|_| Some((-0.5, 0.5)),
                gaps: vec![(self.now_s - 4.0, 0.09)],
            },
        };
        let viewport = egui::ViewportInfo {
            native_pixels_per_point: Some(self.scale),
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            time: Some(self.now_s),
            viewports: [(egui::ViewportId::ROOT, viewport)].into_iter().collect(),
            events,
            ..Default::default()
        };
        let (panel, actions) = (&mut self.panel, &mut self.actions);
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| actions.extend(panel.show(ui, &view)));
        });
        self.shapes = output.shapes.into_iter().map(|s| s.shape).collect();
    }

    fn wait(&mut self, seconds: f64) {
        let until = self.now_s + seconds;
        while self.now_s < until {
            self.frame(Vec::new());
        }
    }

    fn point(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
    }

    fn press(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    fn click(&mut self, at: Pos2) {
        self.press(at, true);
        self.press(at, false);
    }

    fn place(&self, text: &str) -> Pos2 {
        let texts = self.top_texts();
        let found = texts.iter().rev().find(|t| t.galley.job.text == text);
        let found = found.unwrap_or_else(|| panic!("{text:?} is not on screen"));
        bounds(found).center()
    }

    fn click_text(&mut self, text: &str) {
        self.click(self.place(text));
    }

    fn key(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn wheel(&mut self, lines: f32) {
        self.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, lines),
            modifiers: Modifiers::NONE,
        }]);
    }

    fn latencies(&self) -> Vec<u32> {
        self.actions
            .iter()
            .filter_map(|a| match a {
                Action::Latency(ms) => Some(*ms),
                _ => None,
            })
            .collect()
    }

    fn shows(&self, text: &str) -> bool {
        self.top_texts().iter().any(|t| t.galley.job.text == text)
    }

    fn top_texts(&self) -> Vec<TextShape> {
        let mut flat = Vec::new();
        for shape in &self.shapes {
            flatten(shape, &mut flat);
        }
        let covers = |s: &&Shape| match s {
            Shape::Rect(r) => {
                r.fill == draw::SHEET && r.rect.width() > 100.0 || r.fill == draw::FLOAT
            }
            _ => false,
        };
        let top = flat.iter().rposition(covers).unwrap_or(0);
        flat[top..]
            .iter()
            .filter_map(|s| match s {
                Shape::Text(text) if text.opacity_factor > 0.0 => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

fn flatten<'a>(shape: &'a Shape, into: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(s, into)),
        other => into.push(other),
    }
}

fn bounds(text: &TextShape) -> Rect {
    text.galley.rect.translate(text.pos.to_vec2())
}

fn check_texts(stage: &Stage, scene: &str) {
    let texts = stage.top_texts();
    let window = Rect::from_min_size(Pos2::ZERO, WINDOW).shrink(8.0);
    let place = format!("{} {}x {scene}", stage.lang.tag(), stage.scale);
    for (i, text) in texts.iter().enumerate() {
        let (words, area) = (&text.galley.job.text, bounds(text));
        assert!(
            window.contains_rect(area),
            "{place}: {words:?} leaves the window at {area:?}"
        );
        let device = words.starts_with(LONG_NAME) || words == stage.device;
        assert!(!text.galley.elided || device, "{place}: {words:?} is cut");
        for other in &texts[i + 1..] {
            let shared = area.intersect(bounds(other));
            assert!(
                shared.width() < 1.0 || shared.height() < 3.0,
                "{place}: {words:?} runs into {:?}",
                other.galley.job.text
            );
        }
    }
}

fn check_every_scene(lang: Lang) {
    let t = lang.strings();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut stage = Stage::new(lang, scale);
        for (status, device) in [
            (Status::NoSignal, "S82"),
            (Status::Reconnecting, LONG_NAME),
            (Status::Running, t.saved_device_unavailable),
        ] {
            (stage.status, stage.device, stage.latency_ms) = (status, device, 1_000);
            stage.wait(1.0);
            check_texts(&stage, "main");
        }
        stage.device = "S82";

        let raise = raise_latency(t, 800, 1_000);
        let widen = raise_device_buffer(t, 3, &[1, 2, 3, 4], 10.0);
        for (text, action) in [
            (t.dropout_detected, raise),
            (t.dropout_detected, widen),
            (t.fault_device_not_found, None),
            (t.exclusive_not_allowed, None),
            (t.exclusive_bad_format, None),
            (t.feedback_on_github, None),
            (t.update_elevated_tip, None),
        ] {
            stage.alert = Some(Alert {
                tone: draw::AMBER,
                text: text.into(),
                action,
                dismiss: true,
            });
            stage.wait(0.5);
            check_texts(&stage, text);
        }
        stage.alert = None;

        for value in [stage.device, t.mode_exclusive] {
            stage.wait(0.3);
            stage.click_text(value);
            stage.wait(0.3);
            check_texts(&stage, value);
            stage.key(Key::Escape);
        }

        stage.click(GEAR);
        for (text, tip) in [
            (t.update_elevated.to_string(), Some(t.update_elevated_tip)),
            (t.update_manual.to_string(), Some(t.update_manual_tip)),
            (t.check_failed.to_string(), Some(t.check_failed_tip)),
            (t.checking_status.to_string(), None),
            (
                fill(t.update_available, &[("version", "10.20.30")]),
                Some(t.update_elevated_tip),
            ),
        ] {
            stage.update = UpdateRow {
                text,
                tip: tip.map(Into::into),
                button: UpdateButton::Check,
            };
            stage.wait(0.5);
            check_texts(&stage, "settings");
        }
        stage.click_text(lang.native_name());
        stage.wait(0.5);
        check_texts(&stage, "languages");
        stage.key(Key::Escape);
        stage.wait(0.2);

        stage.click_text(t.report_bug);
        for note in [t.saved_will_retry, t.feedback_queue_full, t.sending] {
            stage.note = note.into();
            stage.wait(0.5);
            check_texts(&stage, "feedback");
        }
        stage.click_text(t.feature_request);
        stage.wait(0.5);
        check_texts(&stage, "feature request");
    }
}

macro_rules! texts_fit {
    ($($name:ident: $lang:ident,)*) => {$(
        #[test]
        fn $name() {
            check_every_scene(Lang::$lang);
        }
    )*};
}

texts_fit! {
    english_fits: En,
    simplified_chinese_fits: ZhHans,
    traditional_chinese_fits: ZhHant,
    japanese_fits: Ja,
    korean_fits: Ko,
    german_fits: De,
    french_fits: Fr,
    spanish_fits: Es,
    portuguese_fits: PtBr,
    russian_fits: Ru,
    thai_fits: Th,
}

fn stage() -> Stage {
    Stage::new(Lang::En, 1.0)
}

#[test]
fn dragging_the_ruler_asks_for_one_latency_at_the_end() {
    let mut stage = stage();
    stage.press(RULER_MIDDLE, true);
    for x in 500..560 {
        stage.point(pos2(x as f32, 355.0));
    }
    assert!(stage.latencies().is_empty());

    stage.press(pos2(560.0, 355.0), false);
    stage.wait(0.5);
    let asked = stage.latencies();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!((500..540).contains(&asked[0]), "{asked:?}");
}

#[test]
fn wheel_steps_are_gathered_into_one_change() {
    let mut stage = stage();
    stage.point(pos2(300.0, 340.0));
    for _ in 0..3 {
        stage.wheel(1.0);
    }
    stage.wheel(-1.0);
    assert!(stage.latencies().is_empty());
    stage.wait(0.5);
    assert_eq!(stage.latencies(), [210]);
}

#[test]
fn arrow_keys_step_the_focused_ruler() {
    let mut stage = stage();
    stage.click(RULER_MIDDLE);
    stage.wait(0.5);
    let from = stage.latencies()[0];
    stage.latency_ms = from;
    stage.key(Key::ArrowRight);
    stage.key(Key::ArrowUp);
    stage.key(Key::ArrowLeft);
    stage.wait(0.5);
    assert_eq!(stage.latencies()[1..], [from + 1]);
}

#[test]
fn the_ruler_tip_leaves_the_alert_readable() {
    let mut stage = stage();
    let alert = "alert";
    stage.alert = Some(Alert {
        tone: draw::AMBER,
        text: alert.into(),
        action: None,
        dismiss: true,
    });
    stage.point(RULER_MIDDLE);
    stage.wait(1.0);
    let place = |text: &str| {
        let texts = stage.top_texts();
        let found = texts.iter().find(|t| t.galley.job.text == text);
        bounds(found.unwrap())
    };
    assert!(place(stage.lang.strings().hint_latency).top() > place(alert).bottom() + 40.0);
}

#[test]
fn a_double_click_goes_back_to_following_the_floor() {
    let mut stage = stage();
    stage.click(RULER_MIDDLE);
    stage.click(RULER_MIDDLE);
    stage.wait(0.5);
    assert_eq!(stage.latencies(), [crate::AUTO_TARGET_MS]);
}

#[test]
fn a_typed_latency_is_kept_within_the_range() {
    for (typed, applied) in [("350", 350), ("30", 97), ("5000", 1_000)] {
        let mut stage = stage();
        stage.click_text("200");
        stage.wait(0.1);
        stage.frame(vec![Event::Text(typed.into())]);
        stage.key(Key::Enter);
        stage.wait(0.1);
        assert_eq!(stage.latencies(), [applied], "{typed}");
    }
}

#[test]
fn escape_leaves_the_latency_alone() {
    let mut stage = stage();
    stage.click_text("200");
    stage.frame(vec![Event::Text("900".into())]);
    stage.key(Key::Escape);
    stage.wait(0.5);
    assert!(stage.actions.is_empty(), "{:?}", stage.actions);
}

#[test]
fn a_chip_opens_and_closes_its_menu() {
    let refresh = Lang::En.strings().refresh_devices;
    let mut stage = stage();
    stage.click(DEVICE_CHIP);
    stage.wait(0.3);
    assert!(stage.shows(refresh));
    stage.click(DEVICE_CHIP);
    stage.wait(0.3);
    assert!(!stage.shows(refresh));

    stage.click(DEVICE_CHIP);
    stage.wait(0.3);
    stage.click(pos2(600.0, 200.0));
    stage.wait(0.3);
    assert!(!stage.shows(refresh));
}

#[test]
fn a_second_click_on_its_button_closes_a_menu() {
    let t = Lang::En.strings();
    for (button, row, in_settings) in [
        ("S82", t.refresh_devices, false),
        ("40 ms", "20 ms", false),
        (t.mode_exclusive, t.mode_shared, false),
        (Lang::En.native_name(), t.follow_system, true),
    ] {
        let mut stage = stage();
        if in_settings {
            stage.click(GEAR);
            stage.wait(0.3);
        }
        let button = stage.place(button);
        for opened in [true, false, true, false] {
            stage.click(button);
            stage.wait(0.3);
            assert_eq!(stage.shows(row), opened, "{row}");
        }
    }
}

#[test]
fn refreshing_keeps_the_device_menu_open_and_picking_closes_it() {
    let refresh = Lang::En.strings().refresh_devices;
    let mut stage = stage();
    stage.click(DEVICE_CHIP);
    stage.wait(0.3);
    stage.click_text(refresh);
    stage.wait(0.6);
    assert!(stage.shows(refresh));

    stage.click(pos2(200.0, 330.0));
    stage.wait(0.3);
    assert!(!stage.shows(refresh));
    assert_eq!(
        stage.actions,
        [Action::RefreshDevices, Action::PickDevice("2".into())]
    );
}

#[test]
fn an_open_dialog_shields_the_controls_below() {
    let mut stage = stage();
    stage.click(GEAR);
    stage.wait(0.3);
    stage.press(pos2(300.0, 340.0), true);
    stage.point(pos2(400.0, 340.0));
    stage.press(pos2(400.0, 340.0), false);
    stage.wheel(1.0);
    stage.wait(0.5);
    assert!(stage.latencies().is_empty(), "{:?}", stage.actions);
}

#[test]
fn raising_the_latency_answers_the_dropout_alert() {
    let t = Lang::En.strings();
    let mut stage = stage();
    stage.alert = Some(Alert {
        tone: draw::AMBER,
        text: t.dropout_detected.into(),
        action: raise_latency(t, 200, 1_000),
        dismiss: true,
    });
    stage.wait(0.3);
    stage.click_text(&fill(t.raise_latency, &[("ms", "240")]));
    assert_eq!(stage.actions, [Action::Latency(240), Action::DismissAlert]);
}

#[test]
fn the_offered_latency_stops_at_the_ceiling() {
    let t = Lang::En.strings();
    let offered = |from| raise_latency(t, from, 1_000).map(|(_, action)| action);
    assert_eq!(offered(96), Some(Action::Latency(120)));
    assert_eq!(offered(200), Some(Action::Latency(240)));
    assert_eq!(offered(900), Some(Action::Latency(1_000)));
    assert_eq!(offered(1_000), None);
}

#[test]
fn feedback_keeps_what_was_typed_and_sends_it_with_its_kind() {
    let t = Lang::En.strings();
    let mut stage = stage();
    stage.click(GEAR);
    stage.wait(0.3);
    stage.click_text(t.report_bug);
    stage.wait(0.5);
    stage.click_text(t.prompt_submit);
    assert!(stage.actions.is_empty());

    stage.click(pos2(300.0, 200.0));
    stage.frame(vec![Event::Text("one ".into())]);
    stage.frame(vec![Event::Text("两个".into())]);
    stage.click_text(t.feature_request);
    stage.wait(0.5);
    stage.reopen();
    stage.click(GEAR);
    stage.wait(0.3);
    stage.click_text(t.feature_request);
    stage.wait(0.5);
    stage.click_text(t.prompt_submit);
    assert_eq!(
        stage.actions,
        [Action::SendFeedback {
            kind: FeedbackKind::Feature,
            message: "one 两个".into(),
            contact: String::new(),
        }]
    );
}

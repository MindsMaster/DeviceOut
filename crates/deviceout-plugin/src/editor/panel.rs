use std::collections::HashMap;

use deviceout_i18n::Lang;
use deviceout_update::outbox::FeedbackKind;
use nih_plug_egui::egui::{self, pos2, vec2, Key, Rect, Ui};

use super::draw;
use super::motion::{Clock, Entrance, Layer, Pose, Tween};

mod card;
mod controls;
mod menu;
mod sheet;
mod stage;
mod view;

use menu::{Menu, MenuKind};
use sheet::Page;
pub(super) use view::*;

pub(super) const WINDOW: egui::Vec2 = vec2(760.0, 480.0);
const CHIPS_LEFT: f32 = 62.0;
const CHIPS_RIGHT: f32 = 698.0;
const SWAP_MS: f32 = 160.0;

const MENU: Entrance = Entrance {
    from: Pose::new(0.0, 6.0, 0.97),
    away: Pose::new(0.0, 4.0, 0.98),
    in_ms: 160.0,
    out_ms: 100.0,
};
const STRIP: Entrance = Entrance {
    from: Pose::new(0.0, 10.0, 1.0),
    away: Pose::new(0.0, 6.0, 1.0),
    in_ms: 200.0,
    out_ms: 120.0,
};
const SHEET: Entrance = Entrance {
    from: Pose::new(0.0, 8.0, 0.97),
    away: Pose::new(0.0, 4.0, 0.98),
    in_ms: 200.0,
    out_ms: 120.0,
};

const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        min: pos2(x, y),
        max: pos2(x + w, y + h),
    }
}

macro_rules! icon {
    ($name:literal) => {
        nih_plug_egui::egui::ImageSource::Bytes {
            uri: concat!("bytes://", $name, ".svg").into(),
            bytes: include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/icons/",
                $name,
                ".svg"
            ))
            .into(),
        }
    };
}
use icon;

#[derive(Debug, Clone, Copy)]
struct Touch {
    hover: Tween<f32>,
    press: Tween<f32>,
}

#[derive(Debug)]
struct Label {
    text: String,
    lang: Lang,
    fresh: Tween<f32>,
    width: Tween<f32>,
}

#[derive(Debug)]
struct Tip {
    id: egui::Id,
    rect: Rect,
    text: String,
    since_s: f64,
}

#[derive(Debug, Clone, Copy)]
struct Draft {
    ms: u32,
    due_s: Option<f64>,
}

#[derive(Debug)]
pub(super) struct Panel {
    reduced_motion: bool,
    clock: Clock,
    seen: bool,
    keyboard: bool,
    asleep: bool,
    menu: Layer<Menu>,
    strip: Layer<Alert>,
    sheet: Layer<()>,
    shade: Tween<f32>,
    page: Page,
    page_fade: Tween<f32>,
    sheet_height: Tween<f32>,
    highlight: Option<(Tween<[f32; 4]>, Tween<f32>)>,
    refresh_turn: Tween<f32>,
    arrows: HashMap<MenuKind, Tween<f32>>,
    touches: HashMap<egui::Id, Touch>,
    labels: HashMap<&'static str, Label>,
    tip: Option<Tip>,
    tip_seen: bool,
    shown_ms: f32,
    glide: Option<(f64, f32, u32)>,
    draft: Option<Draft>,
    dragging: bool,
    editing: Option<String>,
    select_all: bool,
    ruler_near: f32,
    ruler_x: f32,
    switch: Tween<f32>,
    tab: Option<Tween<[f32; 2]>>,
    kind: FeedbackKind,
    message: String,
    contact: String,
    actions: Vec<Action>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            clock: Clock::default(),
            seen: false,
            keyboard: false,
            asleep: false,
            menu: Layer::new(MENU),
            strip: Layer::new(STRIP),
            sheet: Layer::new(SHEET),
            shade: Tween::still(0.0),
            page: Page::Settings,
            page_fade: Tween::still(1.0),
            sheet_height: Tween::still(0.0),
            highlight: None,
            refresh_turn: Tween::still(0.0),
            arrows: HashMap::new(),
            touches: HashMap::new(),
            labels: HashMap::new(),
            tip: None,
            tip_seen: false,
            shown_ms: 0.0,
            glide: None,
            draft: None,
            dragging: false,
            editing: None,
            select_all: false,
            ruler_near: 0.0,
            ruler_x: 0.0,
            switch: Tween::still(0.0),
            tab: None,
            kind: FeedbackKind::Bug,
            message: String::new(),
            contact: String::new(),
            actions: Vec::new(),
        }
    }
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut Ui, view: &View<'_>) -> Vec<Action> {
        self.tick(ui, view);

        ui.painter().rect_filled(ui.max_rect(), 0.0, draw::BG);
        view.sound.paint(ui);
        self.header(ui, view);
        self.strip(ui, view);
        self.asleep = false;
        self.card(ui, view);
        self.sheet(ui, view);
        self.asleep = false;
        self.menus(ui, view);
        self.tip(ui);
        self.settle_draft(ui);

        std::mem::take(&mut self.actions)
    }

    pub(super) fn anything_open(&self) -> bool {
        self.menu.live().is_some() || self.sheet.live().is_some()
    }

    /// 每次开窗 egui 时间归零
    pub(super) fn reopen(&mut self, reduced_motion: bool) {
        *self = Self {
            reduced_motion,
            message: std::mem::take(&mut self.message),
            contact: std::mem::take(&mut self.contact),
            ..Self::default()
        };
    }

    fn tick(&mut self, ui: &Ui, view: &View<'_>) {
        let now_s = ui.input(|i| i.time);
        self.clock = Clock {
            now_s,
            dt_ms: ((now_s - self.clock.now_s) * 1.0e3).clamp(0.0, 50.0) as f32,
            reduced: self.reduced_motion,
        };
        let clock = self.clock;
        ui.input(|i| {
            if i.pointer.any_pressed() {
                self.keyboard = false;
            } else if i.key_pressed(Key::Tab) {
                self.keyboard = true;
            }
        });

        if !self.seen {
            self.seen = true;
            self.shown_ms = view.latency_ms as f32;
            self.switch = Tween::still(f32::from(view.telemetry));
        }
        self.glide(view);
        match &view.alert {
            Some(alert) => self
                .strip
                .open(alert.clone(), clock, |a, b| a.text == b.text),
            None => self.strip.close(clock),
        }
        if let (Some(live), Some(alert)) = (self.strip.live_mut(), &view.alert) {
            *live = alert.clone();
        }

        if ui.input(|i| i.key_pressed(Key::Escape)) && self.editing.is_none() {
            if self.menu.live().is_some() {
                self.close_menu();
            } else {
                self.close_sheet();
            }
        }
    }
}

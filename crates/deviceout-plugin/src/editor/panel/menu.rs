use std::f32::consts::{PI, TAU};

use deviceout_i18n::{Lang, Preference};
use nih_plug_egui::egui::{self, pos2, Color32, Pos2, Rect, Sense, Ui};

use crate::editor::draw::{self, regular, white, Surface};
use crate::editor::motion::{Ease, Tween};

use super::controls::group;
use super::sheet::{SHEET_PAD, SHEET_WIDTH};
use super::{icon, rect, Action, Panel, View, CHIPS_LEFT, CHIPS_RIGHT};

const MENU_ROW: f32 = 31.0;
const MENU_PAD: f32 = 5.0;
const MENU_BOTTOM: f32 = 406.0;
const MAX_DEVICE_ROWS: usize = 10;
const LANGUAGES: [Lang; 11] = [
    Lang::ZhHans,
    Lang::ZhHant,
    Lang::En,
    Lang::Ja,
    Lang::Ko,
    Lang::De,
    Lang::Fr,
    Lang::Es,
    Lang::PtBr,
    Lang::Ru,
    Lang::Th,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum MenuKind {
    Device,
    Buffer,
    Mode,
    Language,
}

#[derive(Debug, Clone)]
struct MenuRow {
    title: String,
    detail: String,
    note: &'static str,
    picked: bool,
    action: Action,
}

#[derive(Debug, Clone)]
pub(super) struct Menu {
    pub(super) kind: MenuKind,
    rows: Vec<MenuRow>,
    rect: Rect,
    scroll: usize,
}

impl Panel {
    pub(super) fn toggle_menu(&mut self, ui: &Ui, view: &View<'_>, kind: MenuKind, at: Pos2) {
        if self.menu.live().is_some_and(|m| m.kind == kind) {
            self.close_menu();
            return;
        }
        let menu = Menu::new(ui.ctx(), view, kind, at);
        self.close_menu();
        self.highlight = None;
        self.tip = None;
        self.menu.open(menu, self.clock, |a, b| a.kind == b.kind);
    }

    pub(super) fn close_menu(&mut self) {
        self.menu.close(self.clock);
        self.highlight = None;
    }

    pub(super) fn arrow(&mut self, kind: MenuKind) -> f32 {
        let open = self.menu.live().is_some_and(|m| m.kind == kind);
        let turn = self.arrows.entry(kind).or_insert(Tween::still(0.0));
        turn.go(if open { PI } else { 0.0 }, self.clock, 160.0, Ease::Out);
        turn.at(self.clock)
    }

    pub(super) fn menus(&mut self, ui: &mut Ui, view: &View<'_>) {
        if let Some(live) = self.menu.live_mut() {
            live.rows = Menu::rows(view, live.kind);
        }
        let mut picked = None;
        for (menu, pose, live) in self.menu.visible(self.clock) {
            let up = menu.kind == MenuKind::Language;
            let origin = if up {
                pos2(menu.rect.left() + 0.9 * menu.rect.width(), menu.rect.top())
            } else {
                pos2(
                    menu.rect.left() + 0.2 * menu.rect.width(),
                    menu.rect.bottom(),
                )
            };
            let shift = if up { -pose.shift } else { pose.shift };
            let turn = draw::about_point(origin, pose.scale, shift);
            group(ui, pose.alpha, turn, |ui| {
                let chosen = self.menu_body(ui, view, &menu, live);
                picked = picked.take().or(chosen);
            });
        }
        let outside = ui.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let (Some(menu), Some(at)) = (self.menu.live(), outside) {
            let on_owner = self
                .owner_rect(ui, menu.kind)
                .is_some_and(|r| r.contains(at));
            if !menu.rect.contains(at) && !on_owner {
                self.close_menu();
            }
        }
        if let Some(action) = picked {
            if action == Action::RefreshDevices {
                self.refresh_turn = Tween::starting(0.0, TAU, self.clock, 500.0, Ease::Out);
            } else {
                self.close_menu();
            }
            self.actions.push(action);
        }
    }

    fn owner_rect(&self, ui: &Ui, kind: MenuKind) -> Option<Rect> {
        let key = match kind {
            MenuKind::Device => "device",
            MenuKind::Buffer => "buffer",
            MenuKind::Mode => "mode",
            MenuKind::Language => "language",
        };
        ui.ctx()
            .read_response(ui.id().with((key, false)))
            .map(|r| r.rect)
    }

    fn menu_body(
        &mut self,
        ui: &mut Ui,
        view: &View<'_>,
        menu: &Menu,
        live: bool,
    ) -> Option<Action> {
        draw::surface(
            ui.painter(),
            menu.rect,
            &Surface {
                radius: 12.0,
                fill: draw::FLOAT,
                edge: 0.1,
                drop: 8.0,
                blur: 24.0,
                shade: 0.5,
            },
        );
        if live {
            let body = ui.interact(menu.rect, ui.id().with("menu"), Sense::click_and_drag());
            if menu.kind == MenuKind::Device && body.contains_pointer() {
                self.scroll_menu(ui);
            }
        }

        let mut slots: Vec<(Rect, usize)> =
            menu.visible_rows().map(|i| (menu.slot(i), i)).collect();
        let refresh = (menu.kind == MenuKind::Device).then(|| {
            let slot = rect(
                menu.rect.left() + MENU_PAD,
                menu.rect.bottom() - MENU_PAD - MENU_ROW,
                menu.rect.width() - 2.0 * MENU_PAD,
                MENU_ROW,
            );
            slots.push((slot, usize::MAX));
            slot
        });

        let mut chosen = None;
        let mut hovered = None;
        for (slot, i) in &slots {
            if !live {
                break;
            }
            let response = ui.interact(*slot, ui.id().with(("row", menu.kind, i)), Sense::click());
            self.focus_ring(ui, &response, 8.0);
            if response.hovered() {
                hovered = Some((*slot, *i));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                chosen = Some(
                    menu.rows
                        .get(*i)
                        .map_or(Action::RefreshDevices, |row| row.action.clone()),
                );
            }
        }
        if live {
            self.highlight_row(ui, hovered.map(|(slot, _)| slot));
        }

        for i in menu.visible_rows() {
            let lit = hovered.is_some_and(|(_, at)| at == i);
            menu.paint_row(ui, i, lit);
        }
        if let Some(slot) = refresh {
            let line = rect(menu.rect.left(), slot.top() - 6.0, menu.rect.width(), 1.0);
            ui.painter().rect_filled(line, 0.0, white(0.08));
            let lit = hovered.is_some_and(|(_, at)| at == usize::MAX);
            let ink = if lit { Color32::WHITE } else { draw::TEXT_SOFT };
            let turn = self.refresh_turn.at(self.clock);
            let middle = slot.center().y;
            draw::icon(
                ui,
                icon!("refresh"),
                pos2(slot.left() + 18.0, middle),
                16.0,
                ink,
                turn,
            );
            let text = draw::text(ui.ctx(), view.t.refresh_devices, regular(13.0), ink);
            draw::put(ui.painter(), pos2(slot.left() + 36.0, middle), &text);
        }
        chosen
    }

    fn scroll_menu(&mut self, ui: &Ui) {
        let notches: f32 = ui.input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => delta.y,
                    _ => 0.0,
                })
                .sum()
        });
        if notches == 0.0 {
            return;
        }
        if let Some(menu) = self.menu.live_mut() {
            let last = menu.rows.len().saturating_sub(MAX_DEVICE_ROWS);
            menu.scroll = if notches > 0.0 {
                menu.scroll.saturating_sub(1)
            } else {
                (menu.scroll + 1).min(last)
            };
        }
    }

    fn highlight_row(&mut self, ui: &Ui, slot: Option<Rect>) {
        let clock = self.clock;
        match (slot, &mut self.highlight) {
            (Some(slot), Some((place, alpha))) => {
                let to = [slot.left(), slot.top(), slot.width(), slot.height()];
                place.go(to, clock, 100.0, Ease::Out);
                alpha.go(1.0, clock, 100.0, Ease::Out);
            }
            (Some(slot), empty) => {
                let to = [slot.left(), slot.top(), slot.width(), slot.height()];
                let alpha = Tween::starting(0.0, 1.0, clock, 100.0, Ease::Out);
                *empty = Some((Tween::still(to), alpha));
            }
            (None, Some((_, alpha))) => alpha.go(0.0, clock, 100.0, Ease::Out),
            (None, None) => {}
        }
        if let Some((place, alpha)) = &self.highlight {
            let [x, y, w, h] = place.at(clock);
            draw::round_rect(
                ui.painter(),
                rect(x, y, w, h),
                8.0,
                white(0.071 * alpha.at(clock)),
            );
        }
    }
}

impl Menu {
    fn rows(view: &View<'_>, kind: MenuKind) -> Vec<MenuRow> {
        let row = |title: String, picked: bool, action: Action| MenuRow {
            title,
            detail: String::new(),
            note: "",
            picked,
            action,
        };
        match kind {
            MenuKind::Device => view
                .devices
                .iter()
                .map(|d| MenuRow {
                    title: d.name.clone(),
                    detail: d.maker.clone(),
                    note: if d.is_default {
                        view.t.system_default
                    } else {
                        ""
                    },
                    picked: d.id == view.device_id,
                    action: Action::PickDevice(d.id.clone()),
                })
                .collect(),
            MenuKind::Buffer => view
                .queue_steps
                .iter()
                .map(|&n| {
                    row(
                        view.queue_text(n),
                        n == view.queue_periods,
                        Action::Queue(n),
                    )
                })
                .collect(),
            MenuKind::Mode => [false, true]
                .map(|on| {
                    let title = view.mode(on).to_string();
                    row(title, on == view.exclusive, Action::Exclusive(on))
                })
                .into(),
            MenuKind::Language => std::iter::once((Preference::System, view.t.follow_system))
                .chain(LANGUAGES.map(|l| (Preference::Fixed(l), l.native_name())))
                .map(|(p, name)| row(name.into(), p == view.preference, Action::Language(p)))
                .collect(),
        }
    }

    fn new(ctx: &egui::Context, view: &View<'_>, kind: MenuKind, at: Pos2) -> Self {
        let rows = Self::rows(view, kind);
        let shown = rows.len().min(MAX_DEVICE_ROWS) as f32;
        let above =
            |left: f32, width: f32, height: f32| rect(left, MENU_BOTTOM - height, width, height);
        let list = 2.0 * MENU_PAD + shown * MENU_ROW;
        let rect = match kind {
            MenuKind::Device => above(CHIPS_LEFT, 400.0, list + 11.0 + MENU_ROW),
            MenuKind::Buffer => above(at.x.min(CHIPS_RIGHT - 130.0), 130.0, list),
            MenuKind::Mode => {
                let widest = rows
                    .iter()
                    .map(|r| draw::width(&draw::text(ctx, &r.title, regular(13.0), draw::TEXT)))
                    .fold(0.0, f32::max);
                let width = (widest + 56.0).max(150.0);
                above(at.x.min(CHIPS_RIGHT - width), width, list)
            }
            MenuKind::Language => rect(
                at.x + SHEET_WIDTH - SHEET_PAD - 340.0,
                at.y + 88.0,
                340.0,
                2.0 * MENU_PAD + 6.0 * MENU_ROW,
            ),
        };
        let picked = rows.iter().position(|r| r.picked).unwrap_or(0);
        let last = rows.len().saturating_sub(MAX_DEVICE_ROWS);
        let scroll = if kind == MenuKind::Device {
            picked.saturating_sub(MAX_DEVICE_ROWS - 1).min(last)
        } else {
            0
        };
        Self {
            kind,
            rows,
            rect,
            scroll,
        }
    }

    fn visible_rows(&self) -> std::ops::Range<usize> {
        if self.kind != MenuKind::Device {
            return 0..self.rows.len();
        }
        let shown = ((self.rect.height() - 2.0 * MENU_PAD - 11.0) / MENU_ROW).round() as usize - 1;
        let first = self.scroll.min(self.rows.len().saturating_sub(shown));
        first..(first + shown).min(self.rows.len())
    }

    fn slot(&self, i: usize) -> Rect {
        let (columns, i) = match self.kind {
            MenuKind::Language => (2, i),
            _ => (1, i - self.visible_rows().start),
        };
        let width = (self.rect.width() - 2.0 * MENU_PAD) / columns as f32;
        rect(
            self.rect.left() + MENU_PAD + width * (i % columns) as f32,
            self.rect.top() + MENU_PAD + MENU_ROW * (i / columns) as f32,
            width,
            MENU_ROW,
        )
    }

    fn paint_row(&self, ui: &Ui, i: usize, lit: bool) {
        let row = &self.rows[i];
        let slot = self.slot(i);
        let middle = slot.center().y;
        let mut right = slot.right() - 10.0;
        if row.picked {
            let at = pos2(right - 8.0, middle);
            draw::icon(ui, icon!("check"), at, 16.0, draw::ACCENT, 0.0);
            right -= 26.0;
        }
        if !row.note.is_empty() {
            let note = draw::text(ui.ctx(), row.note, regular(12.0), draw::TEXT_DIM);
            draw::put_right(ui.painter(), pos2(right, middle), &note);
            right -= draw::width(&note) + 10.0;
        }
        let ink = if lit || row.picked {
            Color32::WHITE
        } else {
            draw::TEXT_SOFT
        };
        let detail = format!(" {}", row.detail);
        let spans = [(row.title.as_str(), ink), (detail.as_str(), draw::TEXT_DIM)];
        let spans = &spans[..if row.detail.is_empty() { 1 } else { 2 }];
        let left = slot.left() + 10.0;
        let text = draw::elided(ui.ctx(), spans, regular(13.0), right - left);
        draw::put(ui.painter(), pos2(left, middle), &text);
    }
}

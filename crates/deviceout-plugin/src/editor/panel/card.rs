use std::sync::Arc;

use nih_plug_egui::egui::{self, pos2, vec2, Color32, Galley, Key, Rect, Response, Sense, Ui};

use crate::editor::draw::{self, medium, regular, white, Surface, Type};
use crate::editor::motion::follow;

use crate::AUTO_TARGET_MS;

use super::controls::group;
use super::menu::MenuKind;
use super::{icon, rect, Action, Draft, Panel, View, CHIPS_LEFT, CHIPS_RIGHT};

const CARD: Rect = rect(50.0, 312.0, 660.0, 148.0);
const MAIN: Rect = rect(50.0, 312.0, 660.0, 96.0);
const RULER: Rect = rect(236.0, 329.0, 452.0, 66.0);
const CHIP_Y: f32 = 428.0;
const TICKS: usize = 88;
const TICKS_PER_MARK: usize = 11;
const COMMIT_AFTER_S: f64 = 0.3;
const GLIDE_MS: f64 = 320.0;

impl Panel {
    pub(super) fn go_to(&mut self, view: &View<'_>, ms: u32) {
        let ms = ms.clamp(view.floor_ms, view.ceiling_ms);
        self.start_glide(view, ms);
        self.draft = None;
        self.actions.push(Action::Latency(ms));
    }

    fn follow_floor(&mut self, view: &View<'_>) {
        self.start_glide(view, view.floor_ms);
        self.draft = None;
        self.actions.push(Action::Latency(AUTO_TARGET_MS));
    }

    pub(super) fn goal(&self, view: &View<'_>) -> u32 {
        self.draft.map_or(view.latency_ms, |d| d.ms)
    }

    pub(super) fn glide(&mut self, view: &View<'_>) {
        let goal = self.goal(view);
        if let Some((start, from, to)) = self.glide {
            let q = (self.clock.now_s - start) * 1.0e3 / GLIDE_MS;
            if q >= 1.0 || self.clock.reduced {
                self.glide = None;
                self.shown_ms = to as f32;
            } else {
                let eased = 1.0 - (1.0 - q as f32).powi(3);
                let to = view.place(to as f32);
                self.shown_ms = view.at_place(from + (to - from) * eased);
            }
        } else if self.draft.is_some() {
            self.shown_ms = goal as f32;
        } else if self.shown_ms != goal as f32 {
            self.start_glide(view, goal);
        }
    }

    pub(super) fn start_glide(&mut self, view: &View<'_>, ms: u32) {
        let from = view.place(self.shown_ms.max(view.floor_ms as f32));
        self.glide = Some((self.clock.now_s, from, ms));
    }

    pub(super) fn nudge(&mut self, view: &View<'_>, ms: f32, due_s: Option<f64>) {
        let ms = (ms.round() as u32).clamp(view.floor_ms, view.ceiling_ms);
        self.glide = None;
        self.shown_ms = ms as f32;
        self.draft = Some(Draft { ms, due_s });
    }

    pub(super) fn settle_draft(&mut self, ui: &Ui) {
        if self.dragging && !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
            if let Some(draft) = &mut self.draft {
                draft.due_s = Some(self.clock.now_s + COMMIT_AFTER_S);
            }
        }
        if let Some(Draft {
            ms,
            due_s: Some(due),
        }) = self.draft
        {
            if self.clock.now_s >= due {
                self.draft = None;
                self.actions.push(Action::Latency(ms));
            }
        }
    }

    pub(super) fn card(&mut self, ui: &mut Ui, view: &View<'_>) {
        draw::surface(
            ui.painter(),
            CARD,
            &Surface {
                radius: 16.0,
                fill: draw::rgba(16.0, 17.0, 19.0, 0.949),
                edge: 0.09,
                drop: 12.0,
                blur: 40.0,
                shade: 0.7,
            },
        );
        let label = draw::text(
            ui.ctx(),
            view.t.heading_target_latency,
            regular(12.0),
            draw::TEXT_DIM,
        );
        draw::put(ui.painter(), pos2(70.0, 336.5), &label);
        self.wheel(ui, view);
        self.number(ui, view);
        self.ruler(ui, view);
        self.chips(ui, view);
    }

    fn wheel(&mut self, ui: &Ui, view: &View<'_>) {
        let over = ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|at| MAIN.contains(at));
        if !over || self.menu.live().is_some() || self.sheet.live().is_some() {
            return;
        }
        let notches: f32 = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => {
                        Some(delta.y.signum())
                    }
                    _ => None,
                })
                .sum()
        });
        if notches != 0.0 {
            let step = if ui.input(|i| i.modifiers.shift) {
                1.0
            } else {
                5.0
            };
            let due = self.clock.now_s + COMMIT_AFTER_S;
            self.nudge(view, self.goal(view) as f32 + notches * step, Some(due));
        }
    }

    fn number(&mut self, ui: &mut Ui, view: &View<'_>) {
        const FONT: Type = Type {
            size: 38.0,
            medium: true,
            spacing: -1.33,
        };
        const LEFT: f32 = 70.0;
        const CENTER_Y: f32 = 366.5;

        let shown = format!("{:.0}", self.shown_ms);
        let text = self.editing.clone().unwrap_or(shown);
        let galley = draw::text(ui.ctx(), &text, FONT, draw::TEXT);
        let width = draw::width(&galley).max(12.0);
        let field = rect(LEFT, CENTER_Y - 21.0, width, 42.0);
        let unit = draw::text(ui.ctx(), "ms", regular(14.0), draw::TEXT_DIM);
        draw::put(ui.painter(), pos2(LEFT + width + 5.0, 375.7), &unit);

        let Some(mut draft) = self.editing.take() else {
            draw::put(ui.painter(), pos2(LEFT, CENTER_Y), &galley);
            let response = ui.interact(field, ui.id().with("number"), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            self.focus_ring(ui, &response, 6.0);
            if response.clicked() || self.keyboard && response.gained_focus() {
                self.editing = Some(text);
                self.select_all = true;
                ui.memory_mut(|m| m.request_focus(ui.id().with("number-field")));
            }
            return;
        };

        let id = ui.id().with("number-field");
        let mut layouter =
            |ui: &Ui, text: &str, _wrap: f32| draw::text(ui.ctx(), text, FONT, draw::TEXT);
        let height = galley.rect.height();
        let area = Rect::from_min_size(
            pos2(LEFT, CENTER_Y - height / 2.0),
            vec2(width + 24.0, height),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut output = egui::TextEdit::singleline(&mut draft)
            .id(id)
            .frame(false)
            .margin(egui::Margin::ZERO)
            .char_limit(4)
            .clip_text(false)
            .desired_width(width + 24.0)
            .layouter(&mut layouter)
            .show(&mut child);
        draft.retain(|c| c.is_ascii_digit());
        if std::mem::take(&mut self.select_all) {
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(draft.chars().count()),
            );
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), id);
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        if output.response.lost_focus() {
            match draft.parse() {
                Ok(ms) => self.go_to(view, ms),
                Err(_) => self.follow_floor(view),
            }
        } else {
            self.editing = Some(draft);
        }
    }

    fn ruler(&mut self, ui: &mut Ui, view: &View<'_>) {
        let id = ui.id().with("ruler");
        let response = ui.interact(RULER, id, Sense::click_and_drag());
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let at = |x: f32| view.at_place((x - RULER.left()) / RULER.width());

        if response.is_pointer_button_down_on() && !self.dragging {
            self.dragging = true;
            response.request_focus();
        }
        if let (true, Some(at_pointer)) = (self.dragging, pointer) {
            if ui.input(|i| i.pointer.primary_down()) {
                self.nudge(view, at(at_pointer.x), None);
            }
        }
        if response.double_clicked() {
            self.dragging = false;
            self.follow_floor(view);
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            });
            let (steps, shift) = ui.input(|i| {
                let count = |key| i.num_presses(key) as f32;
                let up = count(Key::ArrowRight) + count(Key::ArrowUp);
                let down = count(Key::ArrowLeft) + count(Key::ArrowDown);
                (up - down, i.modifiers.shift)
            });
            if steps != 0.0 {
                let step = if shift { 10.0 } else { 1.0 };
                let due = self.clock.now_s + COMMIT_AFTER_S;
                self.nudge(view, self.goal(view) as f32 + steps * step, Some(due));
            }
        }
        if response.hovered() || self.dragging {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            if let Some(at) = pointer {
                self.ruler_x = at.x;
            }
        }
        follow(
            &mut self.ruler_near,
            f32::from(response.hovered() || self.dragging),
            self.clock,
            60.0,
        );
        self.focus_ring(ui, &response, 6.0);
        if !self.dragging {
            self.explain(&response, view.t.hint_latency);
        }

        let painter = ui.painter();
        let place = view.place(self.shown_ms) * TICKS as f32;
        let middle = RULER.top() + 26.0;
        for i in 0..=TICKS {
            let x = RULER.left() + RULER.width() * i as f32 / TICKS as f32;
            let near = self.ruler_near * (-((x - self.ruler_x) / 24.0).powi(2)).exp();
            let height = if i % TICKS_PER_MARK == 0 { 18.0 } else { 12.0 } + near * 9.0;
            let color = if i as f32 <= place {
                ruler_color(i as f32 / TICKS as f32)
            } else {
                white(0.17 + near * 0.3)
            };
            let tick = Rect::from_center_size(pos2(x, middle), vec2(1.5, height));
            draw::round_rect(painter, tick, 0.0, color);
        }
        let x = RULER.left() + RULER.width() * place / TICKS as f32;
        let top = RULER.top();
        draw::round_rect(
            painter,
            rect(x - 4.0, top + 6.0, 8.0, 40.0),
            0.0,
            draw::SHEET,
        );
        draw::round_rect(
            painter,
            rect(x - 1.5, top + 7.0, 3.0, 38.0),
            2.0,
            Color32::WHITE,
        );

        for (ms, align) in [(view.floor_ms, 0.0), (view.ceiling_ms, 1.0)] {
            let text = draw::text(ui.ctx(), &format!("{ms} ms"), regular(11.0), draw::TEXT_DIM);
            let x = RULER.left() + (RULER.width() - draw::width(&text)) * align;
            draw::put(ui.painter(), pos2(x, 387.5), &text);
        }
    }

    fn chips(&mut self, ui: &mut Ui, view: &View<'_>) {
        let ctx = ui.ctx().clone();
        let buffer = view.queue_text(view.queue_periods);
        let mode = view.mode(view.exclusive);
        let mut plain = [
            (
                MenuKind::Buffer,
                "buffer",
                view.t.heading_device_buffer,
                buffer.as_str(),
                view.t.hint_buffer,
            ),
            (
                MenuKind::Mode,
                "mode",
                view.t.heading_mode,
                mode,
                view.t.hint_mode,
            ),
        ]
        .map(|(kind, key, title, value, hint)| {
            let title = draw::text(&ctx, title, regular(13.0), draw::TEXT_DIM);
            let galley = draw::text(&ctx, value, medium(13.0), Color32::PLACEHOLDER);
            let natural = 50.0 + draw::width(&title) + draw::width(&galley);
            let (fresh, width) = self.label(key, view.lang, value, natural);
            (kind, key, Some(title), galley, fresh, width, hint)
        });

        let taken: f32 = plain.iter().map(|chip| chip.5 + 6.0).sum();
        let room = CHIPS_RIGHT - 36.0 - CHIPS_LEFT - taken - 66.0;
        let name = draw::elided(
            &ctx,
            &[(view.device.as_str(), Color32::PLACEHOLDER)],
            medium(13.0),
            room,
        );
        let (fresh, width) =
            self.label("device", view.lang, &view.device, 66.0 + draw::width(&name));
        let device = (
            MenuKind::Device,
            "device",
            None,
            name,
            fresh,
            width.min(room + 66.0),
            view.t.hint_device,
        );

        let mut left = CHIPS_LEFT;
        let [first, second] = &mut plain;
        for chip in [&device, first, second] {
            let (kind, key, title, value, fresh, width, hint) = chip;
            let rect = Rect::from_min_size(pos2(left, CHIP_Y - 15.0), vec2(*width, 30.0));
            left = rect.right() + 6.0;
            let open = self.menu.live().is_some_and(|m| m.kind == *kind);
            let response = self.chip(ui, *kind, key, rect, title.as_ref(), value, *fresh, open);
            if !open {
                self.explain(&response, hint);
            }
            if response.clicked() {
                self.toggle_menu(ui, view, *kind, response.id, rect.left_top());
            }
        }

        let reset = self.icon_button(ui, "reset", pos2(683.0, CHIP_Y), icon!("reset"), 16.0);
        self.explain(&reset, view.t.restore_defaults);
        if reset.clicked() {
            self.close_menu();
            self.draft = None;
            self.start_glide(view, view.floor_ms);
            self.actions.push(Action::RestoreDefaults);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &mut self,
        ui: &mut Ui,
        kind: MenuKind,
        key: &'static str,
        rect: Rect,
        title: Option<&Arc<Galley>>,
        value: &Arc<Galley>,
        fresh: f32,
        open: bool,
    ) -> Response {
        let feel = self.sense(ui, key, rect, 0.97);
        let lit = if open { 1.0 } else { feel.hover };
        let turn = self.arrow(kind);
        let middle = rect.center().y;
        let press = draw::about_point(rect.center(), feel.scale, 0.0);
        group(ui, 1.0, press, |ui| {
            draw::round_rect(ui.painter(), rect, 15.0, white(0.031 + 0.059 * lit));
            draw::hairline_inside(ui.painter(), rect, 15.0, white(0.08));
            let mut x = rect.left() + 11.0;
            match title {
                Some(title) => {
                    draw::put(ui.painter(), pos2(x, middle), title);
                    x += draw::width(title) + 7.0;
                }
                None => {
                    let at = pos2(x + 8.0, middle);
                    draw::icon(ui, icon!("speaker"), at, 16.0, draw::TEXT_DIM, 0.0);
                    x += 23.0;
                }
            }
            let ink = draw::blend(draw::TEXT_CONTROL, Color32::WHITE, lit);
            let clip = Rect::from_x_y_ranges(x - 1.0..=rect.right() - 27.0, rect.y_range());
            let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
            let at = pos2(x, middle + 5.0 * (1.0 - fresh));
            draw::put_inked(&painter, at, value, ink.gamma_multiply(fresh));
            let at = pos2(rect.right() - 17.0, middle);
            draw::icon(ui, icon!("chevron"), at, 16.0, draw::TEXT_DIM, turn);
        });
        self.focus_ring(ui, &feel.response, 15.0);
        feel.response
    }
}

fn ruler_color(p: f32) -> Color32 {
    let (from, to, t) = if p < 0.6 {
        ([255, 109, 74], [255, 154, 107], p / 0.6)
    } else {
        ([255, 154, 107], [255, 217, 176], (p - 0.6) / 0.4)
    };
    let [r, g, b] = from;
    let start = Color32::from_rgb(r, g, b);
    let [r, g, b] = to;
    draw::blend(start, Color32::from_rgb(r, g, b), t)
}

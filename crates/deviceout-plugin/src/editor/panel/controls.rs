use deviceout_i18n::Lang;
use nih_plug_egui::egui::{
    self, emath::TSTransform, pos2, vec2, Color32, ImageSource, Pos2, Rect, Response, Sense,
    Stroke, Ui,
};

use crate::editor::draw::{self, medium, regular, white, Lines, Surface};
use crate::editor::motion::{Ease, Tween};

use super::stage::STRIP_BOTTOM;
use super::{icon, Label, Panel, Tip, Touch, View, SWAP_MS};

const TIP_AFTER_S: f64 = 0.5;

pub(super) struct Feel {
    pub(super) response: Response,
    pub(super) hover: f32,
    pub(super) scale: f32,
}

pub(super) struct Button<'a> {
    pub(super) key: &'static str,
    pub(super) text: &'a str,
    pub(super) right_center: Pos2,
    pub(super) primary: bool,
    pub(super) enabled: bool,
    pub(super) arrow: Option<f32>,
}

impl Panel {
    pub(super) fn sense(
        &mut self,
        ui: &Ui,
        name: impl std::hash::Hash,
        rect: Rect,
        squeeze: f32,
    ) -> Feel {
        let id = ui.id().with((name, self.asleep));
        let reach = if self.asleep { Rect::NOTHING } else { rect };
        let mut response = ui.interact(reach, id, Sense::click());
        response.rect = rect;
        let clock = self.clock;
        let touch = self.touches.entry(id).or_insert(Touch {
            hover: Tween::still(0.0),
            press: Tween::still(0.0),
        });
        let hovered = response.hovered() && self.drag.is_none();
        touch.hover.go(f32::from(hovered), clock, 100.0, Ease::Out);
        if response.is_pointer_button_down_on() {
            touch.press.go(1.0, clock, 80.0, Ease::Out);
        } else {
            touch.press.go(0.0, clock, 160.0, Ease::Out);
        }
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        Feel {
            hover: touch.hover.at(clock),
            scale: 1.0 - (1.0 - squeeze) * touch.press.at(clock),
            response,
        }
    }

    pub(super) fn focus_ring(&self, ui: &Ui, response: &Response, radius: f32) {
        if self.keyboard && response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.expand(2.0),
                radius + 2.0,
                Stroke::new(1.5_f32, draw::ACCENT),
                egui::StrokeKind::Outside,
            );
        }
    }

    pub(super) fn explain(&mut self, response: &Response, text: &str) {
        if !response.hovered() {
            return;
        }
        self.tip_seen = true;
        if self.tip.as_ref().is_none_or(|tip| tip.id != response.id) {
            self.tip = Some(Tip {
                id: response.id,
                rect: response.rect,
                text: text.to_string(),
                since_s: self.clock.now_s,
            });
        }
    }

    pub(super) fn label(
        &mut self,
        key: &'static str,
        lang: Lang,
        text: &str,
        width: f32,
    ) -> (f32, f32) {
        let clock = self.clock;
        let label = self.labels.entry(key).or_insert_with(|| Label {
            text: text.to_string(),
            lang,
            fresh: Tween::still(1.0),
            width: Tween::still(width),
        });
        if label.lang != lang {
            label.lang = lang;
            label.text = text.to_string();
            label.width = Tween::still(width);
        } else if label.text != text {
            label.text = text.to_string();
            label.fresh = Tween::starting(0.0, 1.0, clock, SWAP_MS, Ease::Out);
            label.width.go(width, clock, SWAP_MS, Ease::Out);
        } else if label.width.done(clock) {
            label.width = Tween::still(width);
        }
        (label.fresh.at(clock), label.width.at(clock))
    }

    pub(super) fn icon_button(
        &mut self,
        ui: &mut Ui,
        name: &'static str,
        center: Pos2,
        source: ImageSource<'static>,
        size: f32,
    ) -> Response {
        let rect = Rect::from_center_size(center, vec2(30.0, 30.0));
        let feel = self.sense(ui, name, rect, 0.92);
        let turn = draw::about_point(center, feel.scale, 0.0);
        group(ui, 1.0, turn, |ui| {
            draw::round_rect(ui.painter(), rect, 8.0, white(0.07 * feel.hover));
            let tint = draw::blend(draw::TEXT_DIM, Color32::WHITE, feel.hover);
            draw::icon(ui, source, center, size, tint, 0.0);
        });
        self.focus_ring(ui, &feel.response, 8.0);
        feel.response
    }

    pub(super) fn button(&mut self, ui: &mut Ui, view: &View<'_>, b: Button<'_>) -> Response {
        let galley = draw::text(ui.ctx(), b.text, medium(12.5), Color32::PLACEHOLDER);
        let tail = if b.arrow.is_some() { 22.0 } else { 0.0 };
        let (fresh, width) =
            self.label(b.key, view.lang, b.text, draw::width(&galley) + 24.0 + tail);
        let rect = Rect::from_min_size(
            pos2(b.right_center.x - width, b.right_center.y - 14.0),
            vec2(width, 28.0),
        );
        let feel = self.sense(ui, b.key, rect, 0.97);
        let turn = draw::about_point(rect.center(), feel.scale, 0.0);
        let dim = if b.enabled { 1.0 } else { 0.5 };
        group(ui, dim, turn, |ui| {
            let hover = if b.enabled { feel.hover } else { 0.0 };
            if b.primary {
                let fill = draw::blend(draw::PRIMARY, Color32::WHITE, hover);
                draw::round_rect(ui.painter(), rect, 14.0, fill);
            } else {
                draw::round_rect(ui.painter(), rect, 14.0, white(0.051 + 0.059 * hover));
                draw::hairline_inside(ui.painter(), rect, 14.0, white(0.09));
            }
            let ink = if b.primary {
                draw::BG
            } else {
                draw::blend(draw::TEXT_CONTROL, Color32::WHITE, hover)
            };
            let at = pos2(rect.left() + 12.0, rect.center().y + 5.0 * (1.0 - fresh));
            draw::put_inked(ui.painter(), at, &galley, ink.gamma_multiply(fresh));
            if let Some(turn) = b.arrow {
                let at = pos2(rect.right() - 20.0, rect.center().y);
                draw::icon(ui, icon!("chevron"), at, 16.0, ink, turn);
            }
        });
        self.focus_ring(ui, &feel.response, 14.0);
        feel.response
    }

    pub(super) fn tip(&mut self, ui: &mut Ui) {
        let seen = std::mem::take(&mut self.tip_seen);
        if !seen || self.menu.live().is_some() || self.drag.is_some() {
            self.tip = None;
            return;
        }
        let Some(tip) = &self.tip else {
            return;
        };
        let waited = self.clock.now_s - tip.since_s - TIP_AFTER_S;
        if waited < 0.0 {
            return;
        }
        let fade = if self.clock.reduced {
            1.0
        } else {
            1.0 - (1.0 - (waited / 0.1).min(1.0) as f32).powi(3)
        };
        let text = draw::paragraph(
            ui.ctx(),
            &tip.text,
            regular(12.0),
            draw::TEXT_CONTROL,
            Lines {
                width: 342.0,
                height: 16.8,
                most: usize::MAX,
            },
        );
        let size = vec2(draw::width(&text) + 18.0, text.rect.height() + 10.0);
        let x = (tip.rect.center().x - size.x / 2.0).clamp(8.0, 752.0 - size.x);
        let above = tip.rect.top() - size.y - 8.0;
        let on_strip =
            self.strip.live().is_some() && above < STRIP_BOTTOM && tip.rect.top() > STRIP_BOTTOM;
        let y = if tip.rect.top() > 90.0 && !on_strip {
            above
        } else {
            tip.rect.bottom() + 6.0
        };
        let area = Rect::from_min_size(pos2(x, y), size);
        group(ui, fade, TSTransform::IDENTITY, |ui| {
            draw::surface(
                ui.painter(),
                area,
                &Surface {
                    radius: 8.0,
                    fill: draw::TIP,
                    edge: 0.1,
                    drop: 8.0,
                    blur: 20.0,
                    shade: 1.0,
                },
            );
            draw::put(ui.painter(), pos2(x + 9.0, area.center().y), &text);
        });
    }
}

pub(super) fn group<R>(
    ui: &mut Ui,
    alpha: f32,
    transform: TSTransform,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
    child.multiply_opacity(alpha);
    child.with_visual_transform(transform, add).inner
}

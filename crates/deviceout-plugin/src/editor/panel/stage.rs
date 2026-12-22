use std::f32::consts::{PI, TAU};

use nih_plug_egui::egui::{self, pos2, Align2, Color32, Rect, Sense, Stroke, Ui};

use crate::editor::draw::{self, medium, regular, white, Lines, Surface};
use crate::editor::motion::follow;
use crate::editor::wave::{self, Wave};

use super::controls::{group, Button};
use super::sheet::Page;
use super::{icon, rect, Action, Drag, Panel, Status, View};

const LINK_X: f32 = 150.0;
const LINK_Y: f32 = 78.0;
const LINK_REACH: f32 = 24.0;
const LINK_GRAB: std::ops::Range<f32> = 58.0..250.0;
pub(super) const STRIP_BOTTOM: f32 = 304.0;
pub(super) const DEVICE_SWAP_S: f64 = 0.42;

impl Panel {
    fn device_change(&self) -> f64 {
        self.device_swap
            .as_ref()
            .map_or(1.0, |(start, _)| (self.clock.now_s - start) / DEVICE_SWAP_S)
    }

    pub(super) fn wave(&mut self, ui: &Ui, view: &View<'_>) {
        let q = self.device_change() as f32;
        Wave {
            now_s: self.clock.now_s,
            latency_ms: self.shown_ms,
            px_per_ms: self.px_per_ms,
            lively: self.lively,
            connected: self.connected,
            dip: 1.0 - 0.92 * (PI * q).sin().max(0.0),
        }
        .paint(ui.painter(), view.levels);
    }

    pub(super) fn link(&mut self, ui: &mut Ui, view: &View<'_>) {
        let bounds = rect(0.0, 0.0, wave::WIDTH, wave::HEIGHT);
        let x = LINK_X + self.shown_ms * self.px_per_ms;
        let grip = Rect::from_x_y_ranges(
            x - LINK_REACH..=x + LINK_REACH,
            LINK_GRAB.start..=LINK_GRAB.end,
        );
        let dragging = matches!(self.drag, Some(Drag::Link { .. }));
        if view.status.connected() {
            let response = ui.interact(grip, ui.id().with("link"), Sense::drag());
            if response.hovered() || dragging {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if response.drag_started() || response.is_pointer_button_down_on() && !dragging {
                if let Some(at) = response.interact_pointer_pos() {
                    self.drag = Some(Drag::Link {
                        from_x: at.x,
                        from_ms: self.shown_ms,
                    });
                }
            }
            if let (Some(Drag::Link { from_x, from_ms }), Some(at)) =
                (self.drag, ui.input(|i| i.pointer.latest_pos()))
            {
                if ui.input(|i| i.pointer.primary_down()) {
                    self.nudge(view, from_ms + (at.x - from_x) / self.px_per_ms, None);
                }
            }
            let near = f32::from(response.hovered() || dragging);
            follow(&mut self.link_near, near, self.clock, 60.0);
        } else {
            follow(&mut self.link_near, 0.0, self.clock, 60.0);
        }

        let on = self.connected;
        let near = self.link_near;
        let y = LINK_Y + 0.5;
        let painter = ui.painter().with_clip_rect(bounds);
        let name = draw::text(
            ui.ctx(),
            "DAW",
            medium(12.0),
            Color32::from_rgb(163, 174, 208),
        );
        draw::put_right(&painter, pos2(LINK_X - 12.0, LINK_Y), &name);

        let (start, end) = (LINK_X + 7.0, x - 7.0);
        if end > start {
            painter.line_segment(
                [pos2(start, y), pos2(end, y)],
                Stroke::new(1.0_f32, white(0.28 * on)),
            );
            if on < 1.0 {
                painter.extend(egui::Shape::dashed_line(
                    &[pos2(start, y), pos2(end, y)],
                    Stroke::new(1.0_f32, white(0.28 * (1.0 - on))),
                    2.0,
                    5.0,
                ));
            }
        }
        painter.circle_filled(pos2(LINK_X, y), 3.5, Color32::from_rgb(163, 174, 208));

        if on < 0.99 {
            painter.circle_stroke(
                pos2(x, y),
                3.0,
                Stroke::new(1.0_f32, draw::TEXT_DIM.gamma_multiply(1.0 - on)),
            );
        }
        if on > 0.01 {
            let beam = draw::rgba(255.0, 160.0, 115.0, (0.45 + 0.35 * near) * on);
            painter.add(draw::fading_line(
                pos2(x + 0.5, LINK_Y + 8.0),
                wave::CENTER_Y + 70.0,
                1.0,
                beam,
            ));
            let halo = draw::rgba(255.0, 138.0, 92.0, (0.18 + 0.14 * near) * on);
            painter.circle_filled(pos2(x, y), 8.0 + 3.0 * near, halo);
            painter.circle_filled(pos2(x, y), 4.0, draw::ACCENT.gamma_multiply(on));
        }

        let q = self.device_change();
        let (name, alpha) = match &self.device_swap {
            Some((_, old)) if q < 0.5 => (old.as_str(), (PI * q as f32).cos().abs()),
            Some(_) => (view.device.as_str(), (PI * q as f32).cos().abs()),
            None => (view.device.as_str(), 1.0),
        };
        let ink = if on < 0.5 {
            draw::TEXT_DIM
        } else {
            Color32::from_rgb(255, 195, 163)
        };
        let room = 740.0 - x - 16.0;
        let ink = ink.gamma_multiply(alpha);
        let galley = draw::elided(ui.ctx(), &[(name, ink)], medium(12.0), room);
        draw::put(&painter, pos2(x + 16.0, LINK_Y), &galley);
    }

    pub(super) fn header(&mut self, ui: &mut Ui, view: &View<'_>) {
        draw::icon(
            ui,
            icon!("mark"),
            pos2(30.0, 24.0),
            20.0,
            Color32::WHITE,
            0.0,
        );
        let title = draw::text(ui.ctx(), "DeviceOut", medium(14.0), draw::TEXT);
        draw::put(ui.painter(), pos2(49.0, 24.0), &title);

        let (dot, text) = view.status.look(view.t);
        let galley = draw::text(ui.ctx(), text, regular(12.0), Color32::PLACEHOLDER);
        let (fresh, _) = self.label("status", view.lang, text, 0.0);
        let left = 710.0 - draw::width(&galley);
        let at = pos2(left, 24.0 + 5.0 * (1.0 - fresh));
        draw::put_inked(
            ui.painter(),
            at,
            &galley,
            draw::TEXT_DIM.gamma_multiply(fresh),
        );
        let pulse = if view.status == Status::Reconnecting && !self.clock.reduced {
            0.675
                + 0.325
                    * (self.clock.now_s / 1.6)
                        .fract()
                        .mul_add(f64::from(TAU), 0.0)
                        .cos() as f32
        } else {
            1.0
        };
        ui.painter()
            .circle_filled(pos2(left - 10.0, 24.0), 3.0, dot.gamma_multiply(pulse));

        let settings = self.icon_button(ui, "settings", pos2(733.0, 24.0), icon!("settings"), 18.0);
        self.explain(&settings, view.t.settings);
        if settings.clicked() {
            self.open_page(Page::Settings);
        }
    }

    pub(super) fn strip(&mut self, ui: &mut Ui, view: &View<'_>) {
        for (alert, pose, live) in self.strip.visible(self.clock) {
            self.asleep = !live;
            let ctx = ui.ctx().clone();
            let button = alert.action.as_ref().map(|(text, _)| {
                24.0 + draw::width(&draw::text(&ctx, text, medium(12.5), Color32::WHITE))
            });
            let mut right = 698.0 - 5.0;
            let mut text_right = right;
            if alert.dismiss {
                text_right -= 40.0;
            }
            if let Some(width) = button {
                text_right -= width + 10.0;
            }
            let text = draw::paragraph(
                &ctx,
                &alert.text,
                regular(12.5),
                draw::TEXT_SOFT,
                Lines {
                    width: text_right - 92.0,
                    height: 17.5,
                    most: usize::MAX,
                },
            );
            let height = (text.rect.height() + 8.0).max(38.0);
            let area = rect(62.0, STRIP_BOTTOM - height, 636.0, height);
            let middle = area.center().y;
            let turn = draw::about(area, Align2::CENTER_CENTER, pose.scale, pose.shift);
            group(ui, pose.alpha, turn, |ui| {
                draw::surface(
                    ui.painter(),
                    area,
                    &Surface {
                        radius: 12.0,
                        fill: draw::rgba(23.0, 24.0, 27.0, 0.949),
                        edge: 0.09,
                        drop: 6.0,
                        blur: 20.0,
                        shade: 0.6,
                    },
                );
                ui.painter()
                    .circle_filled(pos2(79.0, middle), 3.0, alert.tone);
                draw::put(ui.painter(), pos2(92.0, middle), &text);
                if alert.dismiss {
                    let at = pos2(right - 15.0, middle);
                    if self
                        .icon_button(ui, "dismiss", at, icon!("close"), 16.0)
                        .clicked()
                    {
                        self.actions.push(Action::DismissAlert);
                    }
                    right -= 40.0;
                }
                if let Some((text, action)) = &alert.action {
                    let go = self.button(
                        ui,
                        view,
                        Button {
                            key: "alert",
                            text,
                            right_center: pos2(right, middle),
                            primary: true,
                            enabled: true,
                            arrow: None,
                        },
                    );
                    if go.clicked() {
                        match action {
                            Action::Latency(ms) => self.go_to(view, *ms),
                            other => self.actions.push(other.clone()),
                        }
                        self.actions.push(Action::DismissAlert);
                    }
                }
            });
        }
    }
}

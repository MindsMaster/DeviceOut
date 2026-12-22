use std::f32::consts::TAU;

use nih_plug_egui::egui::{pos2, Align2, Color32, Ui};

use crate::editor::draw::{self, medium, regular, Lines, Surface};

use super::controls::{group, Button};
use super::sheet::Page;
use super::{icon, rect, Action, Panel, Status, View};

pub(super) const STRIP_BOTTOM: f32 = 304.0;

impl Panel {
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

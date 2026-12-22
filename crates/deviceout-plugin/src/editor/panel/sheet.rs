use std::sync::Arc;

use deviceout_update::outbox::FeedbackKind;
use nih_plug_egui::egui::{self, pos2, vec2, Align2, Color32, Galley, Pos2, Rect, Sense, Ui};

use crate::editor::draw::{self, medium, regular, white, Lines, Surface};
use crate::editor::motion::{Ease, Pose, Tween};
use crate::editor::{AUTHOR_EMAIL, QQ_GROUP};

use super::controls::{group, Button};
use super::menu::MenuKind;
use super::{icon, rect, Action, Link, Panel, UpdateButton, View, SHEET, SWAP_MS, WINDOW};

pub(super) const SHEET_WIDTH: f32 = 520.0;
pub(super) const SHEET_PAD: f32 = 20.0;
const SHEET_HEAD: f32 = 48.0;
const SHEET_ROW: f32 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Settings,
    Feedback,
}

impl Panel {
    pub(in crate::editor) fn settings_shown(&self) -> bool {
        self.sheet.live().is_some() && self.page == Page::Settings
    }

    pub(in crate::editor) fn feedback_shown(&self) -> bool {
        self.sheet.live().is_some() && self.page == Page::Feedback
    }

    pub(in crate::editor) fn sent(&mut self) {
        self.message.clear();
    }

    pub(super) fn open_page(&mut self, page: Page) {
        if self.sheet.live().is_some() && self.page != page {
            self.page_fade = Tween::starting(0.0, 1.0, self.clock, SWAP_MS, Ease::Out);
        }
        self.page = page;
        self.close_menu();
        self.sheet.open((), self.clock, |_, _| true);
    }

    fn open_feedback(&mut self, view: &View<'_>, kind: FeedbackKind) {
        if !view.feedback_in_app {
            self.close_sheet();
            self.actions.push(Action::FeedbackOnGitHub);
            return;
        }
        if self.page != Page::Feedback || self.sheet.live().is_none() {
            self.tab = None;
        }
        self.kind = kind;
        self.open_page(Page::Feedback);
    }

    pub(super) fn close_sheet(&mut self) {
        self.close_menu();
        self.sheet.close(self.clock);
    }

    pub(super) fn sheet(&mut self, ui: &mut Ui, view: &View<'_>) {
        for ((), pose, live) in self.sheet.visible(self.clock) {
            self.asleep = !live;
            if live {
                let blocker = ui.interact(
                    ui.max_rect(),
                    ui.id().with("shade"),
                    Sense::click_and_drag(),
                );
                if blocker.clicked() && self.menu.live().is_none() {
                    self.close_sheet();
                }
                self.shade.go(1.0, self.clock, 160.0, Ease::Out);
            } else {
                self.shade.go(0.0, self.clock, SHEET.out_ms, Ease::In);
            }
            let shade = self.shade.at(self.clock);
            let natural = match self.page {
                Page::Settings => self.settings_height(ui, view),
                Page::Feedback => 322.0,
            };
            if !live || self.sheet_height.at(self.clock) == 0.0 || pose != Pose::REST {
                self.sheet_height = Tween::still(natural);
            } else {
                self.sheet_height.go(natural, self.clock, 200.0, Ease::Out);
            }
            let height = self.sheet_height.at(self.clock);
            let area = Rect::from_center_size((WINDOW / 2.0).to_pos2(), vec2(SHEET_WIDTH, height));
            let turn = draw::about(area, Align2::CENTER_CENTER, pose.scale, pose.shift);
            ui.scope(|ui| {
                ui.multiply_opacity(shade);
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, draw::rgba(5.0, 5.0, 6.0, 0.722));
            });
            group(ui, shade, turn, |ui| {
                draw::surface(
                    ui.painter(),
                    area,
                    &Surface {
                        radius: 16.0,
                        fill: draw::SHEET,
                        edge: 0.11,
                        drop: 16.0,
                        blur: 56.0,
                        shade: 0.8,
                    },
                );
                if live {
                    ui.interact(area, ui.id().with("sheet"), Sense::click_and_drag());
                }
                ui.set_clip_rect(area.expand(1.0));
                ui.multiply_opacity(self.page_fade.at(self.clock));
                match self.page {
                    Page::Settings => self.settings(ui, view, area),
                    Page::Feedback => self.feedback(ui, view, area),
                }
            });
        }
    }

    fn settings_height(&self, ui: &Ui, view: &View<'_>) -> f32 {
        SHEET_HEAD + 3.0 * SHEET_ROW + self.version_height(ui, view) + 56.0
    }

    fn update_tip(&self, ui: &Ui, view: &View<'_>) -> Option<Arc<Galley>> {
        view.update.tip.as_ref().map(|tip| {
            draw::paragraph(
                ui.ctx(),
                tip,
                regular(12.0),
                draw::TEXT_DIM,
                Lines {
                    width: SHEET_WIDTH - 2.0 * SHEET_PAD,
                    height: 18.0,
                    most: usize::MAX,
                },
            )
        })
    }

    fn version_height(&self, ui: &Ui, view: &View<'_>) -> f32 {
        45.0 + self
            .update_tip(ui, view)
            .map_or(0.0, |tip| 14.0 + tip.rect.height())
    }

    fn settings(&mut self, ui: &mut Ui, view: &View<'_>, area: Rect) {
        let t = view.t;
        let ctx = ui.ctx().clone();
        let (left, right) = (area.left() + SHEET_PAD, area.right() - SHEET_PAD);
        let title = draw::text(&ctx, t.settings, medium(14.0), draw::TEXT);
        draw::put(ui.painter(), pos2(left, area.top() + 24.0), &title);
        self.close_button(ui, area);

        let mut top = area.top() + SHEET_HEAD;
        let mut row = |ui: &Ui, name: &str, height: f32, middle: f32| {
            ui.painter()
                .rect_filled(rect(left, top, right - left, 1.0), 0.0, white(0.071));
            let name = draw::text(ui.ctx(), name, regular(13.0), draw::TEXT);
            draw::put(ui.painter(), pos2(left, top + middle), &name);
            let y = top + middle;
            top += height;
            y
        };

        let y = row(ui, t.language, SHEET_ROW, 22.5);
        let arrow = self.arrow(MenuKind::Language);
        let language = self.button(
            ui,
            view,
            Button {
                key: "language",
                text: view.lang.native_name(),
                right_center: pos2(right, y),
                primary: false,
                enabled: true,
                arrow: Some(arrow),
            },
        );
        if language.clicked() {
            self.toggle_menu(ui, view, MenuKind::Language, language.id, area.left_top());
        }

        let y = row(ui, t.usage_stats, SHEET_ROW, 22.5);
        self.telemetry(ui, view, pos2(right, y));

        let y = row(ui, t.heading_format, SHEET_ROW, 22.5);
        let format = draw::text(&ctx, &view.format, regular(13.0), draw::TEXT_DIM);
        draw::put_right(ui.painter(), pos2(right, y), &format);

        let version_top = area.top() + SHEET_HEAD + 3.0 * SHEET_ROW;
        let y = row(ui, t.heading_version, self.version_height(ui, view), 23.0);
        self.version(ui, view, pos2(right, y), left);
        if let Some(tip) = self.update_tip(ui, view) {
            ui.painter()
                .galley(pos2(left, version_top + 43.0), tip, Color32::PLACEHOLDER);
        }

        let y = row(ui, "", 56.0, 28.5);
        self.links(ui, view, pos2(left, y), right);
    }

    fn close_button(&mut self, ui: &mut Ui, area: Rect) {
        let at = pos2(area.right() - 25.0, area.top() + 24.0);
        if self
            .icon_button(ui, "close", at, icon!("close"), 18.0)
            .clicked()
        {
            self.close_sheet();
        }
    }

    fn telemetry(&mut self, ui: &mut Ui, view: &View<'_>, right_center: Pos2) {
        let area = rect(right_center.x - 34.0, right_center.y - 10.0, 34.0, 20.0);
        let feel = self.sense(ui, "telemetry", area, 1.0);
        if feel.response.clicked() {
            self.actions.push(Action::Telemetry(!view.telemetry));
        }
        self.switch
            .go(f32::from(view.telemetry), self.clock, 160.0, Ease::Out);
        let on = self.switch.at(self.clock);
        let fill = draw::blend(white(0.141), draw::SWITCH_ON, on);
        draw::round_rect(ui.painter(), area, 10.0, fill);
        let knob = pos2(area.left() + 10.0 + 14.0 * on, area.center().y);
        ui.painter().circle_filled(knob, 8.0, Color32::WHITE);
        self.focus_ring(ui, &feel.response, 10.0);
    }

    fn version(&mut self, ui: &mut Ui, view: &View<'_>, right_center: Pos2, left: f32) {
        let t = view.t;
        let (text, primary, enabled, action) = match view.update.button {
            UpdateButton::Check => (t.check_updates, false, true, Action::CheckUpdate),
            UpdateButton::Checking => (t.checking, false, false, Action::CheckUpdate),
            UpdateButton::Install => (t.install, true, true, Action::InstallUpdate),
            UpdateButton::Installing => (t.install, true, false, Action::InstallUpdate),
        };
        let button = self.button(
            ui,
            view,
            Button {
                key: "update",
                text,
                right_center,
                primary,
                enabled,
                arrow: None,
            },
        );
        if enabled && button.clicked() {
            self.actions.push(action);
        }
        let title = draw::text(ui.ctx(), t.heading_version, regular(13.0), draw::TEXT);
        let right = button.rect.left() - 12.0;
        let room = right - left - draw::width(&title) - 16.0;
        let (fresh, _) = self.label("update-state", view.lang, &view.update.text, 0.0);
        let ink = draw::TEXT_DIM.gamma_multiply(fresh);
        let state = draw::elided(ui.ctx(), &[(&view.update.text, ink)], regular(13.0), room);
        let at = pos2(right, right_center.y + 5.0 * (1.0 - fresh));
        draw::put_right(ui.painter(), at, &state);
    }

    fn links(&mut self, ui: &mut Ui, view: &View<'_>, left_center: Pos2, right: f32) {
        let t = view.t;
        let qq = format!("{} {}", t.qq_group, QQ_GROUP);
        let links = [
            (Link::GitHub, "github", icon!("github"), "GitHub"),
            (Link::Discord, "discord", icon!("discord"), "Discord"),
            (Link::QqGroup, "qq", icon!("tencentqq"), qq.as_str()),
            (Link::Email, "mail", icon!("mail"), AUTHOR_EMAIL),
        ];
        for (i, (link, key, source, tip)) in links.into_iter().enumerate() {
            let at = left_center + vec2(8.0 + 32.0 * i as f32, 0.0);
            let response = self.icon_button(ui, key, at, source, 16.0);
            self.explain(&response, tip);
            if response.clicked() {
                self.actions.push(Action::Open(link));
            }
        }
        let mut edge = right;
        for (key, text, kind) in [
            ("feature", t.feature_request, FeedbackKind::Feature),
            ("bug", t.report_bug, FeedbackKind::Bug),
        ] {
            let button = self.button(
                ui,
                view,
                Button {
                    key,
                    text,
                    right_center: pos2(edge, left_center.y),
                    primary: false,
                    enabled: true,
                    arrow: None,
                },
            );
            edge = button.rect.left() - 8.0;
            if button.clicked() {
                self.open_feedback(view, kind);
            }
        }
    }

    fn feedback(&mut self, ui: &mut Ui, view: &View<'_>, area: Rect) {
        let t = view.t;
        self.tabs(ui, view, area);
        self.close_button(ui, area);

        let left = area.left() + SHEET_PAD;
        let width = SHEET_WIDTH - 2.0 * SHEET_PAD;
        let is_bug = self.kind == FeedbackKind::Bug;
        let hint = if is_bug {
            t.prompt_describe_bug
        } else {
            t.prompt_describe_feature
        };
        let box_top = area.top() + SHEET_HEAD;
        text_box(
            ui,
            "message",
            rect(left, box_top, width, 170.0),
            &mut self.message,
            hint,
            true,
            !self.asleep,
        );
        text_box(
            ui,
            "contact",
            rect(left, box_top + 178.0, width, 38.0),
            &mut self.contact,
            t.prompt_contact_hint,
            false,
            !self.asleep,
        );

        let y = box_top + 216.0 + 14.0 + 14.0;
        let right = area.right() - SHEET_PAD;
        let ready = !view.feedback_busy && !self.message.trim().is_empty();
        let submit = self.button(
            ui,
            view,
            Button {
                key: "submit",
                text: t.prompt_submit,
                right_center: pos2(right, y),
                primary: true,
                enabled: !view.feedback_busy,
                arrow: None,
            },
        );
        if ready && submit.clicked() {
            self.actions.push(Action::SendFeedback {
                kind: self.kind,
                message: self.message.trim().to_string(),
                contact: self.contact.clone(),
            });
        }
        let cancel = self.button(
            ui,
            view,
            Button {
                key: "cancel",
                text: t.prompt_cancel,
                right_center: pos2(submit.rect.left() - 8.0, y),
                primary: false,
                enabled: true,
                arrow: None,
            },
        );
        if cancel.clicked() {
            self.open_page(Page::Settings);
        }
        let (fresh, _) = self.label("feedback-note", view.lang, &view.feedback_note, 0.0);
        let ink = draw::TEXT_DIM.gamma_multiply(fresh);
        let room = cancel.rect.left() - 8.0 - left;
        let lines = Lines {
            width: room,
            height: 15.0,
            most: 2,
        };
        let note = draw::paragraph(ui.ctx(), &view.feedback_note, regular(12.5), ink, lines);
        draw::put(ui.painter(), pos2(left, y + 5.0 * (1.0 - fresh)), &note);
    }

    fn tabs(&mut self, ui: &mut Ui, view: &View<'_>, area: Rect) {
        let mut x = area.left() + SHEET_PAD - 8.0;
        let top = area.top() + 10.0;
        let tabs = [
            ("tab-bug", FeedbackKind::Bug, view.t.report_bug),
            ("tab-feature", FeedbackKind::Feature, view.t.feature_request),
        ]
        .map(|(key, kind, text)| {
            let galley = draw::text(ui.ctx(), text, medium(13.0), Color32::PLACEHOLDER);
            let slot = rect(x, top, draw::width(&galley) + 24.0, 28.0);
            x = slot.right() + 4.0;
            (key, kind, galley, slot)
        });
        for (_, kind, _, slot) in &tabs {
            if *kind == self.kind {
                let to = [slot.left(), slot.width()];
                let pill = self.tab.get_or_insert(Tween::still(to));
                pill.go(to, self.clock, 180.0, Ease::Out);
            }
        }
        if let Some(pill) = &self.tab {
            let [x, width] = pill.at(self.clock);
            draw::round_rect(ui.painter(), rect(x, top, width, 28.0), 14.0, white(0.09));
        }
        for (key, kind, galley, slot) in tabs {
            let feel = self.sense(ui, key, slot, 1.0);
            let lit = if kind == self.kind { 1.0 } else { feel.hover };
            let ink = draw::blend(draw::TEXT_DIM, Color32::WHITE, lit);
            draw::put_inked(
                ui.painter(),
                pos2(slot.left() + 12.0, slot.center().y),
                &galley,
                ink,
            );
            self.focus_ring(ui, &feel.response, 14.0);
            if feel.response.clicked() {
                self.open_feedback(view, kind);
            }
        }
    }
}

fn text_box(
    ui: &mut Ui,
    name: &'static str,
    area: Rect,
    text: &mut String,
    hint: &str,
    multiline: bool,
    awake: bool,
) {
    let id = ui.id().with(name);
    let focused = ui.memory(|m| m.has_focus(id));
    draw::round_rect(ui.painter(), area, 10.0, draw::BG);
    let edge = if focused { 0.278 } else { 0.09 };
    draw::hairline_inside(ui.painter(), area, 10.0, white(edge));

    let inner = area.shrink2(vec2(12.0, 10.0));
    if awake
        && ui
            .interact(area, id.with("around"), Sense::click())
            .clicked()
    {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if text.is_empty() {
        let hint = draw::elided(
            ui.ctx(),
            &[(hint, draw::TEXT_DIM)],
            regular(13.0),
            inner.width(),
        );
        draw::put(ui.painter(), pos2(inner.left(), inner.top() + 9.4), &hint);
    }
    let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
        let wrap = if multiline { wrap } else { f32::INFINITY };
        let lines = Lines {
            width: wrap,
            height: 18.85,
            most: usize::MAX,
        };
        draw::paragraph(ui.ctx(), text, regular(13.0), draw::TEXT, lines)
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt(name));
    child.set_clip_rect(area.shrink(1.0).intersect(ui.clip_rect()));
    let edit = if multiline {
        egui::TextEdit::multiline(text)
    } else {
        egui::TextEdit::singleline(text)
    }
    .id(id)
    .interactive(awake)
    .frame(false)
    .margin(egui::Margin::ZERO)
    .desired_width(inner.width())
    .layouter(&mut layouter);
    if multiline {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(inner.height())
            .show(&mut child, |ui| ui.add(edit));
    } else {
        child.add(edit);
    }
}

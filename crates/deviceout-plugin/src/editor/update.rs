use std::path::PathBuf;
use std::time::{Duration, Instant};

use deviceout_i18n::{fill, t, Strings};
use deviceout_update::Task;
use nih_plug_egui::egui;

use super::{theme, widgets, EditorUi};

const INSTALL_COOLDOWN: Duration = Duration::from_secs(30);
const VIEW_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Progress {
    view: Option<View>,
    install_started: Option<Instant>,
    busy_since: Option<Instant>,
    seen_attempt: Option<i64>,
}

struct View {
    pending: Option<deviceout_update::PendingManifest>,
    state: deviceout_update::State,
    read_at: Instant,
}

impl View {
    fn read() -> Self {
        Self {
            pending: deviceout_update::pending_ready(),
            state: deviceout_update::load_state(),
            read_at: Instant::now(),
        }
    }
}

fn refresh(state: &mut EditorUi) {
    let stale = state
        .update
        .view
        .as_ref()
        .is_none_or(|v| v.read_at.elapsed() >= VIEW_INTERVAL);
    if stale {
        state.update.view = Some(View::read());
    }
}

pub(super) fn row(ui: &mut egui::Ui, state: &mut EditorUi, bundle: Option<&PathBuf>) {
    let current = env!("CARGO_PKG_VERSION");
    refresh(state);
    let view = state.update.view.take().expect("refreshed above");
    let pending = view.pending.clone();
    let st = view.state.clone();
    state.update.view = Some(view);
    poll_busy(state, pending.is_some(), &st);
    if pending.is_none()
        || state
            .update
            .install_started
            .is_some_and(|t| t.elapsed() >= INSTALL_COOLDOWN)
    {
        state.update.install_started = None;
    }

    let (status, color, tip) = status_text(
        current,
        pending.as_ref(),
        &st,
        state.update.busy_since.is_some(),
        t(),
    );

    let tooltip_width = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_min_height(44.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let checking = state.update.busy_since.is_some();
        let action = if checking {
            t().checking
        } else {
            t().check_updates
        };
        let action_w = button_width(ui, action);
        let install_w = if pending.is_some() {
            button_width(ui, t().install) + 8.0
        } else {
            0.0
        };
        let left_w = (ui.available_width() - action_w - install_w).max(48.0);

        ui.allocate_ui_with_layout(
            egui::Vec2::new(left_w, 30.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(left_w);
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(10.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, color);
                let label = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&status)
                            .size(11.5)
                            .color(theme::TEXT_DIM),
                    )
                    .truncate(),
                );
                if let Some(tip) = tip {
                    label.on_hover_ui(|ui| {
                        ui.set_max_width(tooltip_width);
                        ui.add(egui::Label::new(tip).wrap());
                    });
                }
            },
        );

        ui.add_enabled_ui(!checking, |ui| {
            if widgets::outline_button(ui, action).clicked() {
                state.update.seen_attempt = st.last_attempt;
                state.update.busy_since = Some(Instant::now());
                state.update.view = None;
                spawn_check_now(bundle);
            }
        });
        if pending.is_some() {
            ui.add_enabled_ui(state.update.install_started.is_none(), |ui| {
                if widgets::primary_button(ui, t().install).clicked() {
                    state.update.install_started = Some(Instant::now());
                    state.update.view = None;
                    deviceout_update::spawn_updater(&Task::ApplyPending);
                }
            });
        }
    });
}

fn button_width(ui: &egui::Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(12.5),
            theme::TEXT,
        )
        .size()
        .x
        + 24.0
}

fn spawn_check_now(bundle: Option<&PathBuf>) {
    if let Some(path) = bundle {
        deviceout_update::spawn_updater(&Task::Check {
            bundle: path.clone(),
            now: true,
        });
    }
}

fn poll_busy(state: &mut EditorUi, has_pending: bool, st: &deviceout_update::State) {
    let Some(started) = state.update.busy_since else {
        return;
    };
    let elapsed = started.elapsed();
    let ran = st.last_attempt.is_some() && st.last_attempt != state.update.seen_attempt;
    let finished = has_pending
        || (ran && st.last_error.is_some())
        || (ran
            && st
                .last_check
                .zip(st.last_attempt)
                .is_some_and(|(check, attempt)| check >= attempt));
    if (finished && elapsed >= Duration::from_millis(400)) || elapsed >= Duration::from_secs(60) {
        state.update.busy_since = None;
    }
}

pub(super) fn status_text(
    current: &str,
    pending: Option<&deviceout_update::PendingManifest>,
    st: &deviceout_update::State,
    busy: bool,
    t: &Strings,
) -> (String, egui::Color32, Option<String>) {
    if busy {
        return (t.checking_status.into(), theme::TEXT_DIM, None);
    }
    if let Some(pending) = pending {
        return (
            fill(t.update_ready, &[("version", &pending.version)]),
            theme::AMBER,
            Some(t.update_ready_tip.into()),
        );
    }
    if st.last_install_error.is_some() {
        return (
            t.install_failed.into(),
            theme::RED,
            Some(t.install_failed_tip.into()),
        );
    }
    if st.last_error.is_some() {
        return (
            t.check_failed.into(),
            theme::RED,
            Some(t.check_failed_tip.into()),
        );
    }
    if let Some(latest) = st.last_latest.as_deref() {
        match deviceout_update::cmp_latest(latest, current) {
            deviceout_update::Cmp::Newer => {
                return (
                    fill(t.update_available, &[("version", latest)]),
                    theme::AMBER,
                    None,
                );
            }
            deviceout_update::Cmp::EqualOrOlder => {
                return (
                    fill(t.up_to_date, &[("version", current)]),
                    theme::TEXT_DIM,
                    None,
                );
            }
            deviceout_update::Cmp::Invalid => {}
        }
    }
    (format!("v{current}"), theme::TEXT_DIM, None)
}

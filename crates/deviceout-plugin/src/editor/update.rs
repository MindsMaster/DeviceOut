use std::path::PathBuf;
use std::time::{Duration, Instant};

use deviceout_i18n::{fill, t, Strings};
use deviceout_update::{Blocked, Cmp, Task};
use nih_plug_egui::egui;

use super::{note, theme, widgets, EditorUi, REPO_URL};
use crate::spawn;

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
    blocked: Option<Blocked>,
    read_at: Instant,
}

impl View {
    fn read() -> Self {
        Self {
            pending: deviceout_update::pending_ready().filter(|p| {
                deviceout_update::cmp_latest(&p.version, env!("CARGO_PKG_VERSION")) == Cmp::Newer
            }),
            state: deviceout_update::load_state(),
            blocked: deviceout_update::updater_blocked(),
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
    let blocked = view.blocked;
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
        blocked,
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
        let installable = pending.is_some() && blocked.is_none();
        let install_w = if installable {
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
                check_now(state, bundle, st.last_attempt);
            }
        });
        if installable {
            ui.add_enabled_ui(state.update.install_started.is_none(), |ui| {
                if widgets::primary_button(ui, t().install).clicked() {
                    install(state);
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

fn check_now(state: &mut EditorUi, bundle: Option<&PathBuf>, last_attempt: Option<i64>) {
    let started = match bundle {
        Some(bundle) => deviceout_update::spawn_updater(&Task::Check {
            bundle: bundle.clone(),
            now: true,
        }),
        None => Err(Blocked::NotInstalled),
    };
    state.update.view = None;
    match started {
        Ok(()) => {
            state.update.seen_attempt = last_attempt;
            state.update.busy_since = Some(Instant::now());
        }
        Err(blocked) => explain(state, blocked, t().check_failed),
    }
}

fn install(state: &mut EditorUi) {
    state.update.view = None;
    match deviceout_update::spawn_updater(&Task::ApplyPending) {
        Ok(()) => state.update.install_started = Some(Instant::now()),
        Err(blocked) => explain(state, blocked, t().install_failed),
    }
}

fn explain(state: &mut EditorUi, blocked: Blocked, failed: &str) {
    match blocked {
        Blocked::NotInstalled => spawn::open_url(format!("{REPO_URL}/releases/latest")),
        Blocked::HostElevated => note(state, t().update_elevated_tip.into(), theme::AMBER),
        Blocked::Failed => note(state, failed.into(), theme::RED),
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
    blocked: Option<Blocked>,
    busy: bool,
    t: &Strings,
) -> (String, egui::Color32, Option<String>) {
    if busy {
        return (t.checking_status.into(), theme::TEXT_DIM, None);
    }
    match blocked {
        Some(Blocked::NotInstalled) => {
            return (
                t.update_manual.into(),
                theme::TEXT_DIM,
                Some(t.update_manual_tip.into()),
            );
        }
        Some(Blocked::HostElevated) => {
            return (
                t.update_elevated.into(),
                theme::AMBER,
                Some(t.update_elevated_tip.into()),
            );
        }
        Some(Blocked::Failed) | None => {}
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
            Cmp::Newer => {
                return (
                    fill(t.update_available, &[("version", latest)]),
                    theme::AMBER,
                    None,
                );
            }
            Cmp::EqualOrOlder => {
                return (
                    fill(t.up_to_date, &[("version", current)]),
                    theme::TEXT_DIM,
                    None,
                );
            }
            Cmp::Invalid => {}
        }
    }
    (format!("v{current}"), theme::TEXT_DIM, None)
}

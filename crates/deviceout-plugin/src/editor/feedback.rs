use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use deviceout_i18n::t;
use deviceout_update::outbox::FeedbackKind;
use deviceout_update::{Blocked, Task};
use nih_plug_egui::egui;
use parking_lot::Mutex;

use crate::spawn;

#[cfg(windows)]
use super::win_prompt;
use super::{note, theme, widgets, EditorUi, UiState, REPO_URL};

#[derive(Default)]
pub(super) struct Progress {
    prompt: Option<Wait>,
    pub(super) sending: Option<(String, Instant)>,
}

type PromptResult = Arc<Mutex<Option<Option<(String, String)>>>>;

struct Wait {
    kind: FeedbackKind,
    diag: Option<String>,
    done: PromptResult,
    #[cfg(windows)]
    window: win_prompt::PromptWindow,
    #[cfg(windows)]
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl Drop for Wait {
    fn drop(&mut self) {
        win_prompt::close_prompt(&self.window);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn row(
    ui: &mut egui::Ui,
    state: &mut EditorUi,
    bundle: Option<&Path>,
    snap: Option<&UiState>,
    device_line: &str,
) {
    let waiting = state.feedback.prompt.is_some();
    ui.add_enabled_ui(!waiting, |ui| {
        ui.columns(2, |cols| {
            if widgets::outline_button_fill(&mut cols[0], t().report_bug).clicked() {
                open(state, FeedbackKind::Bug, bundle, snap, device_line);
            }
            if widgets::outline_button_fill(&mut cols[1], t().feature_request).clicked() {
                open(state, FeedbackKind::Feature, bundle, snap, device_line);
            }
        });
    });
}

fn open(
    state: &mut EditorUi,
    kind: FeedbackKind,
    bundle: Option<&Path>,
    snap: Option<&UiState>,
    device_line: &str,
) {
    if deviceout_update::updater_blocked() == Some(Blocked::NotInstalled) {
        spawn::open_url(format!("{REPO_URL}/issues/new"));
        note(state, t().feedback_on_github.into(), theme::TEXT_DIM);
        return;
    }
    #[cfg(windows)]
    {
        let diag = match kind {
            FeedbackKind::Bug => Some(compose_diag(bundle, snap, device_line)),
            FeedbackKind::Feature => None,
        };
        let done = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&done);
        let window: win_prompt::PromptWindow = Arc::default();
        let window_for_thread = Arc::clone(&window);
        let is_bug = kind == FeedbackKind::Bug;
        let thread = std::thread::Builder::new()
            .name("deviceout-feedback".into())
            .spawn(move || {
                let result = win_prompt::run_feedback(is_bug, &window_for_thread);
                *slot.lock() = Some(result);
            });
        let Ok(thread) = thread else {
            state.note = Some((
                Instant::now(),
                t().feedback_window_failed.into(),
                theme::RED,
            ));
            return;
        };
        state.feedback.prompt = Some(Wait {
            kind,
            diag,
            done,
            window,
            thread: Some(thread),
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (state, kind, bundle, snap, device_line);
    }
}

pub(super) fn poll(state: &mut EditorUi) {
    poll_prompt(state);
    poll_send(state);
}

fn poll_prompt(state: &mut EditorUi) {
    let Some(wait) = state.feedback.prompt.as_ref() else {
        return;
    };
    let Some(result) = wait.done.lock().take() else {
        return;
    };
    let mut wait = state.feedback.prompt.take().expect("checked above");
    let Some((message, contact)) = result else {
        return;
    };
    let message = message.trim();
    if message.is_empty() {
        return;
    }
    match queue(wait.kind, message, &contact, wait.diag.take()) {
        Ok(id) => {
            if deviceout_update::spawn_updater(&Task::SendOutbox).is_ok() {
                state.feedback.sending = Some((id, Instant::now()));
                note(state, t().sending.into(), theme::TEXT_DIM);
            } else {
                note(state, t().saved_will_retry.into(), theme::AMBER);
            }
        }
        Err(msg) => {
            state.feedback.sending = None;
            state.note = Some((Instant::now(), msg, theme::RED));
        }
    }
}

fn poll_send(state: &mut EditorUi) {
    let Some((id, since)) = state.feedback.sending.as_ref() else {
        return;
    };
    let id = id.clone();
    let elapsed = since.elapsed();
    if outbox_file(&deviceout_update::sent_dir(), &id).is_file() {
        state.feedback.sending = None;
        state.note = Some((Instant::now(), t().sent.into(), theme::GREEN));
        return;
    }
    if outbox_file(&deviceout_update::failed_dir(), &id).is_file() {
        state.feedback.sending = None;
        state.note = Some((Instant::now(), t().send_failed.into(), theme::RED));
        return;
    }
    if elapsed >= Duration::from_secs(25) {
        state.feedback.sending = None;
        state.note = Some((Instant::now(), t().saved_will_retry.into(), theme::AMBER));
    }
}

fn outbox_file(dir: &std::path::Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

pub(super) fn session_diag(snap: Option<&UiState>, device_line: &str) -> String {
    let Some(s) = snap else {
        return format!("engine=idle\noutput_device={device_line}");
    };
    let drift = s
        .drift_ppm
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| format!("raw {:.1}", s.raw_drift_ppm));
    format!(
        "output_device={device_line}\nengine_state={:?}\nfill={:.1}%\nunderruns={}\noverruns={}\ndevice_starvations={}\ndropout_s={:.2}\nreconnects={}\nframes_discarded={}\nclamp={}\nlatency_ms={:.1}\ndrift_ppm={}\nring_frames={}\ntarget_frames={:.0}\nmin_target_frames={}\nexclusive={}\nexclusive_refused={}\nperiod_frames={}\nsink_hz={:.0}\nengine_error={}",
        s.state,
        s.fill_fraction * 100.0,
        s.underruns,
        s.overruns,
        s.device_starvations,
        s.dropout_seconds,
        s.reconnects,
        s.frames_discarded,
        s.clamp_events,
        s.latency_ms,
        drift,
        s.capacity_frames,
        s.target_frames,
        s.min_target_frames,
        s.exclusive,
        s.exclusive_refusal.as_deref().unwrap_or("none"),
        s.period_frames,
        s.sink_rate_hz,
        deviceout_update::sanitize_user_paths(
            s.error.as_ref().map_or("none", |fault| fault.detail.as_str())
        ),
    )
}

fn compose_diag(bundle: Option<&Path>, snap: Option<&UiState>, device_line: &str) -> String {
    let base = deviceout_update::build_diagnostics(bundle, env!("CARGO_PKG_VERSION"));
    format!(
        "{base}\n--- session ---\n{}",
        session_diag(snap, device_line)
    )
}

fn queue(
    kind: FeedbackKind,
    message: &str,
    contact: &str,
    diag: Option<String>,
) -> Result<String, String> {
    let pending = deviceout_update::list_json(&deviceout_update::outbox_dir()).len();
    if pending >= deviceout_update::OUTBOX_CAP {
        return Err(t().feedback_queue_full.into());
    }
    let contact = Some(contact.trim().to_string()).filter(|c| !c.is_empty());
    let item = deviceout_update::new_outbox_item(
        kind,
        message.to_string(),
        contact,
        diag,
        env!("CARGO_PKG_VERSION").to_string(),
    )
    .map_err(|e| format!("{}{e}", t().feedback_save_failed))?;
    deviceout_update::save_item(&deviceout_update::outbox_dir(), &item)
        .map_err(|e| format!("{}{e}", t().feedback_save_failed))?;
    Ok(item.id)
}

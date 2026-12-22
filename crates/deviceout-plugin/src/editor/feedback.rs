use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use deviceout_i18n::t;
use deviceout_update::outbox::FeedbackKind;
use deviceout_update::Task;

use super::Snapshot;

const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Debug, Default)]
pub(super) struct Progress {
    sending: Option<(String, Instant)>,
    pub(super) note: String,
}

impl Progress {
    pub(super) fn busy(&self) -> bool {
        self.sending.is_some()
    }

    pub(super) fn send(
        &mut self,
        kind: FeedbackKind,
        message: &str,
        contact: &str,
        diag: Option<String>,
    ) -> bool {
        match queue(kind, message, contact, diag) {
            Ok(id) => {
                if deviceout_update::spawn_updater(&Task::SendOutbox).is_ok() {
                    self.sending = Some((id, Instant::now()));
                    self.note = t().sending.into();
                } else {
                    self.note = t().saved_will_retry.into();
                }
                true
            }
            Err(message) => {
                self.note = message;
                false
            }
        }
    }

    pub(super) fn poll(&mut self) {
        let Some((id, since)) = &self.sending else {
            return;
        };
        let outcome = if outbox_file(&deviceout_update::sent_dir(), id).is_file() {
            t().sent
        } else if outbox_file(&deviceout_update::failed_dir(), id).is_file() {
            t().send_failed
        } else if since.elapsed() >= PATIENCE {
            t().saved_will_retry
        } else {
            return;
        };
        self.sending = None;
        self.note = outcome.into();
    }
}

fn outbox_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

pub(super) fn session_diag(snap: Option<&Snapshot>, device_line: &str) -> String {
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

pub(super) fn compose_diag(
    bundle: Option<&Path>,
    snap: Option<&Snapshot>,
    device_line: &str,
) -> String {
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

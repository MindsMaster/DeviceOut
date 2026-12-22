use std::path::PathBuf;
use std::time::{Duration, Instant};

use deviceout_i18n::{fill, Strings};
use deviceout_update::{Blocked, Cmp, PendingManifest, State, Task};

use super::panel::{UpdateButton, UpdateRow};
use super::REPO_URL;
use crate::spawn;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const INSTALL_COOLDOWN: Duration = Duration::from_secs(30);
const SHOWN_INTERVAL: Duration = Duration::from_secs(1);
const IDLE_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub(super) struct Progress {
    known: Known,
    read_at: Option<Instant>,
    install_started: Option<Instant>,
    busy_since: Option<Instant>,
    seen_attempt: Option<i64>,
    failed: Option<Failed>,
}

#[derive(Debug, Default)]
pub(super) struct Known {
    pub pending: Option<PendingManifest>,
    pub state: State,
    pub blocked: Option<Blocked>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failed {
    Check,
    Install,
}

impl Known {
    fn read() -> Self {
        Self {
            pending: deviceout_update::pending_ready()
                .filter(|p| deviceout_update::cmp_latest(&p.version, CURRENT) == Cmp::Newer),
            state: deviceout_update::load_state(),
            blocked: deviceout_update::updater_blocked(),
        }
    }

    fn installable(&self) -> bool {
        self.pending.is_some() && self.blocked.is_none()
    }
}

impl Progress {
    pub(super) fn refresh(&mut self, settings_shown: bool) {
        let interval = if settings_shown || self.busy_since.is_some() {
            SHOWN_INTERVAL
        } else {
            IDLE_INTERVAL
        };
        if self.read_at.is_none_or(|at| at.elapsed() >= interval) {
            self.known = Known::read();
            self.read_at = Some(Instant::now());
        }
        self.poll_busy();
        self.install_started = self
            .install_started
            .filter(|at| self.known.pending.is_some() && at.elapsed() < INSTALL_COOLDOWN);
    }

    pub(super) fn has_updater(&self) -> bool {
        self.known.blocked != Some(Blocked::NotInstalled)
    }

    pub(super) fn installable(&self) -> Option<&str> {
        let ready = self.known.installable() && self.install_started.is_none();
        let pending = self.known.pending.as_ref().filter(|_| ready)?;
        Some(&pending.version)
    }

    pub(super) fn row(&self, t: &Strings) -> UpdateRow {
        let checking = self.busy_since.is_some();
        let (text, tip) = status_text(CURRENT, &self.known, checking, self.failed, t);
        let button = if checking {
            UpdateButton::Checking
        } else if self.install_started.is_some() {
            UpdateButton::Installing
        } else if self.known.installable() {
            UpdateButton::Install
        } else {
            UpdateButton::Check
        };
        UpdateRow { text, tip, button }
    }

    pub(super) fn check(&mut self, bundle: Option<&PathBuf>) {
        let started = match bundle {
            Some(bundle) => deviceout_update::spawn_updater(&Task::Check {
                bundle: bundle.clone(),
                now: true,
            }),
            None => Err(Blocked::NotInstalled),
        };
        if self.accepted(started, Failed::Check) {
            self.seen_attempt = self.known.state.last_attempt;
            self.busy_since = Some(Instant::now());
        }
    }

    pub(super) fn install(&mut self) {
        let started = deviceout_update::spawn_updater(&Task::ApplyPending);
        if self.accepted(started, Failed::Install) {
            self.install_started = Some(Instant::now());
        }
    }

    fn accepted(&mut self, started: Result<(), Blocked>, what: Failed) -> bool {
        self.read_at = None;
        self.failed = (started == Err(Blocked::Failed)).then_some(what);
        if started == Err(Blocked::NotInstalled) {
            spawn::open_url(format!("{REPO_URL}/releases/latest"));
        }
        started.is_ok()
    }

    fn poll_busy(&mut self) {
        let Some(started) = self.busy_since else {
            return;
        };
        let state = &self.known.state;
        let elapsed = started.elapsed();
        let ran = state.last_attempt.is_some() && state.last_attempt != self.seen_attempt;
        let finished = self.known.pending.is_some()
            || (ran && state.last_error.is_some())
            || (ran
                && state
                    .last_check
                    .zip(state.last_attempt)
                    .is_some_and(|(check, attempt)| check >= attempt));
        if (finished && elapsed >= Duration::from_millis(400)) || elapsed >= Duration::from_secs(60)
        {
            self.busy_since = None;
        }
    }
}

pub(super) fn status_text(
    current: &str,
    known: &Known,
    checking: bool,
    failed: Option<Failed>,
    t: &Strings,
) -> (String, Option<String>) {
    let with_tip = |text: &str, tip: &str| (text.to_string(), Some(tip.to_string()));
    let state = &known.state;
    let newer = state
        .last_latest
        .as_deref()
        .filter(|latest| deviceout_update::cmp_latest(latest, current) == Cmp::Newer);

    if checking {
        return (t.checking_status.into(), None);
    }
    match (known.blocked, newer) {
        (Some(Blocked::NotInstalled), _) => {
            return with_tip(t.update_manual, t.update_manual_tip);
        }
        (Some(Blocked::HostElevated), Some(latest)) => {
            let text = fill(t.update_available, &[("version", latest)]);
            return with_tip(&text, t.update_elevated_tip);
        }
        (Some(Blocked::HostElevated), None) => {
            return with_tip(t.update_elevated, t.update_elevated_tip);
        }
        (Some(Blocked::Failed) | None, _) => {}
    }
    if failed == Some(Failed::Install) {
        return with_tip(t.install_failed, t.install_failed_tip);
    }
    if let Some(pending) = &known.pending {
        let text = fill(t.update_ready, &[("version", &pending.version)]);
        return with_tip(&text, t.update_ready_tip);
    }
    if state.last_install_error.is_some() {
        return with_tip(t.install_failed, t.install_failed_tip);
    }
    if state.last_error.is_some() || failed.is_some() {
        return with_tip(t.check_failed, t.check_failed_tip);
    }
    if let Some(latest) = newer {
        return (fill(t.update_available, &[("version", latest)]), None);
    }
    let known_latest = state.last_latest.as_deref();
    if known_latest.map(|l| deviceout_update::cmp_latest(l, current)) == Some(Cmp::EqualOrOlder) {
        return (fill(t.up_to_date, &[("version", current)]), None);
    }
    (format!("v{current}"), None)
}

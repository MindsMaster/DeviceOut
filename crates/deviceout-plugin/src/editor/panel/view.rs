use deviceout_i18n::{fill, Lang, Preference, Strings};
use deviceout_update::outbox::FeedbackKind;
use nih_plug_egui::egui::Color32;

use crate::editor::{draw, wave::Sound};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::editor) enum Status {
    Running,
    NoSignal,
    Priming,
    Reconnecting,
    Error,
    Stopped,
    Idle,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::editor) struct DeviceRow {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::editor) struct Alert {
    pub tone: Color32,
    pub text: String,
    pub action: Option<(String, Action)>,
    pub dismiss: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::editor) enum UpdateButton {
    Check,
    Checking,
    Install,
    Installing,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::editor) struct UpdateRow {
    pub text: String,
    pub tip: Option<String>,
    pub button: UpdateButton,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::editor) enum Link {
    GitHub,
    Discord,
    QqGroup,
    Email,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::editor) enum Action {
    PickDevice(String),
    RefreshDevices,
    Latency(u32),
    Queue(u32),
    Exclusive(bool),
    RestoreDefaults,
    DismissAlert,
    Language(Preference),
    Telemetry(bool),
    CheckUpdate,
    InstallUpdate,
    Open(Link),
    FeedbackOnGitHub,
    SendFeedback {
        kind: FeedbackKind,
        message: String,
        contact: String,
    },
}

pub(in crate::editor) struct View<'a> {
    pub t: &'static Strings,
    pub preference: Preference,
    pub lang: Lang,
    pub status: Status,
    pub device_id: String,
    pub device: String,
    pub devices: Vec<DeviceRow>,
    pub latency_ms: u32,
    pub floor_ms: u32,
    pub ceiling_ms: u32,
    pub default_ms: u32,
    pub period_ms: f64,
    pub queue_periods: u32,
    pub queue_steps: &'static [u32],
    pub exclusive: bool,
    pub alert: Option<Alert>,
    pub format: String,
    pub telemetry: bool,
    pub update: UpdateRow,
    pub feedback_in_app: bool,
    pub feedback_note: String,
    pub feedback_busy: bool,
    pub sound: Sound<'a>,
}

impl Status {
    pub(super) fn look(self, t: &'static Strings) -> (Color32, &'static str) {
        match self {
            Self::Running => (draw::GREEN, t.state_running),
            Self::NoSignal => (draw::TEXT_DIM, t.no_signal),
            Self::Priming => (draw::TEXT_DIM, t.state_priming),
            Self::Reconnecting => (draw::AMBER, t.state_reconnecting),
            Self::Error => (draw::RED, t.state_error),
            Self::Stopped => (draw::TEXT_DIM, t.state_stopped),
            Self::Idle => (draw::TEXT_DIM, t.state_idle),
        }
    }
}

impl View<'_> {
    pub(super) fn place(&self, ms: f32) -> f32 {
        let (low, high) = (self.floor_ms as f32, self.ceiling_ms as f32);
        if high <= low {
            return 0.0;
        }
        (ms / low).ln() / (high / low).ln()
    }

    pub(super) fn at_place(&self, p: f32) -> f32 {
        let (low, high) = (self.floor_ms as f32, self.ceiling_ms as f32);
        low * (high / low).powf(p.clamp(0.0, 1.0))
    }

    pub(super) fn queue_text(&self, periods: u32) -> String {
        format!("{} ms", queue_ms(periods, self.period_ms))
    }

    pub(super) fn mode(&self, exclusive: bool) -> &'static str {
        if exclusive {
            self.t.mode_exclusive
        } else {
            self.t.mode_shared
        }
    }
}

fn queue_ms(periods: u32, period_ms: f64) -> u32 {
    (f64::from(periods) * period_ms).round() as u32
}

pub(in crate::editor) fn raise_device_buffer(
    t: &Strings,
    periods: u32,
    steps: &[u32],
    period_ms: f64,
) -> Option<(String, Action)> {
    let raised = *steps.iter().find(|step| **step > periods)?;
    let ms = queue_ms(raised, period_ms).to_string();
    let text = fill(t.raise_device_buffer, &[("ms", &ms)]);
    Some((text, Action::Queue(raised)))
}

pub(in crate::editor) fn raise_latency(
    t: &Strings,
    from_ms: u32,
    ceiling_ms: u32,
) -> Option<(String, Action)> {
    let raised = ((from_ms * 12).div_ceil(100) * 10).min(ceiling_ms);
    (raised > from_ms).then(|| {
        let text = fill(t.raise_latency, &[("ms", &raised.to_string())]);
        (text, Action::Latency(raised))
    })
}

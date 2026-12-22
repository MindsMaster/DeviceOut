use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};

use deviceout_core::{level_clock_s, LevelHistory, WaveHistory, LEVEL_BLOCK_S, WAVE_BLOCK_S};
use deviceout_engine::{EngineState, Fault, FaultKind, ASSUMED_PERIOD_MS};
use deviceout_i18n::{fill, t, Strings};
use deviceout_sink::{DeviceInfo, RefusalKind, SampleFormat, StreamFormat};
use deviceout_update::outbox::FeedbackKind;

use crate::{
    spawn, DeviceOutParams, Devices, EngineController, DEFAULT_QUEUE_PERIODS, DEFAULT_TARGET_MS,
    MAX_TARGET_MS, QUEUE_PERIOD_STEPS,
};

mod draw;
mod feedback;
mod fonts;
mod keys;
mod motion;
mod panel;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod tests;
mod update;
mod wave;
mod window;

use keys::Keys;
use panel::{Action, Alert, DeviceRow, Link, Panel, Status, View};
use wave::Sound;

const REPO_URL: &str = "https://github.com/MindsMaster/DeviceOut";
const AUTHOR_EMAIL: &str = "an5w1r@163.com";
const QQ_GROUP: &str = "1046048297";
const DISCORD_URL: &str = "https://discord.invite.azuramc.cc";
const QQ_GROUP_URL: &str = "https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info";

const DROPOUT_SHOWN: Duration = Duration::from_secs(30);
const QUIET_LEVEL: f32 = 0.01;
const QUIET_S: f64 = 2.0;
const LAG_FOLLOW: f64 = 0.05;
const LAG_JUMP_S: f64 = 0.1;
/// 宿主成块送来 最新一块先保持
const HELD_BLOCKS: i64 = 10;

pub(crate) struct Wiring {
    pub params: Arc<DeviceOutParams>,
    pub engine: Arc<EngineController>,
    pub devices: Arc<Devices>,
    pub levels: Arc<LevelHistory>,
    pub wave: Arc<WaveHistory>,
}

struct Snapshot {
    stream: usize,
    state: EngineState,
    error: Option<Fault>,
    fill_fraction: f64,
    capacity_frames: u64,
    target_frames: f64,
    min_target_frames: u64,
    exclusive: bool,
    exclusive_refusal: Option<String>,
    drift_ppm: Option<f64>,
    raw_drift_ppm: f64,
    underruns: u64,
    overruns: u64,
    dropout_seconds: f64,
    clamp_events: u64,
    sink_rate_hz: f64,
    period_frames: u64,
    latency_ms: f64,
    device_starvations: u64,
    reconnects: u64,
    frames_discarded: u64,
}

#[derive(Default)]
struct EditorUi {
    panel: Panel,
    window: window::Window,
    update: update::Progress,
    feedback: feedback::Progress,
    dropouts: Dropouts,
    notice: Option<(egui::Color32, String)>,
    dismissed_update: Option<String>,
    lag_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Late {
    Host,
    Device,
}

#[derive(Debug, Default)]
struct Dropouts {
    seen: Option<(usize, u64, u64)>,
    alert: Option<(Late, Instant)>,
}

impl Dropouts {
    fn watch(&mut self, snap: Option<&Snapshot>, now: Instant) {
        if let Some(s) = snap {
            let (host, device) = match self.seen {
                Some((stream, host, device)) if stream == s.stream => (host, device),
                Some(_) => (0, 0),
                None => (s.underruns, s.device_starvations),
            };
            if s.device_starvations > device {
                self.alert = Some((Late::Device, now));
            } else if s.underruns > host {
                self.alert = Some((Late::Host, now));
            }
            self.seen = Some((s.stream, s.underruns, s.device_starvations));
        }
        self.alert = self
            .alert
            .filter(|(_, since)| now.duration_since(*since) < DROPOUT_SHOWN);
    }
}

pub(crate) fn create(w: Wiring) -> Option<Box<dyn Editor>> {
    let editor_state = Arc::clone(&w.params.editor_state);
    let bundle = deviceout_update::loaded_bundle_path();

    create_egui_editor(
        editor_state,
        EditorUi::default(),
        |ctx, ui| {
            install(ctx);
            keys::listen(ctx);
            ui.panel.reopen(window::motion_reduced());
            ui.window = window::Window::default();
        },
        move |ctx, _setter, state| {
            state.window.pace();
            if state.window.left_for_host() {
                ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    state.window.look_up(ui.painter());
                    body(ui, state, &w, bundle.as_ref());
                });
            let editing = ctx.output(|o| o.ime);
            if let Some(ime) = editing {
                state
                    .window
                    .place_ime(ime.cursor_rect, ctx.pixels_per_point());
            }
            let keys = if editing.is_some() {
                Keys::All
            } else if state.panel.anything_open() {
                Keys::Escape
            } else {
                Keys::Host
            };
            let clicked = ctx.input(|i| i.pointer.any_pressed());
            state.window.claim_keys(keys, clicked);
        },
    )
}

fn install(ctx: &egui::Context) {
    fonts::install(ctx, deviceout_i18n::current().script());
    egui_extras::install_image_loaders(ctx);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.style_mut(|style| {
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.visuals = egui::Visuals::dark();
        style.visuals.selection.bg_fill = draw::rgba(255.0, 122.0, 74.0, 0.35);
        style.visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, draw::ACCENT);
    });
}

fn body(ui: &mut egui::Ui, state: &mut EditorUi, w: &Wiring, bundle: Option<&PathBuf>) {
    keep_above_floor(w);
    if let Some(refusal) = w.engine.take_exclusive_refusal() {
        w.engine.clear_exclusive();
        *w.params.exclusive.write() = false;
        state.notice = Some((draw::AMBER, refusal_text(refusal.kind, t()).into()));
    }
    let snap = snapshot(&w.engine);
    state.dropouts.watch(snap.as_ref(), Instant::now());
    state.update.refresh(state.panel.settings_shown());
    state.feedback.poll();
    if !state.panel.feedback_shown() && !state.feedback.busy() {
        state.feedback.note.clear();
    }

    let now_s = level_clock_s();
    let played = w.engine.played();
    if let Some(p) = played.last() {
        state.lag_s = follow_lag(state.lag_s, p.wave.lag_s());
    }
    let host_level = |ago_s| {
        let position = (now_s - ago_s - w.levels.origin_s()) / LEVEL_BLOCK_S;
        w.levels.at(position)
    };
    let host_block = |block| {
        let newest = w.wave.newest();
        let held = (newest..newest.saturating_add(HELD_BLOCKS)).contains(&block);
        let shown = if held { newest } else { block };
        Some(w.wave.at(shown).unwrap_or_default())
    };
    let played_block = |block| {
        let at_s = block as f64 * WAVE_BLOCK_S;
        let p = played.iter().find(|p| p.during_s.contains(&at_s))?;
        p.wave.at(block)
    };

    let devices = w.devices.read();
    let device_id = w.params.device_id.read().clone();
    let device = devices.iter().find(|d| d.id == device_id);
    let floor_ms = w.engine.target_floor_ms();
    let latency_ms = w.engine.target_ms();
    let view = View {
        t: t(),
        preference: deviceout_i18n::preference(),
        lang: deviceout_i18n::current(),
        status: status(snap.as_ref(), || is_quiet(host_level)),
        device: match device {
            Some(d) => split_name(&d.name).0.to_string(),
            None if device_id.is_empty() => t().no_device.into(),
            None => t().saved_device_unavailable.into(),
        },
        devices: devices.iter().map(device_row).collect(),
        latency_ms,
        floor_ms,
        ceiling_ms: MAX_TARGET_MS.max(floor_ms),
        default_ms: DEFAULT_TARGET_MS,
        period_ms: device_period_ms(snap.as_ref()),
        queue_periods: w.engine.queue_periods(),
        queue_steps: QUEUE_PERIOD_STEPS,
        exclusive: w.engine.exclusive(),
        alert: alert(state, snap.as_ref(), &w.engine),
        format: device.map_or_else(|| "\u{2014}".into(), |d| mix_format_text(&d.mix_format)),
        telemetry: deviceout_update::telemetry::is_enabled(),
        update: state.update.row(t()),
        feedback_in_app: state.update.has_updater(),
        feedback_note: state.feedback.note.clone(),
        feedback_busy: state.feedback.busy(),
        sound: Sound {
            now_s,
            heard_s: now_s - state.lag_s,
            host: &host_block,
            device: &played_block,
            gaps: played
                .iter()
                .flat_map(|p| p.wave.gaps().filter(|gap| p.during_s.contains(&gap.0)))
                .collect(),
        },
        device_id,
    };
    let actions = state.panel.show(ui, &view);
    let line = device.map_or_else(
        || {
            if view.device_id.is_empty() {
                "none".into()
            } else {
                view.device_id.clone()
            }
        },
        |d| format!("{} | {}", d.name, d.mix_format),
    );
    drop(view);
    drop(devices);

    for action in actions {
        apply(ui.ctx(), state, w, bundle, snap.as_ref(), &line, action);
    }
}

fn apply(
    ctx: &egui::Context,
    state: &mut EditorUi,
    w: &Wiring,
    bundle: Option<&PathBuf>,
    snap: Option<&Snapshot>,
    device_line: &str,
    action: Action,
) {
    match action {
        Action::PickDevice(id) => {
            if *w.params.device_id.read() != id {
                *w.params.device_id.write() = id.clone();
                w.engine.set_device_async(id);
            }
        }
        Action::RefreshDevices => w.devices.scan_async(),
        Action::Latency(ms) => *w.params.target_ms.write() = w.engine.request_target_ms(ms),
        Action::Queue(periods) => {
            *w.params.queue_periods.write() = w.engine.request_queue_periods(periods);
        }
        Action::Exclusive(on) => {
            w.engine.request_exclusive(on);
            *w.params.exclusive.write() = on;
        }
        Action::RestoreDefaults => {
            w.engine.restore_defaults();
            *w.params.queue_periods.write() = DEFAULT_QUEUE_PERIODS;
            *w.params.target_ms.write() = DEFAULT_TARGET_MS;
            *w.params.exclusive.write() = false;
        }
        Action::DismissAlert => {
            if state.notice.take().is_some() || state.dropouts.alert.take().is_some() {
                return;
            }
            state.dismissed_update = state.update.installable().map(Into::into);
        }
        Action::Language(preference) => {
            deviceout_i18n::set_preference(preference);
            fonts::install(ctx, deviceout_i18n::current().script());
        }
        Action::Telemetry(on) => deviceout_update::telemetry::set_enabled(on),
        Action::CheckUpdate => state.update.check(bundle),
        Action::InstallUpdate => {
            if !state.update.install() {
                state.notice = Some((draw::AMBER, t().update_elevated_tip.into()));
            }
        }
        Action::Open(link) => match link {
            Link::GitHub => spawn::open_url(REPO_URL),
            Link::Discord => spawn::open_url(DISCORD_URL),
            Link::QqGroup => spawn::open_url(QQ_GROUP_URL),
            Link::Email => spawn::open_url(format!("mailto:{AUTHOR_EMAIL}")),
        },
        Action::FeedbackOnGitHub => {
            spawn::open_url(format!("{REPO_URL}/issues/new"));
            state.notice = Some((draw::TEXT_DIM, t().feedback_on_github.into()));
        }
        Action::SendFeedback {
            kind,
            message,
            contact,
        } => {
            let diag = (kind == FeedbackKind::Bug)
                .then(|| feedback::compose_diag(bundle.map(|p| p.as_path()), snap, device_line));
            if state.feedback.send(kind, &message, &contact, diag) {
                state.panel.sent();
            }
        }
    }
}

fn keep_above_floor(w: &Wiring) {
    if let Some(ms) = w.engine.raise_target_to_floor() {
        *w.params.target_ms.write() = ms;
    }
}

fn follow_lag(shown_s: f64, lag_s: f64) -> f64 {
    if (lag_s - shown_s).abs() < LAG_JUMP_S {
        shown_s + (lag_s - shown_s) * LAG_FOLLOW
    } else {
        lag_s
    }
}

fn is_quiet(host_level: impl Fn(f64) -> f32) -> bool {
    let blocks = (QUIET_S / LEVEL_BLOCK_S) as usize;
    (0..blocks).all(|n| host_level(n as f64 * LEVEL_BLOCK_S) < QUIET_LEVEL)
}

fn status(snap: Option<&Snapshot>, quiet: impl FnOnce() -> bool) -> Status {
    match snap.map(|s| s.state) {
        None => Status::Idle,
        Some(EngineState::Priming) => Status::Priming,
        Some(EngineState::Running) if quiet() => Status::NoSignal,
        Some(EngineState::Running) => Status::Running,
        Some(EngineState::Reconnecting) => Status::Reconnecting,
        Some(EngineState::Failed) => Status::Error,
        Some(EngineState::Stopped) => Status::Stopped,
    }
}

fn alert(state: &EditorUi, snap: Option<&Snapshot>, engine: &EngineController) -> Option<Alert> {
    let t = t();
    if let Some(s) = snap {
        if let Some(fault) = &s.error {
            let tone = if s.state == EngineState::Reconnecting {
                draw::AMBER
            } else {
                draw::RED
            };
            return Some(Alert {
                tone,
                text: fault_text(fault, t),
                action: None,
                dismiss: false,
            });
        }
    }
    if let Some((tone, text)) = &state.notice {
        return Some(Alert {
            tone: *tone,
            text: text.clone(),
            action: None,
            dismiss: true,
        });
    }
    if let Some((late, _)) = state.dropouts.alert {
        return Some(Alert {
            tone: draw::AMBER,
            text: t.dropout_detected.into(),
            action: match late {
                Late::Host => panel::raise_latency(t, engine.target_ms(), MAX_TARGET_MS),
                Late::Device => panel::raise_device_buffer(
                    t,
                    engine.queue_periods(),
                    QUEUE_PERIOD_STEPS,
                    device_period_ms(snap),
                ),
            },
            dismiss: true,
        });
    }
    let version = state.update.installable()?;
    (state.dismissed_update.as_deref() != Some(version)).then(|| Alert {
        tone: draw::ORANGE,
        text: fill(t.update_available, &[("version", version)]),
        action: Some((t.install.into(), Action::InstallUpdate)),
        dismiss: true,
    })
}

fn snapshot(engine: &EngineController) -> Option<Snapshot> {
    let m = engine.metrics()?;
    let stats = m.stats();

    Some(Snapshot {
        stream: Arc::as_ptr(&m) as usize,
        state: m.state(),
        error: m.last_error(),
        fill_fraction: m.fill_fraction(),
        capacity_frames: m.capacity_frames(),
        target_frames: m.target_frames(),
        min_target_frames: m.min_target_frames(),
        exclusive: m.exclusive(),
        exclusive_refusal: m.exclusive_refusal().map(|r| r.detail),
        drift_ppm: m.drift_ppm_settled(),
        raw_drift_ppm: m.drift_ppm(),
        underruns: stats.underrun_events(),
        overruns: stats.overrun_events(),
        dropout_seconds: m.dropout_seconds(),
        clamp_events: m.clamp_events(),
        sink_rate_hz: m.sink_rate_hz(),
        period_frames: m.period_frames(),
        latency_ms: m.latency_ms(),
        device_starvations: m.device_starvations(),
        reconnects: m.reconnects(),
        frames_discarded: m.frames_discarded(),
    })
}

fn fault_text(fault: &Fault, t: &Strings) -> String {
    match fault.kind {
        FaultKind::DeviceNotFound => t.fault_device_not_found.into(),
        FaultKind::DeviceLost => t.fault_device_lost.into(),
        FaultKind::ChannelMismatch { device, source } => fill(
            t.fault_channel_mismatch,
            &[
                ("device", &device.to_string()),
                ("source", &source.to_string()),
            ],
        ),
        FaultKind::UnsupportedFormat => t.fault_unsupported_format.into(),
        FaultKind::ComInit | FaultKind::Enumeration => t.fault_audio_system.into(),
        FaultKind::StreamInit => t.fault_stream_init.into(),
        FaultKind::Stream => t.fault_stream.into(),
        FaultKind::Resample => t.fault_resample.into(),
        FaultKind::Config | FaultKind::Thread => t.fault_engine.into(),
    }
}

fn refusal_text(kind: RefusalKind, t: &Strings) -> &'static str {
    match kind {
        RefusalKind::NotAllowed => t.exclusive_not_allowed,
        RefusalKind::InUse => t.exclusive_in_use,
        RefusalKind::Format => t.exclusive_bad_format,
        RefusalKind::Other => t.exclusive_fell_back,
    }
}

/// Windows 设备名为 端口 (声卡)
fn split_name(full: &str) -> (&str, &str) {
    full.strip_suffix(')')
        .and_then(|rest| rest.split_once(" ("))
        .unwrap_or((full, ""))
}

fn device_row(device: &DeviceInfo) -> DeviceRow {
    let (name, maker) = split_name(&device.name);
    DeviceRow {
        id: device.id.clone(),
        name: name.into(),
        maker: maker.into(),
        is_default: device.is_default,
    }
}

fn device_period_ms(snap: Option<&Snapshot>) -> f64 {
    snap.map(|s| s.period_frames as f64 * 1.0e3 / s.sink_rate_hz)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .unwrap_or(ASSUMED_PERIOD_MS)
}

fn mix_format_text(fmt: &StreamFormat) -> String {
    let t = t();
    let sample = match fmt.sample_format {
        SampleFormat::F32 => t.sample_f32,
        SampleFormat::I16 => t.sample_i16,
        SampleFormat::I32 => t.sample_i32,
    };
    fill(
        t.mix_format,
        &[
            ("rate", &fmt.sample_rate.to_string()),
            ("channels", &fmt.channels.to_string()),
            ("sample", sample),
        ],
    )
}

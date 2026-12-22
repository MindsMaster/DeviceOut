use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};

use deviceout_engine::{EngineState, Fault, FaultKind};
use deviceout_i18n::{fill, t, Strings};
use deviceout_sink::{RefusalKind, SampleFormat, StreamFormat};

use crate::{
    spawn, DeviceOutParams, Devices, EngineController, DEFAULT_QUEUE_PERIODS, DEFAULT_TARGET_MS,
    MAX_TARGET_MS, QUEUE_PERIOD_STEPS, TARGET_MS_STEPS,
};
use deviceout_engine::ASSUMED_PERIOD_MS;

mod feedback;
mod fonts;
#[cfg(test)]
mod tests;
mod theme;
mod update;
mod widgets;
#[cfg(windows)]
mod win_prompt;

type SharedDevices = Arc<Devices>;

const MS: &str = "ms";
const PPM: &str = "ppm";
const COMBO_WIDTH: f32 = 118.0;
const AT_TARGET_TOLERANCE: f64 = 0.03;
const MAX_ALERTS: usize = 1;
const TAB_TUNE: usize = 1;
const TAB_ABOUT: usize = 2;
const REPO_URL: &str = "https://github.com/MindsMaster/DeviceOut";
const AUTHOR_EMAIL: &str = "an5w1r@163.com";
const QQ_GROUP: &str = "1046048297";
const DISCORD_URL: &str = "https://discord.invite.azuramc.cc";
const QQ_GROUP_URL: &str = "https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info";

pub(crate) struct Wiring {
    pub params: Arc<DeviceOutParams>,
    pub engine: Arc<EngineController>,
    pub devices: SharedDevices,
}

struct UiState {
    state: EngineState,
    error: Option<Fault>,
    fill_fraction: f64,
    target_fraction: f64,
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
    min_period_frames: u64,
    latency_ms: f64,
    device_starvations: u64,
    reconnects: u64,
    frames_discarded: u64,
}

struct EditorUi {
    update: update::Progress,
    feedback: feedback::Progress,
    telemetry_opt_in: bool,
    tab: usize,
    target_drag: Option<u32>,
    queue_drag: Option<u32>,
    note: Option<(Instant, String, egui::Color32)>,
}

impl Default for EditorUi {
    fn default() -> Self {
        Self {
            update: update::Progress::default(),
            feedback: feedback::Progress::default(),
            telemetry_opt_in: deviceout_update::telemetry::is_enabled(),
            tab: 0,
            target_drag: None,
            queue_drag: None,
            note: None,
        }
    }
}

pub(crate) fn create(w: Wiring) -> Option<Box<dyn Editor>> {
    let editor_state = Arc::clone(&w.params.editor_state);
    let bundle = deviceout_update::loaded_bundle_path();

    create_egui_editor(
        editor_state,
        EditorUi::default(),
        |ctx, _| theme::install(ctx),
        move |ctx, _setter, state| {
            ctx.request_repaint_after(Duration::from_millis(100));

            let snap = snapshot(&w.engine);
            egui::CentralPanel::default()
                .frame(theme::root_frame())
                .show(ctx, |ui| {
                    body(ui, state, &w, bundle.as_ref(), snap.as_ref())
                });
        },
    )
}

fn body(
    ui: &mut egui::Ui,
    state: &mut EditorUi,
    w: &Wiring,
    bundle: Option<&PathBuf>,
    snap: Option<&UiState>,
) {
    poll_refusal(state, w);
    header(ui, snap);
    ui.add_space(8.0);
    status_card(ui, snap);
    ui.add_space(8.0);

    let labels = [t().tab_run, t().tab_tune, t().tab_about];
    widgets::tab_bar(ui, &mut state.tab, &labels);
    ui.add_space(8.0);

    match state.tab {
        TAB_TUNE => tune_pane(ui, state, w, snap),
        TAB_ABOUT => about_pane(ui, state, bundle, snap, w),
        _ => run_pane(ui, w, snap),
    }

    if let Some((at, text, color)) = state.note.as_ref() {
        let keep = state.feedback.sending.is_some() || at.elapsed() < Duration::from_secs(4);
        if keep {
            widgets::toast(ui.ctx(), text, *color);
        }
    }
}

fn snapshot(engine: &EngineController) -> Option<UiState> {
    let m = engine.metrics()?;
    let stats = m.stats();

    Some(UiState {
        state: m.state(),
        error: m.last_error(),
        fill_fraction: m.fill_fraction(),
        target_fraction: m.target_fraction(),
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
        min_period_frames: m.min_period_frames(),
        latency_ms: m.latency_ms(),
        device_starvations: m.device_starvations(),
        reconnects: m.reconnects(),
        frames_discarded: m.frames_discarded(),
    })
}

fn header(ui: &mut egui::Ui, snap: Option<&UiState>) {
    ui.horizontal(|ui| {
        widgets::wordmark(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::status_indicator(ui, snap.map(|s| s.state));
            ui.add_space(4.0);

            if widgets::icon_button(
                ui,
                egui::include_image!("../../assets/icons/github.svg"),
                REPO_URL,
            )
            .clicked()
            {
                spawn::open_url(REPO_URL);
            }
            if widgets::icon_button(
                ui,
                egui::include_image!("../../assets/icons/tencentqq.svg"),
                &format!("{} {QQ_GROUP}", t().qq_group),
            )
            .clicked()
            {
                spawn::open_url(QQ_GROUP_URL);
            }
            if widgets::icon_button(
                ui,
                egui::include_image!("../../assets/icons/discord.svg"),
                DISCORD_URL,
            )
            .clicked()
            {
                spawn::open_url(DISCORD_URL);
            }
            if widgets::icon_button(
                ui,
                egui::include_image!("../../assets/icons/mail.svg"),
                AUTHOR_EMAIL,
            )
            .clicked()
            {
                spawn::open_url(format!("mailto:{AUTHOR_EMAIL}"));
            }
        });
    });
}

fn device_section(ui: &mut egui::Ui, w: &Wiring, snap: Option<&UiState>) {
    ui.set_width(ui.available_width());

    {
        let current_id = w.params.device_id.read().clone();
        let format_text = w
            .devices
            .read()
            .iter()
            .find(|d| d.id == current_id)
            .map(|d| {
                egui::RichText::new(mix_format_text(&d.mix_format))
                    .font(egui::FontId::proportional(11.0))
                    .color(theme::TEXT_FAINT)
            });

        widgets::section_heading(ui, t().heading_output, format_text);
        ui.add_space(4.0);

        let current_name = w
            .devices
            .read()
            .iter()
            .find(|d| d.id == current_id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| {
                if current_id.is_empty() {
                    t().no_device.to_string()
                } else {
                    t().saved_device_unavailable.to_string()
                }
            });

        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::refresh_button(ui).clicked() {
                    w.devices.scan_async();
                }

                let mut chosen: Option<String> = None;
                widgets::device_picker(ui, &current_name, |ui| {
                    for device in w.devices.read().iter() {
                        let label = if device.is_default {
                            format!("{} · {}", device.name, t().system_default)
                        } else {
                            device.name.clone()
                        };
                        if widgets::device_option(ui, &label, device.id == current_id).clicked() {
                            chosen = Some(device.id.clone());
                            ui.memory_mut(|memory| memory.close_popup());
                        }
                    }
                });

                if let Some(id) = chosen {
                    if id != current_id {
                        *w.params.device_id.write() = id.clone();
                        w.engine.set_device_async(id);
                    }
                }
            });
        });

        if let Some(fault) = snap.and_then(|s| s.error.as_ref()) {
            ui.add_space(6.0);
            let message = fault_text(fault, t());
            let tooltip_width = ui.available_width();
            widgets::alert_line(ui, theme::RED, &message).on_hover_ui(|ui| {
                ui.set_max_width(tooltip_width);
                ui.add(egui::Label::new(&message).wrap());
            });
        }
    }
}

fn fault_text(fault: &Fault, t: &Strings) -> String {
    let base = match fault.kind {
        FaultKind::DeviceNotFound => t.fault_device_not_found.to_string(),
        FaultKind::DeviceLost => t.fault_device_lost.to_string(),
        FaultKind::ChannelMismatch { device, source } => fill(
            t.fault_channel_mismatch,
            &[
                ("device", &device.to_string()),
                ("source", &source.to_string()),
            ],
        ),
        FaultKind::UnsupportedFormat => t.fault_unsupported_format.to_string(),
        FaultKind::ComInit | FaultKind::Enumeration => t.fault_audio_system.to_string(),
        FaultKind::StreamInit => t.fault_stream_init.to_string(),
        FaultKind::Stream => t.fault_stream.to_string(),
        FaultKind::Resample => t.fault_resample.to_string(),
        FaultKind::Config | FaultKind::Thread => t.fault_engine.to_string(),
    };
    if fault.attempt > 0 {
        fill(
            t.fault_retry,
            &[("message", &base), ("attempt", &fault.attempt.to_string())],
        )
    } else {
        base
    }
}

fn status_card(ui: &mut egui::Ui, snap: Option<&UiState>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        status_cells(ui, snap);
        ui.add_space(10.0);
        let (fill_fraction, target) =
            snap.map_or((0.0, 0.0), |s| (s.fill_fraction, s.target_fraction));
        widgets::progress_bar(ui, fill_fraction, target);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            widgets::heading_text(ui, t().heading_buffer);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let trailing = match snap {
                    None => "\u{2014}".to_string(),
                    Some(_) if (fill_fraction - target).abs() <= AT_TARGET_TOLERANCE => {
                        t().buffer_at_target.to_string()
                    }
                    Some(_) => format!("{:.0}%", fill_fraction * 100.0),
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(trailing)
                            .font(egui::FontId::monospace(11.0))
                            .color(theme::TEXT_DIM),
                    )
                    .truncate(),
                );
            });
        });
    });
}

fn status_cells(ui: &mut egui::Ui, snap: Option<&UiState>) {
    ui.columns(3, |cols| match snap {
        Some(s) => {
            widgets::stat_cell(
                &mut cols[0],
                t().heading_latency,
                &format!("{:.0}", s.latency_ms),
                MS,
                theme::TEXT,
                false,
            );
            let (drift, drift_color, settling) = match s.drift_ppm {
                Some(ppm) => (format!("{ppm:+.2}"), theme::TEXT, false),
                None => (format!("{:+.1}", s.raw_drift_ppm), theme::TEXT_DIM, true),
            };
            widgets::stat_cell(
                &mut cols[1],
                t().heading_drift,
                &drift,
                PPM,
                drift_color,
                settling,
            );
            let dropouts = dropout_count(s);
            let color = if dropouts == 0 {
                theme::TEXT
            } else {
                theme::AMBER
            };
            widgets::stat_cell(
                &mut cols[2],
                t().heading_dropouts,
                &dropouts.to_string(),
                "",
                color,
                false,
            );
        }
        None => {
            for (index, title) in [t().heading_latency, t().heading_drift, t().heading_dropouts]
                .into_iter()
                .enumerate()
            {
                widgets::stat_cell(
                    &mut cols[index],
                    title,
                    "\u{2014}",
                    "",
                    theme::TEXT_FAINT,
                    false,
                );
            }
        }
    });
}

fn dropout_count(s: &UiState) -> u64 {
    s.underruns + s.overruns + s.device_starvations
}

fn run_pane(ui: &mut egui::Ui, w: &Wiring, snap: Option<&UiState>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        device_section(ui, w, snap);
        widgets::row_divider(ui);
        match snap.filter(|s| s.sink_rate_hz > 0.0) {
            Some(s) => stream_section(ui, s),
            None => idle_section(ui),
        }
    });
}

fn stream_section(ui: &mut egui::Ui, s: &UiState) {
    {
        widgets::kv_row(
            ui,
            t().heading_period,
            &format!("{:.1} {MS}", device_period_ms(Some(s))),
        );
        if let Some(ms) = min_period_ms(s) {
            widgets::kv_row(ui, t().heading_min_period, &format!("{ms:.1} {MS}"));
        }
        widgets::kv_row(
            ui,
            t().heading_mode,
            if s.exclusive {
                t().mode_exclusive
            } else {
                t().mode_shared
            },
        );
        for alert in stream_alerts(s).into_iter().take(MAX_ALERTS) {
            ui.add_space(6.0);
            widgets::alert_line_compact(ui, theme::AMBER, &alert);
        }
    }
}

fn stream_alerts(s: &UiState) -> Vec<String> {
    let t = t();
    let mut alerts = Vec::new();
    if dropout_count(s) > 0 {
        alerts.push(fill(
            t.alert_dropouts,
            &[
                ("underruns", &s.underruns.to_string()),
                ("overruns", &s.overruns.to_string()),
                ("seconds", &format!("{:.1}", s.dropout_seconds)),
            ],
        ));
    }
    if s.reconnects > 0 {
        let seconds = if s.sink_rate_hz > 0.0 {
            s.frames_discarded as f64 / s.sink_rate_hz
        } else {
            0.0
        };
        alerts.push(fill(
            t.alert_reconnects,
            &[
                ("count", &s.reconnects.to_string()),
                ("frames", &s.frames_discarded.to_string()),
                ("seconds", &format!("{seconds:.1}")),
            ],
        ));
    }
    if s.clamp_events > 0 {
        alerts.push(fill(
            t.alert_clamps,
            &[("count", &s.clamp_events.to_string())],
        ));
    }
    alerts
}

fn tune_pane(ui: &mut egui::Ui, state: &mut EditorUi, w: &Wiring, snap: Option<&UiState>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        target_row(ui, state, w);
        widgets::row_divider(ui);
        queue_row(ui, state, w, snap);
        widgets::row_divider(ui);
        exclusive_row(ui, w);
    });
    ui.add_space(8.0);
    if widgets::outline_button(ui, t().restore_defaults).clicked() {
        restore_defaults(state, w);
    }
}

fn restore_defaults(state: &mut EditorUi, w: &Wiring) {
    *w.params.queue_periods.write() = w.engine.request_queue_periods(DEFAULT_QUEUE_PERIODS);
    let applied = w.engine.request_target_ms(DEFAULT_TARGET_MS);
    *w.params.target_ms.write() = applied;
    w.engine.request_exclusive(false);
    *w.params.exclusive.write() = false;
    state.target_drag = None;
    state.queue_drag = None;
    if applied != DEFAULT_TARGET_MS {
        let text = fill(t().target_floor_hit, &[("ms", &applied.to_string())]);
        note(state, text, theme::AMBER);
    }
}

fn about_pane(
    ui: &mut egui::Ui,
    state: &mut EditorUi,
    bundle: Option<&PathBuf>,
    snap: Option<&UiState>,
    w: &Wiring,
) {
    feedback::poll(state);
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        update::row(ui, state, bundle);
        widgets::row_divider(ui);
        language_row(ui);
        widgets::row_divider(ui);
        telemetry_row(ui, state);
    });
    ui.add_space(8.0);
    let line = device_line(w);
    feedback::row(ui, state, bundle.map(|p| p.as_path()), snap, &line);
}

fn language_row(ui: &mut egui::Ui) {
    widgets::settings_row(ui, t().language, |ui| {
        if let Some(pref) = widgets::language_menu(ui) {
            deviceout_i18n::set_preference(pref);
            theme::install_fonts(ui.ctx(), deviceout_i18n::current().script());
        }
    });
}

fn telemetry_row(ui: &mut egui::Ui, state: &mut EditorUi) {
    let mut on = state.telemetry_opt_in;
    let mut changed = false;
    widgets::settings_row(ui, t().usage_stats, |ui| {
        changed = widgets::switch(ui, &mut on).changed();
    });
    if changed {
        state.telemetry_opt_in = on;
        deviceout_update::telemetry::set_enabled(on);
    }
}

fn device_line(w: &Wiring) -> String {
    let id = w.params.device_id.read().clone();
    w.devices
        .read()
        .iter()
        .find(|d| d.id == id)
        .map(|d| format!("{} | {}", d.name, d.mix_format))
        .unwrap_or_else(|| if id.is_empty() { "none".into() } else { id })
}

fn note(state: &mut EditorUi, text: String, color: egui::Color32) {
    state.note = Some((Instant::now(), text, color));
}

fn target_row(ui: &mut egui::Ui, state: &mut EditorUi, w: &Wiring) {
    let floor = w.engine.target_floor_ms();
    let committed = w.engine.target_ms();
    if committed < floor {
        let raised = w.engine.request_target_ms(committed);
        *w.params.target_ms.write() = raised;
        let text = fill(t().target_floor_hit, &[("ms", &raised.to_string())]);
        note(state, text, theme::AMBER);
    }

    let mut picked = None;
    widgets::settings_row(ui, t().heading_target_latency, |ui| {
        picked = widgets::number_combo(
            ui,
            "target_ms",
            widgets::NumberCombo {
                width: COMBO_WIDTH,
                value: w.engine.target_ms(),
                floor,
                ceiling: MAX_TARGET_MS,
                steps: TARGET_MS_STEPS,
                unit: MS,
                blocked: t().step_unavailable,
                scrub: true,
            },
            &mut state.target_drag,
        );
    });
    if let Some(wanted) = picked {
        let applied = w.engine.request_target_ms(wanted);
        *w.params.target_ms.write() = applied;
        if applied != wanted {
            let text = fill(t().target_floor_hit, &[("ms", &applied.to_string())]);
            note(state, text, theme::AMBER);
        }
    }
}

fn queue_row(ui: &mut egui::Ui, state: &mut EditorUi, w: &Wiring, snap: Option<&UiState>) {
    let period_ms = device_period_ms(snap);
    let steps: Vec<u32> = QUEUE_PERIOD_STEPS
        .iter()
        .map(|&n| queue_ms(n, period_ms))
        .collect();

    let mut picked = None;
    widgets::settings_row(ui, t().heading_device_buffer, |ui| {
        picked = widgets::number_combo(
            ui,
            "queue_ms",
            widgets::NumberCombo {
                width: COMBO_WIDTH,
                value: queue_ms(w.engine.queue_periods(), period_ms),
                floor: 0,
                ceiling: u32::MAX,
                steps: &steps,
                unit: MS,
                blocked: t().step_unavailable,
                scrub: false,
            },
            &mut state.queue_drag,
        );
    });
    if let Some(ms) = picked {
        let periods = (f64::from(ms) / period_ms).round() as u32;
        *w.params.queue_periods.write() = w.engine.request_queue_periods(periods);
    }
}

fn poll_refusal(state: &mut EditorUi, w: &Wiring) {
    let Some(refusal) = w.engine.take_exclusive_refusal() else {
        return;
    };
    w.engine.clear_exclusive();
    *w.params.exclusive.write() = false;
    note(state, refusal_text(refusal.kind, t()).into(), theme::AMBER);
}

fn refusal_text(kind: RefusalKind, t: &Strings) -> &'static str {
    match kind {
        RefusalKind::NotAllowed => t.exclusive_not_allowed,
        RefusalKind::InUse => t.exclusive_in_use,
        RefusalKind::Format => t.exclusive_bad_format,
        RefusalKind::Other => t.exclusive_fell_back,
    }
}

fn exclusive_row(ui: &mut egui::Ui, w: &Wiring) {
    let mut on = w.engine.exclusive();
    let mut changed = false;
    widgets::settings_row(ui, t().heading_exclusive, |ui| {
        changed = widgets::switch(ui, &mut on).changed();
    });
    if changed {
        w.engine.request_exclusive(on);
        *w.params.exclusive.write() = on;
    }
}

fn min_period_ms(s: &UiState) -> Option<f64> {
    if s.min_period_frames == 0 || s.sink_rate_hz <= 0.0 {
        return None;
    }
    Some(s.min_period_frames as f64 * 1.0e3 / s.sink_rate_hz)
}

fn device_period_ms(snap: Option<&UiState>) -> f64 {
    snap.map(|s| s.period_frames as f64 * 1.0e3 / s.sink_rate_hz)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .unwrap_or(ASSUMED_PERIOD_MS)
}

fn queue_ms(periods: u32, period_ms: f64) -> u32 {
    (f64::from(periods) * period_ms).round().max(1.0) as u32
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

fn idle_section(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(t().engine_idle)
                .size(13.0)
                .color(theme::TEXT_DIM),
        );
        ui.add_space(12.0);
    });
}

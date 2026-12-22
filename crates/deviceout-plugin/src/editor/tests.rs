use super::*;
use deviceout_sink::DeviceInfo;
use deviceout_update::Blocked;

struct DeviceCardHarness {
    ctx: egui::Context,
    wiring: Wiring,
    snapshot: Option<UiState>,
    time: f64,
}

impl DeviceCardHarness {
    fn new(name: &str) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let params = Arc::new(DeviceOutParams::default());
        *params.device_id.write() = "test-device".into();
        let device = DeviceInfo {
            id: "test-device".into(),
            name: name.into(),
            is_default: false,
            mix_format: StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::F32,
            },
        };

        Self {
            ctx,
            wiring: Wiring {
                params,
                engine: Arc::new(EngineController::default()),
                devices: Arc::new(vec![device].into()),
            },
            snapshot: None,
            time: 0.0,
        }
    }

    fn click(&mut self, width: f32, pos: egui::Pos2) {
        self.frame(
            width,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        self.frame(
            width,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    fn open_menu(&mut self, width: f32, name: &str) -> Vec<egui::epaint::TextShape> {
        let (_, text) = self.frame(width, Vec::new());
        let selected = text
            .iter()
            .find(|text| text.galley.job.text == name)
            .unwrap();
        self.click(width, selected.pos + egui::vec2(5.0, 5.0));
        self.frame(width, Vec::new()).1
    }

    fn frame(
        &mut self,
        width: f32,
        events: Vec<egui::Event>,
    ) -> (egui::Rect, Vec<egui::epaint::TextShape>) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 560.0),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut card_rect = egui::Rect::NOTHING;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(theme::root_frame())
                .show(ctx, |ui| {
                    theme::card_frame().show(ui, |ui| {
                        device_section(ui, &self.wiring, self.snapshot.as_ref());
                    });
                    card_rect = ui.min_rect();
                });
        });
        let mut text = Vec::new();
        for clipped in output.shapes {
            collect_text(clipped.shape, &mut text);
        }
        (card_rect, text)
    }
}

fn running_snapshot() -> UiState {
    UiState {
        state: deviceout_engine::EngineState::Running,
        error: None,
        fill_fraction: 0.47,
        target_fraction: 0.5,
        capacity_frames: 8_192,
        target_frames: 4_096.0,
        min_target_frames: 1_216,
        exclusive: false,
        exclusive_refusal: None,
        drift_ppm: Some(-1.77),
        raw_drift_ppm: -1.77,
        underruns: 3,
        overruns: 1,
        dropout_seconds: 0.4,
        clamp_events: 2,
        sink_rate_hz: 48_000.0,
        period_frames: 480,
        min_period_frames: 128,
        latency_ms: 50.0,
        device_starvations: 5,
        reconnects: 1,
        frames_discarded: 960,
    }
}

fn render_body(snapshot: Option<UiState>, tab: usize) -> f32 {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let params = Arc::new(DeviceOutParams::default());
    *params.device_id.write() = "test-device".into();
    let wiring = Wiring {
        params,
        engine: Arc::new(EngineController::default()),
        devices: Arc::new(Devices::from(vec![DeviceInfo {
            id: "test-device".into(),
            name: "CABLE Input (VB-Audio Virtual Cable)".into(),
            is_default: false,
            mix_format: StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::F32,
            },
        }])),
    };
    let mut state = EditorUi {
        tab,
        ..EditorUi::default()
    };
    let mut height = 0.0;
    for step in 1..=2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32),
            )),
            time: Some(f64::from(step) * 0.1),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(theme::root_frame())
                .show(ctx, |ui| {
                    state.tab = tab;
                    let top = ui.cursor().top();
                    body(ui, &mut state, &wiring, None, snapshot.as_ref());
                    height = ui.cursor().top() - top;
                });
        });
    }
    height
}

#[test]
fn a_blocked_step_never_prints_on_top_of_its_value() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut drag = None;
    let mut time = 0.0;
    let mut shapes: Vec<egui::epaint::TextShape> = Vec::new();
    let mut arrow = egui::Pos2::ZERO;

    for step in 0..4 {
        time += 0.1;
        let events = match step {
            1 => vec![
                egui::Event::PointerMoved(arrow),
                egui::Event::PointerButton {
                    pos: arrow,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            2 => vec![egui::Event::PointerButton {
                pos: arrow,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(theme::root_frame())
                .show(ctx, |ui| {
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::settings_row(ui, t().heading_target_latency, |ui| {
                            widgets::number_combo(
                                ui,
                                "target_ms",
                                widgets::NumberCombo {
                                    width: COMBO_WIDTH,
                                    value: 50,
                                    floor: 35,
                                    ceiling: MAX_TARGET_MS,
                                    steps: TARGET_MS_STEPS,
                                    unit: MS,
                                    blocked: t().step_unavailable,
                                    scrub: true,
                                },
                                &mut drag,
                            );
                        });
                    });
                });
        });
        shapes.clear();
        for clipped in output.shapes {
            collect_text(clipped.shape, &mut shapes);
        }
        if step == 0 {
            let unit = shapes
                .iter()
                .find(|text| text.galley.job.text == MS)
                .expect("the combo prints its unit");
            arrow = egui::pos2(
                unit.pos.x + unit.galley.rect.width() + 26.0,
                unit.pos.y + 6.0,
            );
        }
    }

    let blocked = t().step_unavailable;
    let hints: Vec<_> = shapes
        .iter()
        .filter(|text| text.galley.job.text == blocked)
        .collect();
    assert_eq!(hints.len(), 3, "expected 10, 20 and 30 ms to be blocked");

    for hint in hints {
        let row = hint.pos.y;
        let label = shapes
            .iter()
            .filter(|text| text.galley.job.text != blocked)
            .find(|text| (text.pos.y - row).abs() < 6.0)
            .expect("every hint sits beside a value");
        assert!(
            label.pos.x + label.galley.rect.width() <= hint.pos.x,
            "{:?} reaches {} but the hint starts at {}",
            label.galley.job.text,
            label.pos.x + label.galley.rect.width(),
            hint.pos.x
        );
        assert!(
            hint.pos.x + hint.galley.rect.width() <= crate::EDITOR_WIDTH as f32,
            "the hint runs past the window"
        );
    }
}

#[test]
fn the_shortest_period_is_only_reported_when_the_device_names_one() {
    let mut s = running_snapshot();
    assert_eq!(min_period_ms(&s), Some(128.0 * 1.0e3 / 48_000.0));

    s.min_period_frames = 0;
    assert_eq!(min_period_ms(&s), None);

    s.min_period_frames = 128;
    s.sink_rate_hz = 0.0;
    assert_eq!(min_period_ms(&s), None);
}

#[test]
fn every_tab_fits_the_plugin_window() {
    const HEADROOM: f32 = 24.0;
    let budget = crate::EDITOR_HEIGHT as f32 - 32.0;
    let mut worst = (0usize, 0usize, 0.0f32);
    for tab in 0..3 {
        for (case, snapshot) in [None, Some(running_snapshot()), Some(failed_snapshot())]
            .into_iter()
            .enumerate()
        {
            let height = render_body(snapshot, tab);
            if height > worst.2 {
                worst = (tab, case, height);
            }
        }
    }

    let (tab, case, height) = worst;
    assert!(
        height + HEADROOM <= budget,
        "面板不再滚动，最高的一页（标签 {tab}、快照 {case}）要 {height} 像素，可用 {budget}，余量不足 {HEADROOM}"
    );
}

#[test]
fn a_settings_row_keeps_one_line_in_every_language() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for lang in deviceout_i18n::Lang::ALL {
        let strings = lang.strings();
        for label in [
            strings.heading_target_latency,
            strings.heading_device_buffer,
            strings.heading_exclusive,
            strings.usage_stats,
            strings.language,
        ] {
            let mut height = 0.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(theme::root_frame())
                    .show(ctx, |ui| {
                        theme::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            widgets::settings_row(ui, label, |ui| {
                                let mut on = false;
                                widgets::switch(ui, &mut on);
                            });
                            height = ui.min_rect().height();
                        });
                    });
            });
            assert!(
                height <= 48.0,
                "{} row for {label:?} grew to {height}",
                lang.tag()
            );
        }
    }
}

fn failed_snapshot() -> UiState {
    UiState {
        state: deviceout_engine::EngineState::Failed,
        error: Some(Fault {
            kind: FaultKind::ChannelMismatch {
                device: 8,
                source: 2,
            },
            detail: "设备 8 声道，DAW 2 声道，不一致".into(),
            attempt: 0,
        }),
        fill_fraction: 0.0,
        target_fraction: 0.0,
        capacity_frames: 0,
        target_frames: 0.0,
        min_target_frames: 0,
        exclusive: false,
        exclusive_refusal: None,
        drift_ppm: None,
        raw_drift_ppm: 0.0,
        underruns: 0,
        overruns: 0,
        dropout_seconds: 0.0,
        clamp_events: 0,
        sink_rate_hz: 48_000.0,
        period_frames: 0,
        min_period_frames: 0,
        latency_ms: 0.0,
        device_starvations: 0,
        reconnects: 0,
        frames_discarded: 0,
    }
}

#[test]
fn every_fault_kind_uses_the_requested_language() {
    for lang in deviceout_i18n::Lang::ALL {
        let strings = lang.strings();
        let mismatch = fill(
            strings.fault_channel_mismatch,
            &[("device", "8"), ("source", "2")],
        );
        for (kind, expected) in [
            (FaultKind::DeviceNotFound, strings.fault_device_not_found),
            (FaultKind::DeviceLost, strings.fault_device_lost),
            (
                FaultKind::ChannelMismatch {
                    device: 8,
                    source: 2,
                },
                mismatch.as_str(),
            ),
            (
                FaultKind::UnsupportedFormat,
                strings.fault_unsupported_format,
            ),
            (FaultKind::ComInit, strings.fault_audio_system),
            (FaultKind::Enumeration, strings.fault_audio_system),
            (FaultKind::StreamInit, strings.fault_stream_init),
            (FaultKind::Stream, strings.fault_stream),
            (FaultKind::Resample, strings.fault_resample),
            (FaultKind::Config, strings.fault_engine),
            (FaultKind::Thread, strings.fault_engine),
        ] {
            let mut fault = Fault {
                kind,
                detail: "不应显示的内部诊断信息".into(),
                attempt: 0,
            };
            assert_eq!(fault_text(&fault, strings), expected, "{}", lang.tag());
            fault.attempt = 3;
            assert_eq!(
                fault_text(&fault, strings),
                fill(
                    strings.fault_retry,
                    &[("message", expected), ("attempt", "3")]
                ),
                "{}",
                lang.tag()
            );
        }
    }
}

#[test]
fn fault_tooltip_uses_the_localized_message_and_wraps_within_the_window() {
    let mut harness = DeviceCardHarness::new("USB DAC");
    let snapshot = failed_snapshot();
    let fault = snapshot.error.as_ref().unwrap();
    let message = fault_text(fault, t());
    let detail = fault.detail.clone();
    harness.snapshot = Some(snapshot);
    let (card, text) = harness.frame(240.0, Vec::new());
    assert!(card.right() <= 223.0);
    let alert = text
        .iter()
        .find(|text| text.galley.job.text == message)
        .unwrap();
    assert!(alert.galley.rows.len() > 1);
    let pointer = alert.pos + egui::vec2(5.0, 5.0);
    harness.frame(240.0, vec![egui::Event::PointerMoved(pointer)]);
    harness.time += 1.0;
    harness.frame(240.0, Vec::new());
    let (_, text) = harness.frame(240.0, Vec::new());
    let messages: Vec<_> = text
        .iter()
        .filter(|text| text.galley.job.text == message)
        .collect();
    assert_eq!(messages.len(), 2);
    assert!(text.iter().all(|text| text.galley.job.text != detail));
    for message in messages {
        assert!(message.pos.x + message.galley.rect.right() <= 240.0);
    }
}

#[test]
fn update_failure_tooltips_use_localized_guidance_in_every_language() {
    let raw_error = "feed signature rejected: 内部错误详情";
    for lang in deviceout_i18n::Lang::ALL {
        let strings = lang.strings();
        let check_failed = deviceout_update::State {
            last_error: Some(raw_error.into()),
            ..Default::default()
        };
        let (status, color, tip) =
            update::status_text("1.1.0", None, &check_failed, None, false, strings);
        assert_eq!(status, strings.check_failed);
        assert_eq!(color, theme::RED);
        assert_eq!(tip.as_deref(), Some(strings.check_failed_tip));
        assert_ne!(tip.as_deref(), Some(raw_error));
        assert!(!strings.check_failed_tip.trim().is_empty());

        let install_failed = deviceout_update::State {
            last_install_error: Some(raw_error.into()),
            ..check_failed
        };
        let (status, color, tip) =
            update::status_text("1.1.0", None, &install_failed, None, false, strings);
        assert_eq!(status, strings.install_failed);
        assert_eq!(color, theme::RED);
        assert_eq!(tip.as_deref(), Some(strings.install_failed_tip));
        assert_ne!(tip.as_deref(), Some(raw_error));
        assert!(!strings.install_failed_tip.trim().is_empty());

        let (status, _, tip) =
            update::status_text("1.1.0", None, &install_failed, None, true, strings);
        assert_eq!(status, strings.checking_status);
        assert!(tip.is_none());

        if lang != deviceout_i18n::Lang::En {
            let english = deviceout_i18n::Lang::En.strings();
            assert_ne!(strings.check_failed_tip, english.check_failed_tip);
            assert_ne!(strings.install_failed_tip, english.install_failed_tip);
        }
    }
}

#[test]
fn a_blocked_updater_says_why_instead_of_the_last_result() {
    let failed = deviceout_update::State {
        last_error: Some("offline".into()),
        ..Default::default()
    };
    for lang in deviceout_i18n::Lang::ALL {
        let s = lang.strings();
        for (blocked, status, tip) in [
            (Blocked::NotInstalled, s.update_manual, s.update_manual_tip),
            (
                Blocked::HostElevated,
                s.update_elevated,
                s.update_elevated_tip,
            ),
        ] {
            let (text, _, hint) =
                update::status_text("1.2.1", None, &failed, Some(blocked), false, s);
            assert_eq!(text, status);
            assert_eq!(hint.as_deref(), Some(tip));
            assert!(!status.is_empty() && !tip.is_empty(), "{}", lang.tag());
        }
        assert!(!s.feedback_on_github.is_empty(), "{}", lang.tag());
    }
}

#[test]
fn asking_for_exclusive_is_not_undone_by_the_shared_stream_it_replaces() {
    let mut h = BodyHarness::new();
    h.state.tab = TAB_TUNE;
    h.wiring.engine.request_exclusive(true);
    h.frame(Vec::new());
    assert!(
        h.wiring.engine.exclusive(),
        "旧的共享流还没停就被当成独占失败"
    );
    assert!(h.state.note.is_none());
}

#[test]
fn every_refusal_has_its_own_words_in_every_language() {
    for lang in deviceout_i18n::Lang::ALL {
        let texts = [
            RefusalKind::NotAllowed,
            RefusalKind::InUse,
            RefusalKind::Format,
            RefusalKind::Other,
        ]
        .map(|kind| refusal_text(kind, lang.strings()));
        for (i, text) in texts.iter().enumerate() {
            assert!(!text.is_empty(), "{}", lang.tag());
            assert!(!texts[..i].contains(text), "{}: {text}", lang.tag());
        }
    }
}

#[test]
fn feedback_diagnostics_preserve_the_original_engine_error() {
    let snapshot = failed_snapshot();
    let diagnostics = feedback::session_diag(Some(&snapshot), "USB DAC");
    assert!(diagnostics.contains("engine_error=设备 8 声道，DAW 2 声道，不一致"));
}

fn collect_text(shape: egui::Shape, text: &mut Vec<egui::epaint::TextShape>) {
    match shape {
        egui::Shape::Text(shape) => text.push(shape),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_text(shape, text);
            }
        }
        _ => {}
    }
}

#[test]
fn long_device_names_stay_within_the_card() {
    for name in [
        "USB Audio Interface with a very long manufacturer and model name (Output channels 1 and 2)",
        "長いデバイス名のオーディオインターフェース（ステレオ出力チャンネル１と２）",
        "超长设备名称的音频接口（专业录音设备的立体声输出通道一和二）",
    ] {
        let mut harness = DeviceCardHarness::new(name);
        for width in [240.0, 440.0, 640.0] {
            let (card, text) = harness.frame(width, Vec::new());
            assert!(card.right() <= width - 18.0 + 1.0, "{name}: {card:?}");
            let selected = text.iter().find(|text| text.galley.job.text == name).unwrap();
            assert_eq!(selected.galley.rows.len(), 1);
            let text_right = selected.pos.x + selected.galley.rect.right();
            let refresh_left = card.right() - 14.0 - 34.0;
            assert!(text_right < refresh_left, "{name}: {text_right}");
            if width == 240.0 {
                assert!(selected.galley.elided);
            }
        }
    }
}

#[test]
fn short_device_names_are_not_elided() {
    let name = "USB DAC";
    let mut harness = DeviceCardHarness::new(name);
    let (_, text) = harness.frame(440.0, Vec::new());
    let selected = text
        .iter()
        .find(|text| text.galley.job.text == name)
        .unwrap();
    assert!(!selected.galley.elided);
}

#[test]
fn hovering_a_truncated_device_name_shows_the_full_name() {
    let name = "USB Audio Interface with a very long manufacturer and model name (Output channels 1 and 2)";
    let mut harness = DeviceCardHarness::new(name);
    let (_, text) = harness.frame(440.0, Vec::new());
    let selected = text
        .iter()
        .find(|text| text.galley.job.text == name)
        .unwrap();
    assert!(selected.galley.elided);
    let pointer = selected.pos + egui::vec2(5.0, 5.0);
    harness.frame(440.0, vec![egui::Event::PointerMoved(pointer)]);
    harness.time += 1.0;
    harness.frame(440.0, Vec::new());
    let (_, text) = harness.frame(440.0, Vec::new());
    let tooltip = text
        .iter()
        .find(|text| text.galley.job.text == name && !text.galley.elided)
        .expect("悬浮提示应显示完整设备名称");
    assert!(tooltip.pos.x >= 0.0);
    assert!(tooltip.pos.x + tooltip.galley.rect.right() <= 440.0);
}

#[test]
fn hovering_a_short_device_name_does_not_show_a_tooltip() {
    let name = "USB DAC";
    let mut harness = DeviceCardHarness::new(name);
    let (_, text) = harness.frame(440.0, Vec::new());
    let selected = text
        .iter()
        .find(|text| text.galley.job.text == name)
        .unwrap();
    let pointer = selected.pos + egui::vec2(5.0, 5.0);
    harness.frame(440.0, vec![egui::Event::PointerMoved(pointer)]);
    harness.time += 1.0;
    harness.frame(440.0, Vec::new());
    let (_, text) = harness.frame(440.0, Vec::new());
    assert_eq!(
        text.iter()
            .filter(|text| text.galley.job.text == name)
            .count(),
        1
    );
}

#[test]
fn an_open_device_menu_never_shows_duplicate_name_tooltips() {
    let name = "USB Audio Interface with a very long manufacturer and model name (Output channels 1 and 2)";
    let mut harness = DeviceCardHarness::new(name);
    let text = harness.open_menu(440.0, name);
    let option = text
        .iter()
        .find(|text| text.galley.job.text == name && !text.galley.elided)
        .unwrap();
    let option_pointer = option.pos + egui::vec2(5.0, 5.0);
    let selected = text
        .iter()
        .find(|text| text.galley.job.text == name && text.galley.elided)
        .unwrap();
    let selected_pointer = selected.pos + egui::vec2(5.0, 5.0);

    for pointer in [option_pointer, selected_pointer] {
        harness.frame(440.0, vec![egui::Event::PointerMoved(pointer)]);
        harness.time += 1.0;
        harness.frame(440.0, Vec::new());
        let (_, text) = harness.frame(440.0, Vec::new());
        assert_eq!(
            text.iter()
                .filter(|text| text.galley.job.text == name)
                .count(),
            2
        );
    }

    harness.click(440.0, option_pointer);
    let (_, text) = harness.frame(440.0, Vec::new());
    assert_eq!(
        text.iter()
            .filter(|text| text.galley.job.text == name)
            .count(),
        1
    );
    assert_eq!(*harness.wiring.params.device_id.read(), "test-device");
}

#[test]
fn device_options_align_labels_and_distinguish_selection_from_hover() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let names = [
        "USB DAC",
        "USB Audio Interface with a very long manufacturer and model name (Output channels 1 and 2)",
    ];
    let mut rows = Vec::new();
    let mut draw = |events| {
        rows.clear();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 560.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    rows.push(widgets::device_option(ui, names[0], true));
                    rows.push(widgets::device_option(ui, names[1], false));
                });
            },
        );
        (output, rows.clone())
    };
    let (_, rows) = draw(Vec::new());
    let (output, rows) = draw(vec![egui::Event::PointerMoved(rows[1].rect.center())]);
    assert!(!rows[0].hovered());
    assert!(rows[1].hovered());
    assert_eq!(rows[0].rect.width(), rows[1].rect.width());
    assert!(rows[1].rect.height() > rows[0].rect.height());
    assert!((rows[1].rect.top() - rows[0].rect.bottom() - 2.0).abs() < 0.1);

    let shapes: Vec<_> = output.shapes.iter().map(|clipped| &clipped.shape).collect();
    let checkmarks = shapes.iter().filter(|shape| {
        matches!(shape, egui::Shape::Path(path) if path.points.len() == 3 && path.stroke.width == 1.6)
    }).count();
    assert_eq!(checkmarks, 1);
    for (row, fill) in rows.iter().zip([theme::MENU_SELECTED, theme::MENU_HOVER]) {
        assert!(shapes.iter().any(|shape| {
            matches!(shape, egui::Shape::Rect(rect)
                if rect.rect == row.rect && rect.fill == fill && rect.corner_radius == theme::CORNER_SMALL)
        }));
    }
    assert!(!shapes
        .iter()
        .any(|shape| { matches!(shape, egui::Shape::LineSegment { .. }) }));
    assert!(shapes.iter().any(|shape| {
        matches!(shape, egui::Shape::Path(path)
            if path.stroke.width == 1.6 && path.points.iter().all(|point| point.x > rows[0].rect.right() - 20.0))
    }));
    let mut text = Vec::new();
    for clipped in output.shapes {
        collect_text(clipped.shape, &mut text);
    }
    assert_eq!(text[0].pos.x, text[1].pos.x);
    assert!(!text[1].galley.elided);
    assert!(text[1].galley.rows.len() > 1);
    assert!(text[1].pos.x + text[1].galley.rect.right() <= rows[1].rect.right() - 11.0);

    ctx.memory_mut(|memory| memory.request_focus(rows[1].id));
    let (output, rows) = draw(Vec::new());
    assert!(rows[1].has_focus());
    assert!(output.shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(rect)
            if rect.rect == rows[1].rect.shrink(1.0) && rect.stroke.color == theme::TEXT_DIM)
    }));
    let (_, rows) = draw(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(rows[1].clicked());
}

#[test]
fn device_picker_popup_matches_trigger_width_and_stays_inside_the_window() {
    fn popup_rect(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == theme::MENU => Some(rect.rect),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(popup_rect),
            _ => None,
        }
    }

    for (width, height, top) in [
        (240.0, 560.0, 0.0),
        (440.0, 560.0, 0.0),
        (440.0, 360.0, 260.0),
    ] {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut time = 0.0;
        let mut draw = |events| {
            time += 0.1;
            let mut trigger = egui::Rect::NOTHING;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add_space(top);
                        trigger = widgets::device_picker(ui, "USB DAC", |ui| {
                            for index in 0..20 {
                                widgets::device_option(
                                    ui,
                                    &format!("Audio output {index}"),
                                    index == 0,
                                );
                            }
                        })
                        .rect;
                    });
                },
            );
            (trigger, output)
        };
        let (trigger, _) = draw(Vec::new());
        let pointer = trigger.center();
        draw(vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        draw(vec![egui::Event::PointerButton {
            pos: pointer,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let (_, output) = draw(Vec::new());
        let popup = output
            .shapes
            .iter()
            .find_map(|clipped| popup_rect(&clipped.shape))
            .expect("设备浮层应可见");
        assert!(
            (popup.width() - trigger.width()).abs() < 1.0,
            "{popup:?} {trigger:?}"
        );
        assert!((popup.left() - trigger.left()).abs() < 1.0);
        assert!(popup.top() >= 0.0 && popup.bottom() <= height);
        if top == 0.0 {
            assert!((popup.top() - trigger.bottom() - 5.0).abs() < 1.0);
        } else {
            assert!((trigger.top() - popup.bottom() - 5.0).abs() < 1.0);
        }
        draw(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let (_, output) = draw(Vec::new());
        assert!(output
            .shapes
            .iter()
            .all(|clipped| popup_rect(&clipped.shape).is_none()));
    }
}

#[test]
fn device_picker_supports_keyboard_open_and_selection() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut chosen = 0;
    let mut time = 0.0;
    let mut draw = |events| {
        time += 0.1;
        let mut trigger = None;
        let mut options = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    trigger = Some(widgets::device_picker(ui, "USB DAC", |ui| {
                        for (index, label) in ["USB DAC", "Headphones"].iter().enumerate() {
                            let response = widgets::device_option(ui, label, chosen == index);
                            if response.clicked() {
                                chosen = index;
                                ui.memory_mut(|memory| memory.close_popup());
                            }
                            options.push(response);
                        }
                    }));
                });
            },
        );
        (trigger.unwrap(), options, chosen)
    };
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let (trigger, _, _) = draw(Vec::new());
    ctx.memory_mut(|memory| memory.request_focus(trigger.id));
    draw(vec![enter.clone()]);
    let (_, options, _) = draw(Vec::new());
    assert_eq!(options.len(), 2);
    ctx.memory_mut(|memory| memory.request_focus(options[1].id));
    let (_, _, chosen) = draw(vec![enter]);
    assert_eq!(chosen, 1);
    let (_, options, _) = draw(Vec::new());
    assert!(options.is_empty());
}

#[test]
fn clicking_outside_the_device_menu_closes_it() {
    let name = "USB DAC";
    let mut harness = DeviceCardHarness::new(name);
    harness.open_menu(440.0, name);
    harness.click(440.0, egui::pos2(420.0, 540.0));
    let (_, text) = harness.frame(440.0, Vec::new());
    assert_eq!(
        text.iter()
            .filter(|text| text.galley.job.text == name)
            .count(),
        1
    );
}

#[test]
fn device_menu_wraps_long_names_without_widening_the_window() {
    let name = "USB Audio Interface with a very long manufacturer and model name (Output channels 1 and 2)";
    let mut harness = DeviceCardHarness::new(name);
    let width = 440.0;
    let text = harness.open_menu(width, name);
    let option = text
        .iter()
        .find(|text| text.galley.job.text == name && !text.galley.elided)
        .expect("展开的菜单应显示完整设备名称");
    assert!(option.galley.rows.len() > 1);
    assert!(
        option.pos.x + option.galley.rect.right() <= width,
        "菜单文字位置 {:?}，边界 {:?}",
        option.pos,
        option.galley.rect
    );
}

struct BodyHarness {
    ctx: egui::Context,
    wiring: Wiring,
    state: EditorUi,
    snapshot: Option<UiState>,
    time: f64,
}

impl BodyHarness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let params = Arc::new(DeviceOutParams::default());
        *params.device_id.write() = "cable".into();
        let device = |id: &str, name: &str| DeviceInfo {
            id: id.into(),
            name: name.into(),
            is_default: false,
            mix_format: StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::F32,
            },
        };

        Self {
            ctx,
            wiring: Wiring {
                params,
                engine: Arc::new(EngineController::default()),
                devices: Arc::new(Devices::from(vec![
                    device("cable", "CABLE Input (VB-Audio Virtual Cable)"),
                    device("realtek", "Realtek Digital Output"),
                ])),
            },
            state: EditorUi::default(),
            snapshot: Some(running_snapshot()),
            time: 0.0,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (egui::Rect, Vec<egui::epaint::TextShape>) {
        self.time += 0.1;
        let ctx = self.ctx.clone();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut rect = egui::Rect::NOTHING;
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(theme::root_frame())
                .show(ctx, |ui| {
                    body(
                        ui,
                        &mut self.state,
                        &self.wiring,
                        None,
                        self.snapshot.as_ref(),
                    );
                    rect = ui.min_rect();
                });
        });
        let mut text = Vec::new();
        for clipped in output.shapes {
            collect_text(clipped.shape, &mut text);
        }
        (rect, text)
    }

    fn click(&mut self, pos: egui::Pos2) -> (egui::Rect, Vec<egui::epaint::TextShape>) {
        self.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        self.frame(Vec::new())
    }
}

#[test]
fn opening_the_device_menu_leaves_the_panel_where_it_was() {
    let mut h = BodyHarness::new();
    h.frame(Vec::new());
    let (before, text) = h.frame(Vec::new());

    let trigger = text
        .iter()
        .find(|shape| shape.galley.job.text.starts_with("CABLE Input"))
        .expect("面板上没有设备选择器")
        .pos;
    let (after, opened) = h.click(trigger + egui::vec2(5.0, 5.0));

    assert!(
        opened
            .iter()
            .any(|shape| shape.galley.job.text == "Realtek Digital Output"),
        "设备菜单没有打开"
    );
    assert_eq!(before, after, "点开设备菜单后面板被挤动或撑开了");
}

#[test]
fn the_window_size_is_not_restored_from_a_saved_project() {
    let params = DeviceOutParams::default();
    let mut state = Vec::new();
    params.serialize_fields().keys().for_each(|key| {
        state.push(key.clone());
    });

    assert!(
        !state.iter().any(|key| key == "editor-state"),
        "窗口尺寸仍在随工程存档，旧工程会把窗口钉死在老版本的高度上：{state:?}"
    );
}

#[test]
fn the_update_button_hugs_the_right_edge_like_every_other_control() {
    let mut h = BodyHarness::new();
    h.state.tab = TAB_ABOUT;
    h.frame(Vec::new());
    let (panel, text) = h.frame(Vec::new());

    let button = text
        .iter()
        .find(|shape| shape.galley.job.text == t().check_updates)
        .expect("关于页上没有检查更新按钮");
    let center = button.pos.x + button.galley.size().x / 2.0;

    assert!(
        center > panel.center().x,
        "检查更新按钮贴在状态文字后面而不是右边缘：中心 {center}，面板中线 {}",
        panel.center().x
    );
}

#[test]
fn a_truncated_alert_shows_one_tooltip_not_two() {
    let mut h = BodyHarness::new();
    h.snapshot = Some(UiState {
        underruns: 1_000_000_000_000_000,
        overruns: 1_000_000_000_000_000,
        dropout_seconds: 1_234_567_890.5,
        ..running_snapshot()
    });
    h.frame(Vec::new());
    let (_, text) = h.frame(Vec::new());

    let alert = text
        .iter()
        .find(|shape| shape.galley.elided && shape.galley.job.text.contains("1000000000000000"))
        .expect("面板上没有被截断的断流提示");
    let full = alert.galley.job.text.clone();
    let pointer = alert.pos + egui::vec2(5.0, 5.0);

    h.frame(vec![egui::Event::PointerMoved(pointer)]);
    h.time += 1.0;
    h.frame(Vec::new());
    let (_, text) = h.frame(Vec::new());

    assert_eq!(
        text.iter()
            .filter(|shape| shape.galley.job.text == full)
            .count(),
        2,
        "截断的提示行本身一份、悬停提示一份，多出来的是重复弹出的提示"
    );
}

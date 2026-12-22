use super::*;
use deviceout_i18n::Lang;
use deviceout_update::State;

fn wiring() -> Wiring {
    let params = Arc::new(DeviceOutParams::default());
    *params.device_id.write() = "test-device".into();
    let device = DeviceInfo {
        id: "test-device".into(),
        name: "CABLE Input (VB-Audio Virtual Cable)".into(),
        is_default: false,
        mix_format: StreamFormat {
            sample_rate: 48_000,
            channels: 2,
            sample_format: SampleFormat::F32,
        },
    };
    Wiring {
        params,
        engine: Arc::new(EngineController::default()),
        devices: Arc::new(vec![device].into()),
        levels: Arc::default(),
        wave: Arc::default(),
    }
}

fn show(state: &mut EditorUi, w: &Wiring) {
    let ctx = egui::Context::default();
    install(&ctx);
    let size = egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        time: Some(0.1),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| body(ui, state, w, None));
    });
}

fn snapshot_with(stream: usize, state: EngineState, dropouts: u64) -> Snapshot {
    Snapshot {
        stream,
        state,
        error: None,
        fill_fraction: 0.5,
        capacity_frames: 8_192,
        target_frames: 4_096.0,
        min_target_frames: 1_216,
        exclusive: false,
        exclusive_refusal: None,
        drift_ppm: Some(-1.77),
        raw_drift_ppm: -1.77,
        underruns: dropouts,
        overruns: 0,
        dropout_seconds: 0.0,
        clamp_events: 0,
        sink_rate_hz: 48_000.0,
        period_frames: 480,
        latency_ms: 80.0,
        device_starvations: 0,
        reconnects: 0,
        frames_discarded: 0,
    }
}

fn failed(kind: FaultKind, detail: &str) -> Snapshot {
    Snapshot {
        error: Some(Fault {
            kind,
            detail: detail.into(),
            attempt: 3,
        }),
        ..snapshot_with(1, EngineState::Failed, 0)
    }
}

#[test]
fn the_window_matches_the_panel() {
    let size = egui::vec2(crate::EDITOR_WIDTH as f32, crate::EDITOR_HEIGHT as f32);
    assert_eq!(size, panel::WINDOW);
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
fn device_names_split_into_the_port_and_its_card() {
    for (full, parts) in [
        ("扬声器 (Realtek(R) Audio)", ("扬声器", "Realtek(R) Audio")),
        (
            "Speakers (2- High Definition Audio Device)",
            ("Speakers", "2- High Definition Audio Device"),
        ),
        ("S82", ("S82", "")),
        ("Weird) name (", ("Weird) name (", "")),
    ] {
        assert_eq!(split_name(full), parts);
    }
}

#[test]
fn only_dropouts_that_happen_while_watching_raise_the_alert() {
    let start = Instant::now();
    let running = |stream, count| Some(snapshot_with(stream, EngineState::Running, count));
    let mut dropouts = Dropouts::default();

    dropouts.watch(running(1, 5).as_ref(), start);
    assert!(dropouts.alert.is_none());
    dropouts.watch(running(1, 6).as_ref(), start);
    assert!(dropouts.alert.is_some());
    dropouts.watch(running(1, 6).as_ref(), start + DROPOUT_SHOWN);
    assert!(dropouts.alert.is_none());

    dropouts.watch(running(2, 0).as_ref(), start + DROPOUT_SHOWN);
    assert!(dropouts.alert.is_none());
    dropouts.watch(running(2, 1).as_ref(), start + DROPOUT_SHOWN);
    assert!(dropouts.alert.is_some());
}

#[test]
fn the_alert_offers_what_helps_against_its_cause() {
    let engine = EngineController::default();
    let running = |host, device, overruns| Snapshot {
        device_starvations: device,
        overruns,
        ..snapshot_with(1, EngineState::Running, host)
    };
    let mut state = EditorUi::default();
    let mut offered = |snap: Snapshot| {
        state.dropouts.watch(Some(&snap), Instant::now());
        let shown = alert(&state, Some(&snap), &engine);
        state.dropouts.alert = None;
        shown.map(|a| a.action.map(|(_, action)| action))
    };
    assert_eq!(offered(running(0, 0, 0)), None);
    assert_eq!(offered(running(0, 0, 9)), None);
    let raise = panel::raise_latency(t(), engine.target_ms(), MAX_TARGET_MS);
    assert_eq!(offered(running(1, 0, 9)), Some(raise.map(|r| r.1)));
    engine.request_queue_periods(2);
    assert_eq!(offered(running(1, 1, 9)), Some(Some(Action::Queue(3))));
    engine.request_queue_periods(4);
    assert_eq!(offered(running(1, 2, 9)), Some(None));
}

#[test]
fn a_fault_outranks_a_notice_and_a_notice_outranks_a_dropout() {
    let (mut state, engine) = (EditorUi::default(), EngineController::default());
    let running = snapshot_with(1, EngineState::Running, 0);
    assert_eq!(alert(&state, Some(&running), &engine), None);

    state.dropouts.alert = Some((Late::Host, Instant::now()));
    let shown = |state: &EditorUi, snap: &Snapshot| alert(state, Some(snap), &engine).unwrap().text;
    assert_eq!(shown(&state, &running), t().dropout_detected);

    state.notice = Some((draw::AMBER, "refused".into()));
    assert_eq!(shown(&state, &running), "refused");

    let lost = failed(FaultKind::DeviceLost, "");
    assert_eq!(shown(&state, &lost), t().fault_device_lost);
}

#[test]
fn a_lost_device_stays_amber_until_it_plays_again() {
    let (state, engine) = (EditorUi::default(), EngineController::default());
    for (engine_state, tone) in [
        (EngineState::Running, draw::AMBER),
        (EngineState::Reconnecting, draw::AMBER),
        (EngineState::Priming, draw::AMBER),
        (EngineState::Failed, draw::RED),
    ] {
        let snap = Snapshot {
            state: engine_state,
            ..failed(FaultKind::DeviceLost, "")
        };
        let shown = alert(&state, Some(&snap), &engine).unwrap();
        assert_eq!(shown.tone, tone, "{engine_state:?}");
    }
}

#[test]
fn two_quiet_seconds_mean_no_signal() {
    assert!(is_quiet(|_| 0.0));
    assert!(!is_quiet(|ago_s| if ago_s > 1.9 { 0.02 } else { 0.0 }));
    assert!(is_quiet(|ago_s| if ago_s > QUIET_S { 0.02 } else { 0.0 }));
}

#[test]
fn the_latency_tail_glides_over_jitter_and_follows_a_jump() {
    let near = follow_lag(0.10, 0.12);
    assert!((0.10..0.105).contains(&near), "{near}");
    assert_eq!(follow_lag(0.10, 1.0), 1.0);
}

#[test]
fn every_fault_kind_uses_the_requested_language() {
    for lang in Lang::ALL {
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
            let fault = Fault {
                kind,
                detail: "不应显示的内部诊断信息".into(),
                attempt: 3,
            };
            assert_eq!(fault_text(&fault, strings), expected, "{}", lang.tag());
        }
    }
}

#[test]
fn a_failed_check_or_install_gets_guidance_in_every_language() {
    let raw_error = "feed signature rejected: 内部错误详情";
    for lang in Lang::ALL {
        let s = lang.strings();
        let said = |known: &update::Known, checking| {
            update::status_text("1.1.0", known, checking, None, s)
        };
        let mut known = update::Known {
            state: State {
                last_error: Some(raw_error.into()),
                ..Default::default()
            },
            installed: true,
            ..Default::default()
        };
        let check_failed = (s.check_failed.to_string(), Some(s.check_failed_tip.into()));
        assert_eq!(said(&known, false), check_failed);

        known.state.last_install_error = Some(raw_error.into());
        let install_failed = (
            s.install_failed.to_string(),
            Some(s.install_failed_tip.into()),
        );
        assert_eq!(said(&known, false), install_failed);
        assert_eq!(said(&known, true), (s.checking_status.to_string(), None));

        if lang != Lang::En {
            let english = Lang::En.strings();
            assert_ne!(s.check_failed_tip, english.check_failed_tip);
            assert_ne!(s.install_failed_tip, english.install_failed_tip);
        }
    }
}

#[test]
fn a_blocked_updater_says_why_instead_of_the_last_result() {
    for lang in Lang::ALL {
        let s = lang.strings();
        let available = fill(s.update_available, &[("version", "9.0.0")]);
        let elevated = Some(update::Failed::Elevated);
        for (installed, failed, latest, status, tip) in [
            (false, None, None, s.update_manual, s.update_manual_tip),
            (
                true,
                elevated,
                None,
                s.update_elevated,
                s.update_elevated_tip,
            ),
            (
                true,
                elevated,
                Some("9.0.0"),
                &available,
                s.update_elevated_tip,
            ),
        ] {
            let known = update::Known {
                state: State {
                    last_error: Some("offline".into()),
                    last_latest: latest.map(Into::into),
                    ..Default::default()
                },
                installed,
                ..Default::default()
            };
            let (text, hint) = update::status_text("1.2.1", &known, false, failed, s);
            assert_eq!(text, status);
            assert_eq!(hint.as_deref(), Some(tip));
            assert!(!status.is_empty() && !tip.is_empty(), "{}", lang.tag());
        }
        assert!(!s.feedback_on_github.is_empty(), "{}", lang.tag());
    }
}

#[test]
fn asking_for_exclusive_is_not_undone_by_the_shared_stream_it_replaces() {
    let (mut state, w) = (EditorUi::default(), wiring());
    w.engine.request_exclusive(true);
    show(&mut state, &w);
    assert!(w.engine.exclusive(), "旧的共享流还没停就被当成独占失败");
    assert!(state.notice.is_none());
}

#[test]
fn every_refusal_has_its_own_words_in_every_language() {
    for lang in Lang::ALL {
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
    let detail = "设备 8 声道，DAW 2 声道，不一致";
    let snapshot = failed(FaultKind::DeviceNotFound, detail);
    let diagnostics = feedback::session_diag(Some(&snapshot), "USB DAC");
    assert!(diagnostics.contains(&format!("engine_error={detail}")));
}

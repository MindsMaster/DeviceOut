use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use deviceout_core::{ring, RingProducer};
use deviceout_sink::{AudioSink, SampleFormat, SinkError, StreamFormat, WriteReport};

use crate::metrics::EngineMetrics;
use crate::mixer::{Mixer, SourceBus};
use crate::worker::{ring_capacity_for, EngineConfig, Worker};

const RATE: f64 = 48_000.0;
const PERIOD: usize = 480;
const PERIOD_S: f64 = PERIOD as f64 / RATE;

struct Track {
    tx: RingProducer,
    away: Vec<(f64, f64)>,
    resting: bool,
}

struct Script {
    target_ms: f64,
    block: usize,
    host_ppm: f64,
    seed_ppm: f64,
    phase_s: f64,
    late_s: fn(u64) -> f64,
    output_stall: Option<(f64, f64)>,
    away: Vec<Vec<(f64, f64)>>,
    end_s: f64,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            target_ms: 96.0,
            block: 2_048,
            host_ppm: 0.0,
            seed_ppm: 0.0,
            phase_s: 0.0,
            late_s: |_| 0.0,
            output_stall: None,
            away: vec![Vec::new()],
            end_s: 30.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Moment {
    ppm: f64,
    dropouts: u64,
    fill: u64,
    starved: u64,
    discarded: u64,
}

/// 设备每写一个周期 虚拟时钟前进一个周期
struct ScriptedSink {
    script: Script,
    tracks: Vec<Track>,
    clock_s: f64,
    blocks: u64,
    started: bool,
    metrics: Arc<EngineMetrics>,
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<Moment>>>,
}

impl ScriptedSink {
    fn advance(&mut self, by_s: f64) {
        self.clock_s += by_s;
        let rate = RATE * (1.0 + self.script.host_ppm * 1.0e-6);
        let block = vec![0.5f32; self.script.block * 2];
        loop {
            let on_time =
                self.script.phase_s + (self.blocks * self.script.block as u64) as f64 / rate;
            let due = on_time + (self.script.late_s)(self.blocks);
            if due > self.clock_s {
                return;
            }
            for track in &mut self.tracks {
                let away = track.away.iter().any(|&(a, b)| (a..b).contains(&on_time));
                if !away {
                    if track.resting {
                        track.tx.rest();
                    }
                    track.tx.push(&block);
                }
                track.resting = away;
            }
            self.blocks += 1;
        }
    }
}

impl AudioSink for ScriptedSink {
    fn format(&self) -> StreamFormat {
        StreamFormat {
            sample_rate: RATE as u32,
            channels: 2,
            sample_format: SampleFormat::F32,
        }
    }
    fn period_frames(&self) -> usize {
        PERIOD
    }
    fn buffer_frames(&self) -> usize {
        PERIOD * 4
    }
    fn prefill_silence(&mut self) -> Result<usize, SinkError> {
        Ok(PERIOD * 4)
    }
    fn start(&mut self) -> Result<(), SinkError> {
        Ok(())
    }
    fn stop(&mut self) -> Result<(), SinkError> {
        Ok(())
    }
    fn write(&mut self, _: &[f32]) -> Result<WriteReport, SinkError> {
        // 共享模式启动时立刻取走第一个周期
        if std::mem::replace(&mut self.started, true) {
            self.advance(PERIOD_S);
        }
        let mut silent_frames = 0;
        if let Some((_, stall_s)) = self
            .script
            .output_stall
            .take_if(|(at_s, _)| self.clock_s >= *at_s)
        {
            self.advance(stall_s);
            silent_frames = (stall_s * RATE) as usize - PERIOD * 4;
        }
        self.log.lock().unwrap().push(Moment {
            ppm: self.metrics.drift_ppm(),
            dropouts: self.metrics.stats().underrun_events(),
            fill: self.metrics.fill_frames(),
            starved: self.metrics.device_starvations(),
            discarded: self.metrics.frames_discarded(),
        });
        if self.clock_s >= self.script.end_s {
            self.stop.store(true, Ordering::Relaxed);
        }
        Ok(WriteReport {
            queued_frames: PERIOD * 4,
            thinnest_frames: PERIOD * 3,
            silent_frames,
        })
    }
}

struct Outcome {
    log: Vec<Moment>,
    track_gaps: Vec<u64>,
}

impl Outcome {
    fn dropouts(&self) -> u64 {
        self.log.last().unwrap().dropouts
    }

    fn discarded_after(&self, from_s: f64) -> u64 {
        let from = &self.log[(from_s / PERIOD_S) as usize];
        self.log.last().unwrap().discarded - from.discarded
    }

    fn peak_ppm(&self) -> f64 {
        self.log.iter().map(|m| m.ppm.abs()).fold(0.0, f64::max)
    }
}

fn play(script: Script) -> Outcome {
    let config = EngineConfig {
        source_rate_hz: RATE,
        max_block_frames: script.block,
        target_ms: script.target_ms,
        initial_drift_ppm: script.seed_ppm,
        ..Default::default()
    };
    let metrics = Arc::new(EngineMetrics::new());
    let bus = Arc::new(SourceBus::default());
    let tracks: Vec<Track> = script
        .away
        .iter()
        .map(|away| {
            let (tx, rx) = ring(ring_capacity_for(&config), 2);
            bus.join(rx);
            Track {
                tx,
                away: away.clone(),
                resting: false,
            }
        })
        .collect();
    let per_track: Vec<_> = tracks.iter().map(|t| Arc::clone(t.tx.stats())).collect();
    let stop = Arc::new(AtomicBool::new(false));
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = ScriptedSink {
        script,
        tracks,
        clock_s: 0.0,
        blocks: 0,
        started: false,
        metrics: Arc::clone(&metrics),
        stop: Arc::clone(&stop),
        log: Arc::clone(&log),
    };
    let mut worker = Worker::new(sink, &config, &metrics).unwrap();
    let mut mixer = Mixer::new(bus, Arc::clone(metrics.stats()), 2, RATE);
    mixer.reserve(config.max_block_frames.max(PERIOD) * 4);
    worker.run(&mut mixer, &metrics, &stop).unwrap();

    let log = std::mem::take(&mut *log.lock().unwrap());
    Outcome {
        log,
        track_gaps: per_track.iter().map(|s| s.underrun_events()).collect(),
    }
}

fn host_jitter_s(block: u64) -> f64 {
    (block * 7_919 % 11) as f64 * 1.0e-3
}

#[test]
fn fifty_starts_at_the_floor_neither_drop_out_nor_chase_a_false_drift() {
    for start in 0..50 {
        let run = play(Script {
            phase_s: f64::from(start) * 0.9e-3,
            late_s: host_jitter_s,
            end_s: 5.0,
            ..Default::default()
        });
        assert_eq!(run.dropouts(), 0, "第 {start} 次启动断流");
        assert_eq!(run.discarded_after(0.3), 0, "第 {start} 次启动后误丢");
        assert!(
            run.peak_ppm() < 1_000.0,
            "第 {start} 次启动 ppm 冲到 {:.0}",
            run.peak_ppm()
        );
    }
}

#[test]
fn a_real_drift_is_still_found_and_a_remembered_one_is_kept() {
    for host_ppm in [-150.0, 25.0, 150.0] {
        let run = play(Script {
            host_ppm,
            seed_ppm: if host_ppm > 100.0 { host_ppm } else { 0.0 },
            end_s: 60.0,
            ..Default::default()
        });
        let found = run.log.last().unwrap().ppm;
        assert!(
            (found - host_ppm).abs() < 40.0,
            "真实 {host_ppm} ppm 读成 {found:.0}"
        );
        assert_eq!(run.dropouts(), 0);
        assert_eq!(run.discarded_after(0.3), 0);
    }
}

#[test]
fn pausing_the_host_is_never_a_dropout() {
    for target_ms in [40.0, 80.0, 96.0, 200.0] {
        for block in [512, 2_048] {
            let run = play(Script {
                target_ms,
                block,
                away: vec![vec![(3.0, 3.3), (5.0, 7.0), (8.0, 99.0)]],
                end_s: 9.0,
                ..Default::default()
            });
            assert!(run.track_gaps[0] > 0, "暂停没有掏空缓冲 测不出误报");
            assert_eq!(run.dropouts(), 0, "{target_ms} ms / {block} 帧");
        }
    }
}

#[test]
fn a_late_host_is_still_reported() {
    let run = play(Script {
        late_s: |block| if block == 100 { 0.07 } else { 0.0 },
        end_s: 8.0,
        ..Default::default()
    });
    assert_eq!(run.dropouts(), 1);
}

#[test]
fn a_track_that_joins_or_returns_never_starves_the_other() {
    let run = play(Script {
        away: vec![vec![], vec![(0.0, 0.3), (4.0, 6.0), (8.0, 99.0)]],
        late_s: host_jitter_s,
        end_s: 12.0,
        ..Default::default()
    });
    assert_eq!(run.track_gaps[0], 0, "第一路被第二路拖空");
    assert_eq!(run.dropouts(), 0);
}

const TARGET_FILL: f64 = (0.097 - 0.040) * RATE;

fn mean_fill(log: &[Moment], from_s: f64) -> f64 {
    let from = (from_s / PERIOD_S) as usize;
    let watched = &log[from..from + 50];
    watched.iter().map(|m| m.fill as f64).sum::<f64>() / watched.len() as f64
}

#[test]
fn a_host_stall_of_any_length_under_a_second_is_one_dropout() {
    for late_ms in [90, 120, 250, 320, 700] {
        let late_s = match late_ms {
            90 => |block| if block == 100 { 0.09 } else { 0.0 },
            120 => |block| if block == 100 { 0.12 } else { 0.0 },
            250 => |block| if block == 100 { 0.25 } else { 0.0 },
            320 => |block| if block == 100 { 0.32 } else { 0.0 },
            _ => |block| if block == 100 { 0.7 } else { 0.0 },
        };
        let run = play(Script {
            late_s,
            end_s: 8.0,
            ..Default::default()
        });
        assert_eq!(run.dropouts(), 1, "卡顿 {late_ms} ms");
        let back = mean_fill(&run.log, 4.266 + f64::from(late_ms) / 1.0e3 + 1.0);
        assert!(
            (back - TARGET_FILL).abs() < 0.025 * RATE,
            "卡顿 {late_ms} ms 后水位 {back:.0}"
        );
    }
}

#[test]
fn a_stalled_output_thread_is_a_device_dropout_and_leaves_no_backlog() {
    let run = play(Script {
        output_stall: Some((4.0, 0.3)),
        end_s: 8.0,
        ..Default::default()
    });
    assert_eq!(run.dropouts(), 0, "设备断流被算到宿主头上");
    assert_eq!(run.log.last().unwrap().starved, 1);
    let back = mean_fill(&run.log, 4.5);
    assert!((back - TARGET_FILL).abs() < 0.025 * RATE, "{back:.0}");
}

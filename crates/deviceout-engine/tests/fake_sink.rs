use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use deviceout_core::{ring, RingProducer, WaveHistory};
use deviceout_engine::{
    ring_capacity_for, start_with, EngineConfig, EngineHandle, EngineState, FaultKind, SourceBus,
};
use deviceout_sink::{AudioSink, SampleFormat, SinkError, StreamFormat, WriteReport};

const RATE: u32 = 48_000;
const PERIOD: usize = 480;
const CHANNELS: usize = 2;
const CAPACITY: usize = 4096;

struct FakeSink {
    channels: u16,
    writes: usize,
    fail_at: Option<(usize, fn() -> SinkError)>,
    written: Arc<AtomicUsize>,
    loudest: Arc<AtomicUsize>,
}

impl AudioSink for FakeSink {
    fn format(&self) -> StreamFormat {
        StreamFormat {
            sample_rate: RATE,
            channels: self.channels,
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

    fn write(&mut self, interleaved: &[f32]) -> Result<WriteReport, SinkError> {
        self.writes += 1;
        if let Some((at, make)) = self.fail_at {
            if self.writes >= at {
                return Err(make());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
        self.written
            .fetch_add(interleaved.len() / CHANNELS, Ordering::SeqCst);
        let peak = interleaved
            .iter()
            .fold(0.0f32, |acc, s| acc.max(s.abs()))
            .min(8.0);
        self.loudest
            .fetch_max((peak * 1000.0) as usize, Ordering::SeqCst);
        Ok(WriteReport {
            queued_frames: PERIOD * 3,
            thinnest_frames: PERIOD * 2,
            silent_frames: 0,
        })
    }
}

struct Harness {
    opens: Arc<AtomicUsize>,
    written: Arc<AtomicUsize>,
    loudest: Arc<AtomicUsize>,
    bus: Arc<SourceBus>,
}

impl Harness {
    fn new() -> Self {
        Self {
            opens: Arc::new(AtomicUsize::new(0)),
            written: Arc::new(AtomicUsize::new(0)),
            loudest: Arc::new(AtomicUsize::new(0)),
            bus: Arc::new(SourceBus::default()),
        }
    }

    fn feed(&self, frames: usize, value: f32) -> RingProducer {
        let (mut tx, rx) = ring(CAPACITY, CHANNELS);
        if frames > 0 {
            tx.push(&vec![value; frames * CHANNELS]);
        }
        self.bus.join(rx);
        tx
    }

    fn pump(&self, value: f32) -> Pump {
        let (mut tx, rx) = ring(CAPACITY, CHANNELS);
        self.bus.join(rx);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let block = vec![value; PERIOD * CHANNELS];
            while !flag.load(Ordering::SeqCst) {
                tx.push(&block);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Pump {
            stop,
            thread: Some(thread),
        }
    }

    fn peak(&self) -> f32 {
        self.loudest.load(Ordering::SeqCst) as f32 / 1000.0
    }

    fn opener(
        &self,
        channels: u16,
        plan: impl Fn(usize) -> Result<Option<(usize, fn() -> SinkError)>, SinkError> + Send + 'static,
    ) -> impl FnMut(&EngineConfig) -> Result<FakeSink, SinkError> + Send + 'static {
        let opens = Arc::clone(&self.opens);
        let written = Arc::clone(&self.written);
        let loudest = Arc::clone(&self.loudest);
        move |_cfg: &EngineConfig| {
            let n = opens.fetch_add(1, Ordering::SeqCst) + 1;
            let fail_at = plan(n)?;
            Ok(FakeSink {
                channels,
                writes: 0,
                fail_at,
                written: Arc::clone(&written),
                loudest: Arc::clone(&loudest),
            })
        }
    }

    fn start(
        &self,
        open: impl FnMut(&EngineConfig) -> Result<FakeSink, SinkError> + Send + 'static,
    ) -> EngineHandle {
        start_with(Arc::clone(&self.bus), config(), open)
    }
}

struct Pump {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Pump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn config() -> EngineConfig {
    EngineConfig {
        device_id: "fake".into(),
        source_rate_hz: f64::from(RATE),
        channels: CHANNELS,
        prime_timeout_s: 0.2,
        ..Default::default()
    }
}

fn wait_for(
    handle: &EngineHandle,
    timeout: Duration,
    pred: impl Fn(&EngineHandle) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred(handle) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    pred(handle)
}

#[test]
fn a_backlog_is_trimmed_once_the_host_pushes_again() {
    let h = Harness::new();
    let mut tx = h.feed(CAPACITY - PERIOD, 0.25);
    let mut handle = h.start(h.opener(2, |_| Ok(None)));
    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().state() == EngineState::Running
    }));
    tx.push(&vec![0.25; PERIOD * CHANNELS]);

    let entry = handle.metrics().target_frames() as usize + PERIOD;
    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().frames_discarded() > 0
    }));
    let kept = CAPACITY - handle.metrics().frames_discarded() as usize;
    assert!(kept.abs_diff(entry) <= 4, "保留了 {kept} 帧 应为 {entry}");
    assert_eq!(handle.metrics().reconnects(), 0);
    assert!(handle.stop());
}

#[test]
fn priming_times_out_and_the_stream_still_starts() {
    let h = Harness::new();
    let _tx = h.feed(0, 0.0);
    let handle = h.start(h.opener(2, |_| Ok(None)));

    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().state() == EngineState::Running
    }));
    let waited_s = h.written.load(Ordering::SeqCst) as f64 / f64::from(RATE);
    assert!(waited_s >= config().prime_timeout_s - 0.02, "{waited_s}");
    assert!(wait_for(&handle, Duration::from_secs(1), |h| {
        h.metrics().host_silence() > 0
    }));
    assert_eq!(
        handle.metrics().stats().underrun_events(),
        0,
        "宿主一帧都没给，不该记成断流"
    );
}

#[test]
fn two_tracks_reach_the_device_as_one_summed_stream() {
    let h = Harness::new();
    let _a = h.pump(0.5);
    let _b = h.pump(0.5);
    let handle = h.start(h.opener(2, |_| Ok(None)));

    assert!(wait_for(&handle, Duration::from_secs(3), |_| h.peak() > 0.8));
    assert_eq!(h.bus.joined(), 2);
    assert_eq!(h.bus.live(), 2);
    assert_eq!(h.opens.load(Ordering::SeqCst), 1, "两路各开了一次设备");
}

/// 写设备时顺带扮演宿主 时间全由写入量推算
struct Rehearsal {
    tx: RingProducer,
    sent: Arc<WaveHistory>,
    late: std::ops::Range<f64>,
    stall_s: f64,
    stalled_s: f64,
    writes: usize,
    pushed: usize,
}

impl Rehearsal {
    const DEVICE_RATE: u32 = 44_100;
    const DEVICE_PERIOD: usize = 441;
    const HOST_BLOCK: usize = 2_048;
    const WRITES: usize = 900;
    const STALLS_AT: usize = 500;

    fn run(late: std::ops::Range<f64>, stall_s: f64) -> (Arc<WaveHistory>, Arc<WaveHistory>) {
        let config = EngineConfig {
            target_ms: 97.0,
            max_block_frames: Self::HOST_BLOCK,
            ..config()
        };
        let played = Arc::clone(&config.wave);
        let sent = Arc::new(WaveHistory::default());
        let bus = Arc::new(SourceBus::default());
        let (tx, rx) = ring(ring_capacity_for(&config), CHANNELS);
        bus.join(rx);
        let mut sink = Some(Self {
            tx,
            sent: Arc::clone(&sent),
            late,
            stall_s,
            stalled_s: 0.0,
            writes: 0,
            pushed: 0,
        });
        let engine = start_with(bus, config, move |_: &EngineConfig| {
            Ok(sink.take().unwrap())
        });
        assert!(wait_for(&engine, Duration::from_secs(20), |h| {
            h.metrics().state() == EngineState::Failed
        }));
        (sent, played)
    }
}

impl AudioSink for Rehearsal {
    fn format(&self) -> StreamFormat {
        StreamFormat {
            sample_rate: Self::DEVICE_RATE,
            channels: CHANNELS as u16,
            sample_format: SampleFormat::F32,
        }
    }

    fn period_frames(&self) -> usize {
        Self::DEVICE_PERIOD
    }

    fn buffer_frames(&self) -> usize {
        Self::DEVICE_PERIOD * 4
    }

    fn prefill_silence(&mut self) -> Result<usize, SinkError> {
        Ok(self.buffer_frames())
    }

    fn start(&mut self) -> Result<(), SinkError> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), SinkError> {
        Ok(())
    }

    fn write(&mut self, _: &[f32]) -> Result<WriteReport, SinkError> {
        self.writes += 1;
        if self.writes > Self::WRITES {
            return Err(SinkError::Stream("done".into()));
        }
        let device_rate = f64::from(Self::DEVICE_RATE);
        let mut silent_frames = 0;
        if self.writes == Self::STALLS_AT && self.stall_s > 0.0 {
            self.stalled_s = self.stall_s;
            silent_frames = (self.stall_s * device_rate) as usize - self.buffer_frames();
        }
        let rate = f64::from(RATE);
        let now_s = (self.writes * Self::DEVICE_PERIOD) as f64 / device_rate + self.stalled_s;
        while self.pushed as f64 / rate < now_s && !self.late.contains(&now_s) {
            let frames = self.pushed..self.pushed + Self::HOST_BLOCK;
            let block: Vec<f32> = frames
                .flat_map(|n| [(n as f32 * 0.003).sin().powi(2); CHANNELS])
                .collect();
            self.pushed += Self::HOST_BLOCK;
            let end_s = self.pushed as f64 / rate;
            self.sent.record(&block, CHANNELS, rate, end_s);
            self.tx.push(&block);
            self.tx.stamp(end_s, rate);
        }
        Ok(WriteReport {
            silent_frames,
            ..Default::default()
        })
    }
}

#[test]
fn the_device_wave_lies_on_top_of_the_host_wave() {
    let (sent, played) = Rehearsal::run(0.0..0.0, 0.0);
    let high = |wave: &WaveHistory, block| wave.at(block).map(|(_, high)| high);
    let blocks: Vec<_> = (400..3_400)
        .map(|n| (high(&sent, n).unwrap(), high(&played, n).unwrap()))
        .collect();
    let alike = blocks.iter().filter(|(a, b)| (a - b).abs() < 0.03).count();
    assert!(alike > 2_990, "{alike}");
    assert_eq!(played.gaps().count(), 0);
}

#[test]
fn a_dropout_is_marked_where_it_happened() {
    let (_, played) = Rehearsal::run(5.0..5.06, 0.0);
    let gaps: Vec<_> = played.gaps().collect();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    let (start_s, length_s) = gaps[0];
    assert!((4.9..5.05).contains(&start_s), "{gaps:?}");
    assert!((0.01..0.09).contains(&length_s), "{gaps:?}");
}

#[test]
fn a_long_host_stall_is_marked_too() {
    let (_, played) = Rehearsal::run(5.0..5.32, 0.0);
    let gaps: Vec<_> = played.gaps().collect();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!((4.9..5.05).contains(&gaps[0].0), "{gaps:?}");
    assert!((0.25..0.45).contains(&gaps[0].1), "{gaps:?}");
}

#[test]
fn a_silent_device_is_marked_where_the_sound_was_skipped() {
    let (_, played) = Rehearsal::run(0.0..0.0, 0.3);
    let gaps: Vec<_> = played.gaps().collect();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    let (start_s, length_s) = gaps[0];
    assert!((4.9..5.0).contains(&start_s), "{gaps:?}");
    assert!((length_s - 0.26).abs() < 0.001, "{gaps:?}");

    let blocks = |from_s: f64, to_s: f64| (from_s * 400.0) as i64..(to_s * 400.0) as i64;
    let missing = blocks(start_s, start_s + length_s).filter(|n| played.at(*n).is_none());
    assert!(missing.count() > 80);
    assert!(blocks(start_s + 0.4, start_s + 1.0).all(|n| played.at(n).is_some()));
}

#[test]
fn a_track_can_join_a_stream_that_is_already_running() {
    let h = Harness::new();
    let _a = h.pump(0.5);
    let handle = h.start(h.opener(2, |_| Ok(None)));
    assert!(wait_for(&handle, Duration::from_secs(3), |_| h.peak() > 0.4));

    let _b = h.pump(0.5);
    assert!(wait_for(&handle, Duration::from_secs(3), |_| h.peak() > 0.8));
    assert_eq!(h.opens.load(Ordering::SeqCst), 1, "加一条轨重开了设备");
}

#[test]
fn a_returning_device_plays_again_within_a_second() {
    const AWAY: Duration = Duration::from_millis(2_100);
    let h = Harness::new();
    let _pump = h.pump(0.5);
    let back = Arc::new(OnceLock::new());
    let returns = Arc::clone(&back);
    let handle = h.start(h.opener(2, move |n| {
        if n == 1 {
            return Ok(Some((3, || SinkError::DeviceLost("pulled".into()))));
        }
        if Instant::now() < *returns.get_or_init(|| Instant::now() + AWAY) {
            return Err(SinkError::DeviceNotFound("gone".into()));
        }
        Ok(None)
    }));
    assert!(wait_for(&handle, AWAY * 3, |h| {
        h.metrics().reconnects() == 1 && h.metrics().state() == EngineState::Running
    }));
    let waited = back.get().unwrap().elapsed();
    assert!(waited < Duration::from_secs(1), "{waited:?}");
}

#[test]
fn device_loss_reconnects_and_keeps_the_tracks() {
    let h = Harness::new();
    let _tx = h.feed(CAPACITY, 0.0);
    let opens = Arc::clone(&h.opens);
    let mut handle = h.start(h.opener(2, |n| {
        Ok(if n == 1 {
            Some((3, || SinkError::DeviceLost("pulled".into())))
        } else {
            None
        })
    }));

    assert!(wait_for(&handle, Duration::from_secs(3), |h| {
        h.metrics().reconnects() == 1 && h.metrics().state() == EngineState::Running
    }));
    assert_eq!(opens.load(Ordering::SeqCst), 2);
    assert_eq!(h.bus.joined(), 1, "重连丢掉了已挂载的轨道");
    assert!(handle.metrics().last_error().is_none());
    assert!(handle.stop());
}

#[test]
fn a_non_recoverable_stream_error_fails_the_engine() {
    let h = Harness::new();
    let _tx = h.feed(CAPACITY, 0.0);
    let mut handle = h.start(h.opener(2, |_| Ok(Some((2, || SinkError::Stream("bad".into()))))));

    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().state() == EngineState::Failed
    }));
    let fault = handle.metrics().last_error().unwrap();
    assert_eq!(fault.kind, FaultKind::Stream);
    assert!(fault.detail.contains("bad"), "{}", fault.detail);
    assert!(handle.stop());
}

#[test]
fn a_channel_mismatch_at_open_fails_without_streaming() {
    let h = Harness::new();
    let _tx = h.feed(0, 0.0);
    let written = Arc::clone(&h.written);
    let handle = h.start(h.opener(1, |_| Ok(None)));

    assert_eq!(handle.metrics().state(), EngineState::Failed);
    assert_eq!(
        handle.metrics().last_error().unwrap().kind,
        FaultKind::ChannelMismatch {
            device: 1,
            source: 2
        }
    );
    assert_eq!(written.load(Ordering::SeqCst), 0);
}

#[test]
fn an_open_failure_before_any_success_is_final() {
    let h = Harness::new();
    let handle = h.start(h.opener(2, |_| Err(SinkError::DeviceNotFound("nope".into()))));

    assert_eq!(handle.metrics().state(), EngineState::Failed);
    assert_eq!(
        handle.metrics().last_error().unwrap().kind,
        FaultKind::DeviceNotFound
    );
}

#[test]
fn stop_returns_promptly_while_streaming() {
    let h = Harness::new();
    let _tx = h.feed(CAPACITY, 0.0);
    let mut handle = h.start(h.opener(2, |_| Ok(None)));
    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().state() == EngineState::Running
    }));

    let started = Instant::now();
    assert!(handle.stop());
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(handle.metrics().state(), EngineState::Stopped);
}

#[test]
fn stream_metrics_reflect_the_sink_report() {
    let h = Harness::new();
    let _tx = h.feed(CAPACITY, 0.0);
    let mut handle = h.start(h.opener(2, |_| Ok(None)));
    assert!(wait_for(&handle, Duration::from_secs(2), |h| {
        h.metrics().device_queue_frames() == (PERIOD * 3) as u64
    }));
    let m = handle.metrics();
    assert_eq!(m.source_rate_hz(), f64::from(RATE));
    assert_eq!(m.sink_rate_hz(), f64::from(RATE));
    assert_eq!(m.period_frames(), PERIOD as u64);
    assert!(m.latency_ms() > 30.0, "{}", m.latency_ms());
    assert!(handle.stop());
}

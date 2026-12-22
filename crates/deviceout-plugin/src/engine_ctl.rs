use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use parking_lot::{Mutex, RwLock};

use deviceout_core::{level_clock_s, ring, RingProducer, WaveHistory};
use deviceout_engine::{
    min_total_ms, ring_capacity_for, EngineConfig, EngineHandle, EngineMetrics, SourceBus,
};
use deviceout_sink::ExclusiveRefusal;

/// 随工程保存 表示跟随当前下限
pub(crate) const AUTO_TARGET_MS: u32 = 0;
pub(crate) const MAX_TARGET_MS: u32 = 1_000;
pub(crate) const QUEUE_PERIOD_STEPS: &[u32] = &[1, 2, 3, 4];
pub(crate) const DEFAULT_QUEUE_PERIODS: u32 = deviceout_sink::DEFAULT_QUEUE_PERIODS;

const UNATTACHED: u64 = 0;
const WAVE_KEPT_S: f64 = 12.0;

type Start = fn(Arc<SourceBus>, EngineConfig) -> EngineHandle;

static HOST_DROPS: AtomicU64 = AtomicU64::new(0);

fn hub() -> &'static Mutex<Vec<Weak<Device>>> {
    static HUB: OnceLock<Mutex<Vec<Weak<Device>>>> = OnceLock::new();
    HUB.get_or_init(|| Mutex::new(Vec::new()))
}

fn clamp_target_ms(ms: u32, floor: u32) -> u32 {
    let floor = floor.max(1);
    ms.clamp(floor, MAX_TARGET_MS.max(floor))
}

pub(crate) fn clamp_queue_periods(periods: u32) -> u32 {
    periods.clamp(
        QUEUE_PERIOD_STEPS[0],
        QUEUE_PERIOD_STEPS[QUEUE_PERIOD_STEPS.len() - 1],
    )
}

#[derive(Debug, Default)]
struct Member {
    producer: Mutex<Option<RingProducer>>,
    source: AtomicU64,
}

#[derive(Debug)]
struct Wiring {
    config: EngineConfig,
    bus: Arc<SourceBus>,
    engine: Option<EngineHandle>,
    members: Vec<Arc<Member>>,
}

#[derive(Debug)]
struct Device {
    id: String,
    start: Start,
    wiring: Mutex<Wiring>,
    metrics: RwLock<Option<Arc<EngineMetrics>>>,
    wave: Arc<WaveHistory>,
    target_ms: AtomicU32,
    queue_periods: AtomicU32,
    exclusive: AtomicBool,
}

fn adopt(device_id: &str, start: Start) -> Arc<Device> {
    let mut hub = hub().lock();
    hub.retain(|entry| entry.strong_count() > 0);
    let existing = hub
        .iter()
        .filter_map(Weak::upgrade)
        .find(|d| d.id == device_id);
    if let Some(device) = existing {
        return device;
    }
    let device = Arc::new(Device {
        id: device_id.to_string(),
        start,
        wiring: Mutex::new(Wiring {
            config: EngineConfig::default(),
            bus: Arc::new(SourceBus::default()),
            engine: None,
            members: Vec::new(),
        }),
        metrics: RwLock::new(None),
        wave: Arc::default(),
        target_ms: AtomicU32::new(AUTO_TARGET_MS),
        queue_periods: AtomicU32::new(DEFAULT_QUEUE_PERIODS),
        exclusive: AtomicBool::new(false),
    });
    hub.push(Arc::downgrade(&device));
    device
}

impl Device {
    fn admit(&self, member: &Arc<Member>, wanted: &EngineConfig) {
        let mut wiring = self.wiring.lock();
        let first = wiring.members.is_empty();

        if first {
            wiring.config = wanted.clone();
            self.target_ms
                .store(wanted.target_ms as u32, Ordering::Relaxed);
            self.queue_periods.store(
                clamp_queue_periods(wanted.device_queue_periods),
                Ordering::Relaxed,
            );
            self.exclusive.store(wanted.exclusive, Ordering::Relaxed);
        }

        let roomier = wanted.max_block_frames > wiring.config.max_block_frames;
        if roomier {
            wiring.config.max_block_frames = wanted.max_block_frames;
        }

        wiring.members.push(Arc::clone(member));
        if first || roomier {
            self.restart(&mut wiring);
        } else {
            self.wire(&wiring, member);
        }
    }

    fn release(&self, member: &Arc<Member>) {
        let mut wiring = self.wiring.lock();
        let source = member.source.swap(UNATTACHED, Ordering::Relaxed);
        if source != UNATTACHED {
            wiring.bus.leave(source);
        }
        *member.producer.lock() = None;
        wiring.members.retain(|m| !Arc::ptr_eq(m, member));

        if wiring.members.is_empty() {
            if let Some(mut engine) = wiring.engine.take() {
                engine.stop();
            }
            *self.metrics.write() = None;
        }
    }

    fn reshape(&self) {
        let mut wiring = self.wiring.lock();
        if wiring.members.is_empty() {
            return;
        }
        self.restart(&mut wiring);
    }

    fn wire(&self, wiring: &Wiring, member: &Arc<Member>) {
        let (tx, rx) = ring(ring_capacity_for(&wiring.config), wiring.config.channels);
        let source = wiring.bus.join(rx);
        let stale = member.source.swap(source, Ordering::Relaxed);
        *member.producer.lock() = Some(tx);
        if stale != UNATTACHED {
            wiring.bus.leave(stale);
        }
    }

    fn restart(&self, wiring: &mut Wiring) {
        if let Some(mut engine) = wiring.engine.take() {
            if let Some(ppm) = engine.metrics().clean_drift_ppm() {
                wiring.config.initial_drift_ppm = ppm;
            }
            engine.stop();
        }
        wiring.config.device_id = self.id.clone();
        wiring.config.target_ms = f64::from(self.target_ms.load(Ordering::Relaxed));
        wiring.config.device_queue_periods = self.queue_periods.load(Ordering::Relaxed);
        wiring.config.exclusive = self.exclusive.load(Ordering::Relaxed);
        wiring.config.wave = Arc::clone(&self.wave);

        for member in wiring.members.clone() {
            self.wire(wiring, &member);
        }

        let engine = (self.start)(Arc::clone(&wiring.bus), wiring.config.clone());
        *self.metrics.write() = Some(Arc::clone(engine.metrics()));
        wiring.engine = Some(engine);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Played {
    pub wave: Arc<WaveHistory>,
    pub during_s: Range<f64>,
}

#[derive(Debug)]
pub(crate) struct EngineController {
    start: Start,
    member: Arc<Member>,
    device: RwLock<Option<Arc<Device>>>,
    played: RwLock<Vec<Played>>,
    wanted: Mutex<Option<EngineConfig>>,
    picked: Mutex<Option<String>>,
    turn: Mutex<()>,
    target_ms: AtomicU32,
    queue_periods: AtomicU32,
    exclusive: AtomicBool,
}

impl Default for EngineController {
    fn default() -> Self {
        Self::new(deviceout_engine::start)
    }
}

impl EngineController {
    fn new(start: Start) -> Self {
        Self {
            start,
            member: Arc::default(),
            device: RwLock::default(),
            played: RwLock::default(),
            wanted: Mutex::default(),
            picked: Mutex::default(),
            turn: Mutex::default(),
            target_ms: AtomicU32::default(),
            queue_periods: AtomicU32::default(),
            exclusive: AtomicBool::default(),
        }
    }

    pub(crate) fn producer(&self) -> &Mutex<Option<RingProducer>> {
        &self.member.producer
    }

    pub(crate) fn metrics(&self) -> Option<Arc<EngineMetrics>> {
        let device = self.device.read().clone()?;
        let metrics = device.metrics.read().clone();
        metrics
    }

    pub(crate) fn played(&self) -> Vec<Played> {
        self.played.read().clone()
    }

    pub(crate) fn take_exclusive_refusal(&self) -> Option<ExclusiveRefusal> {
        self.metrics()?.take_exclusive_refusal()
    }

    pub(crate) fn note_host_drop(&self) {
        HOST_DROPS.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn target_floor_ms(&self) -> u32 {
        let live = self.metrics().map_or(0.0, |m| m.floor_ms());
        if live.is_finite() && live > 0.0 {
            return live.ceil() as u32;
        }
        let host = self.wanted.lock().clone().unwrap_or_default();
        let periods = self.queue_periods();
        min_total_ms(host.max_block_frames, host.source_rate_hz, periods).ceil() as u32
    }

    pub(crate) fn target_ms(&self) -> u32 {
        clamp_target_ms(self.chosen_target_ms(), self.target_floor_ms())
    }

    pub(crate) fn chosen_target_ms(&self) -> u32 {
        self.read(|d| d.target_ms.load(Ordering::Relaxed), &self.target_ms)
    }

    pub(crate) fn queue_periods(&self) -> u32 {
        self.read(
            |d| d.queue_periods.load(Ordering::Relaxed),
            &self.queue_periods,
        )
    }

    pub(crate) fn exclusive(&self) -> bool {
        match self.device.read().as_ref() {
            Some(device) => device.exclusive.load(Ordering::Relaxed),
            None => self.exclusive.load(Ordering::Relaxed),
        }
    }

    fn read(&self, from: impl Fn(&Device) -> u32, fallback: &AtomicU32) -> u32 {
        match self.device.read().as_ref() {
            Some(device) => from(device),
            None => fallback.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn initialize(&self, config: EngineConfig, target_ms: u32) {
        let wanted = EngineConfig {
            target_ms: f64::from(target_ms),
            host_drops: Some(&HOST_DROPS),
            ..config
        };
        self.target_ms.store(target_ms, Ordering::Relaxed);
        self.queue_periods.store(
            clamp_queue_periods(wanted.device_queue_periods),
            Ordering::Relaxed,
        );
        self.exclusive.store(wanted.exclusive, Ordering::Relaxed);
        let _turn = self.turn.lock();
        self.join(wanted);
    }

    pub(crate) fn deactivate(&self) {
        let _turn = self.turn.lock();
        *self.wanted.lock() = None;
        self.leave();
    }

    pub(crate) fn set_device_async(self: &Arc<Self>, device_id: String) {
        *self.picked.lock() = Some(device_id);
        let ctl = Arc::clone(self);
        crate::spawn::detach("deviceout-switch", move || {
            let _turn = ctl.turn.lock();
            let picked = ctl.picked.lock().take();
            if let Some(device_id) = picked {
                ctl.set_device(device_id);
            }
        });
    }

    pub(crate) fn request_target_ms(&self, ms: u32) {
        let running_ms = self.target_ms();
        self.target_ms.store(ms, Ordering::Relaxed);
        if let Some(device) = self.device.read().as_ref() {
            device.target_ms.store(ms, Ordering::Relaxed);
        }
        if self.target_ms() != running_ms {
            self.retune("deviceout-resize", |_| {});
        }
    }

    pub(crate) fn restore_defaults(&self) {
        self.target_ms.store(AUTO_TARGET_MS, Ordering::Relaxed);
        self.queue_periods
            .store(DEFAULT_QUEUE_PERIODS, Ordering::Relaxed);
        self.exclusive.store(false, Ordering::Relaxed);
        self.retune("deviceout-defaults", |device| {
            device.target_ms.store(AUTO_TARGET_MS, Ordering::Relaxed);
            device
                .queue_periods
                .store(DEFAULT_QUEUE_PERIODS, Ordering::Relaxed);
            device.exclusive.store(false, Ordering::Relaxed);
        });
    }

    pub(crate) fn request_queue_periods(&self, periods: u32) -> u32 {
        let periods = clamp_queue_periods(periods);
        if periods == self.queue_periods() {
            return periods;
        }
        self.queue_periods.store(periods, Ordering::Relaxed);
        self.retune("deviceout-queue", |device| {
            device.queue_periods.store(periods, Ordering::Relaxed);
        });
        periods
    }

    pub(crate) fn clear_exclusive(&self) {
        self.exclusive.store(false, Ordering::Relaxed);
        if let Some(device) = self.device.read().as_ref() {
            device.exclusive.store(false, Ordering::Relaxed);
        }
    }

    pub(crate) fn request_exclusive(&self, exclusive: bool) {
        if exclusive == self.exclusive() {
            return;
        }
        self.exclusive.store(exclusive, Ordering::Relaxed);
        self.retune("deviceout-mode", |device| {
            device.exclusive.store(exclusive, Ordering::Relaxed);
        });
    }

    fn retune(&self, name: &str, set: impl FnOnce(&Device)) {
        let Some(device) = self.device.read().clone() else {
            return;
        };
        set(&device);
        crate::spawn::detach(name, move || device.reshape());
    }

    fn set_device(&self, device_id: String) {
        let Some(mut wanted) = self.wanted.lock().clone() else {
            return;
        };
        if wanted.device_id == device_id {
            return;
        }
        wanted.device_id = device_id;
        wanted.target_ms = f64::from(self.chosen_target_ms());
        wanted.device_queue_periods = self.queue_periods();
        wanted.exclusive = self.exclusive();
        self.join(wanted);
    }

    fn join(&self, wanted: EngineConfig) {
        self.leave();
        let joined_s = level_clock_s();
        let device = adopt(&wanted.device_id, self.start);
        device.admit(&self.member, &wanted);
        self.played.write().push(Played {
            wave: Arc::clone(&device.wave),
            during_s: joined_s..f64::INFINITY,
        });
        *self.wanted.lock() = Some(wanted);
        *self.device.write() = Some(device);
    }

    fn leave(&self) {
        let device = self.device.write().take();
        if let Some(device) = device {
            device.release(&self.member);
            let now_s = level_clock_s();
            let mut played = self.played.write();
            if let Some(last) = played.last_mut() {
                last.during_s.end = now_s;
            }
            played.retain(|p| p.during_s.end > now_s - WAVE_KEPT_S);
        }
    }
}

impl Drop for EngineController {
    fn drop(&mut self) {
        self.leave();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use deviceout_engine::start_with;
    use deviceout_sink::{AudioSink, SampleFormat, SinkError, StreamFormat, WriteReport};

    use super::*;

    const SLOW_OPEN: Duration = Duration::from_millis(400);
    const PATIENCE: Duration = Duration::from_secs(5);

    struct FakeSink;

    impl AudioSink for FakeSink {
        fn format(&self) -> StreamFormat {
            StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::F32,
            }
        }
        fn period_frames(&self) -> usize {
            480
        }
        fn buffer_frames(&self) -> usize {
            1_920
        }
        fn prefill_silence(&mut self) -> Result<usize, SinkError> {
            Ok(1_920)
        }
        fn start(&mut self) -> Result<(), SinkError> {
            Ok(())
        }
        fn stop(&mut self) -> Result<(), SinkError> {
            Ok(())
        }
        fn write(&mut self, _: &[f32]) -> Result<WriteReport, SinkError> {
            std::thread::sleep(Duration::from_millis(5));
            Ok(WriteReport::default())
        }
    }

    static STARTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn starts(device_id: &str) -> usize {
        STARTED.lock().iter().filter(|id| *id == device_id).count()
    }

    fn fake_start(bus: Arc<SourceBus>, config: EngineConfig) -> EngineHandle {
        STARTED.lock().push(config.device_id.clone());
        if config.device_id.starts_with("slow") {
            std::thread::sleep(SLOW_OPEN);
        }
        start_with(bus, config, |_: &EngineConfig| Ok(FakeSink))
    }

    fn running_on(device_id: &str) -> Arc<EngineController> {
        running_at(device_id, AUTO_TARGET_MS)
    }

    fn running_at(device_id: &str, target_ms: u32) -> Arc<EngineController> {
        let ctl = Arc::new(EngineController::new(fake_start));
        let config = EngineConfig {
            device_id: device_id.into(),
            prime_timeout_s: 0.05,
            ..EngineConfig::default()
        };
        ctl.initialize(config, target_ms);
        ctl
    }

    fn device_id(ctl: &EngineController) -> Option<String> {
        ctl.device.read().as_ref().map(|d| d.id.clone())
    }

    fn engine_target_ms(ctl: &EngineController) -> f64 {
        let device = ctl.device.read().clone().unwrap();
        let wiring = device.wiring.lock();
        wiring.config.target_ms
    }

    fn eventually(what: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while !what() {
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    #[test]
    fn the_last_picked_device_wins_even_if_an_earlier_one_opens_slowly() {
        let ctl = running_on("order-start");
        ctl.set_device_async("slow-order-a".into());
        std::thread::sleep(Duration::from_millis(50));
        ctl.set_device_async("order-b".into());

        assert!(eventually(|| Arc::strong_count(&ctl) == 1));
        assert_eq!(device_id(&ctl).as_deref(), Some("order-b"));
    }

    #[test]
    fn a_switch_still_opening_does_not_outlive_deactivation() {
        let ctl = running_on("stop-start");
        ctl.set_device_async("slow-stop-a".into());
        std::thread::sleep(Duration::from_millis(50));
        ctl.deactivate();

        assert!(eventually(|| Arc::strong_count(&ctl) == 1));
        assert_eq!(device_id(&ctl), None);
    }

    #[test]
    fn changing_the_latency_back_at_once_keeps_the_last_value() {
        let ctl = running_on("slow-latency");
        ctl.request_target_ms(120);
        ctl.request_target_ms(200);
        assert_eq!(ctl.target_ms(), 200);
        ctl.request_target_ms(80);
        assert_eq!(ctl.target_ms(), 80);

        std::thread::sleep(SLOW_OPEN * 4);
        assert_eq!(engine_target_ms(&ctl), 80.0);
    }

    #[test]
    fn restoring_the_defaults_starts_the_engine_once() {
        let ctl = running_on("defaults");
        ctl.request_queue_periods(4);
        ctl.request_target_ms(200);
        ctl.request_exclusive(true);
        assert!(eventually(|| starts("defaults") == 4));

        ctl.restore_defaults();
        assert_eq!(ctl.target_ms(), ctl.target_floor_ms());
        assert_eq!(ctl.queue_periods(), DEFAULT_QUEUE_PERIODS);
        assert!(!ctl.exclusive());
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(starts("defaults"), 5);
        assert_eq!(engine_target_ms(&ctl), f64::from(AUTO_TARGET_MS));
    }

    #[test]
    fn a_new_instance_runs_at_the_floor_the_device_reports() {
        let ctl = running_on("auto");
        let live = ctl.metrics().unwrap().floor_ms().ceil() as u32;
        assert!(live > 0);
        assert_eq!(ctl.target_ms(), live);
        assert_eq!(ctl.chosen_target_ms(), AUTO_TARGET_MS);
        assert_eq!(starts("auto"), 1);
    }

    #[test]
    fn a_value_picked_by_hand_comes_back_once_the_floor_allows_it() {
        let ctl = running_at("picked", 50);
        let floor = ctl.target_floor_ms();
        assert!(floor > 50, "{floor}");
        assert_eq!(ctl.target_ms(), floor);
        assert_eq!(ctl.chosen_target_ms(), 50);
        assert_eq!(starts("picked"), 1);

        ctl.request_target_ms(floor);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(starts("picked"), 1);
        ctl.request_target_ms(floor + 20);
        assert!(eventually(|| starts("picked") == 2));
        assert_eq!(ctl.target_ms(), floor + 20);
    }

    #[test]
    fn before_the_device_opens_the_floor_follows_the_host_and_the_queue() {
        let floor = |frames, rate_hz, periods| {
            let ctl = EngineController::new(fake_start);
            *ctl.wanted.lock() = Some(EngineConfig {
                max_block_frames: frames,
                source_rate_hz: rate_hz,
                ..EngineConfig::default()
            });
            ctl.request_queue_periods(periods);
            ctl.target_ms()
        };
        assert_eq!(floor(2_048, 48_000.0, 4), 96);
        assert_eq!(floor(2_048, 48_000.0, 2), 76);
        assert_eq!(floor(512, 48_000.0, 2), 44);
        assert_eq!(floor(128, 48_000.0, 1), 26);
        assert_eq!(floor(128, 44_100.0, 2), 36);
        assert_eq!(floor(65_536, 48_000.0, 2), 1_399);
    }

    #[test]
    fn a_typed_value_is_kept_unless_it_falls_below_the_floor() {
        assert_eq!(clamp_target_ms(112, 44), 112);
        assert_eq!(clamp_target_ms(70, 44), 70);
        assert_eq!(clamp_target_ms(10, 44), 44);
        assert_eq!(clamp_target_ms(0, 44), 44);
        assert_eq!(clamp_target_ms(u32::MAX, 44), MAX_TARGET_MS);
        assert_eq!(clamp_target_ms(10, 1_409), 1_409);
        assert_eq!(clamp_target_ms(u32::MAX, 1_409), 1_409);
    }

    #[test]
    fn the_device_queue_stays_within_the_offered_steps() {
        assert_eq!(clamp_queue_periods(0), 1);
        assert_eq!(clamp_queue_periods(3), 3);
        assert_eq!(clamp_queue_periods(99), 4);
        assert_eq!(
            clamp_queue_periods(DEFAULT_QUEUE_PERIODS),
            DEFAULT_QUEUE_PERIODS
        );
    }
}

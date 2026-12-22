use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use deviceout_core::{BridgeStats, Counters, PullOutcome, RingConsumer, RingLimit};

const QUIET_S: f64 = 0.1;
/// 更久的停供视为宿主主动停止
const STALL_S: f64 = 1.0;
const BACKLOG_S: f64 = 0.02;
const BACKLOG_WATCH_S: f64 = 0.25;
const BACKLOG_WATCH_STEPS: f64 = 4.0;
const FADE_FRAMES: usize = 240;
const GAP_DECAY: f32 = 0.98;
const LOGGED_SOURCES: usize = 4;

pub type SourceId = u64;

#[derive(Debug)]
enum Order {
    Join(SourceId, RingConsumer),
    Leave(SourceId),
}

#[derive(Debug, Default)]
pub struct SourceBus {
    inbox: Mutex<Vec<Order>>,
    next_id: AtomicU64,
    joined: AtomicUsize,
    live: AtomicUsize,
}

impl SourceBus {
    pub fn join(&self, consumer: RingConsumer) -> SourceId {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut inbox) = self.inbox.lock() {
            inbox.push(Order::Join(id, consumer));
        }
        id
    }

    pub fn leave(&self, id: SourceId) {
        if let Ok(mut inbox) = self.inbox.lock() {
            inbox.push(Order::Leave(id));
        }
    }

    pub fn joined(&self) -> usize {
        self.joined.load(Ordering::Relaxed)
    }

    pub fn live(&self) -> usize {
        self.live.load(Ordering::Relaxed)
    }
}

#[derive(Debug)]
struct Source {
    id: SourceId,
    consumer: RingConsumer,
    live: bool,
    quiet_s: f64,
    step: usize,
    missing: u64,
    risen: usize,
    watched: usize,
    level_sum: usize,
    behind: bool,
    tail: Vec<f32>,
    seen: Counters,
}

impl Source {
    fn entry_level(&self, target: usize, frames: usize) -> usize {
        let half_sawtooth = self.step.saturating_sub(frames) / 2;
        (target + frames + half_sawtooth).min(self.consumer.capacity_frames())
    }

    fn skip(&mut self, frames: usize) -> usize {
        self.risen = 0;
        self.watched = 0;
        self.level_sum = 0;
        self.consumer.discard(frames)
    }

    fn backlog(&mut self, target: usize, rate_hz: f64, frame_s: f64, dt_s: f64) -> Option<usize> {
        self.watched += 1;
        self.level_sum += self.consumer.available_frames();
        let step_s = self.step as f64 * frame_s;
        if self.watched as f64 * dt_s < BACKLOG_WATCH_S.max(BACKLOG_WATCH_STEPS * step_s) {
            return None;
        }
        let mean = std::mem::take(&mut self.level_sum) / std::mem::take(&mut self.watched);
        let spare = mean.saturating_sub(target);
        let tolerated = ((rate_hz * BACKLOG_S) as usize).max(self.step / 4);
        (spare > tolerated).then_some(spare)
    }

    fn pull(&mut self, out: &mut [f32], fade_frames: usize) -> usize {
        let filled = match self.consumer.pull(out) {
            PullOutcome::Ok => 0,
            PullOutcome::Underrun { filled } => filled,
        };
        let channels = self.tail.len();
        let (played, gap) = out.split_at_mut(out.len() - filled);

        for frame in played.chunks_exact_mut(channels) {
            if self.risen < fade_frames {
                self.risen += 1;
                let gain = self.risen as f32 / fade_frames as f32;
                for (s, tail) in frame.iter_mut().zip(&self.tail) {
                    *s = *s * gain + tail * (1.0 - gain);
                }
            }
        }
        if let Some(last) = played.chunks_exact(channels).next_back() {
            self.tail.copy_from_slice(last);
        }

        for frame in gap.chunks_exact_mut(channels) {
            self.risen = 0;
            for (out, tail) in frame.iter_mut().zip(&mut self.tail) {
                *tail *= GAP_DECAY;
                *out = *tail;
            }
        }
        filled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub silent_samples: u64,
    pub host_gap_us: u64,
    pub joined: usize,
    pub levels: [usize; LOGGED_SOURCES],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MixReport {
    pub fill: usize,
    pub live: usize,
    pub joined: usize,
    pub limit: RingLimit,
    pub overdue: bool,
    pub discarded: usize,
    pub starving: bool,
    pub read_until_s: Option<f64>,
    pub gap: Option<Gap>,
}

#[derive(Debug)]
pub(crate) struct Mixer {
    bus: Arc<SourceBus>,
    stats: Arc<BridgeStats>,
    sources: Vec<Source>,
    scratch: Vec<f32>,
    channels: usize,
    rate_hz: f64,
    fade_frames: usize,
    reported: Counters,
    suspect: Option<[usize; LOGGED_SOURCES]>,
}

impl Mixer {
    pub(crate) fn new(
        bus: Arc<SourceBus>,
        stats: Arc<BridgeStats>,
        channels: usize,
        rate_hz: f64,
    ) -> Self {
        Self {
            bus,
            stats,
            sources: Vec::new(),
            scratch: Vec::new(),
            channels,
            rate_hz,
            fade_frames: FADE_FRAMES,
            reported: Counters::default(),
            suspect: None,
        }
    }

    pub(crate) fn reserve(&mut self, samples: usize) {
        if self.scratch.len() < samples {
            self.scratch.resize(samples, 0.0);
        }
    }

    pub(crate) fn sync(&mut self) {
        let Ok(mut inbox) = self.bus.inbox.try_lock() else {
            return;
        };
        for order in inbox.drain(..) {
            match order {
                Order::Join(id, consumer) if consumer.channels() == self.channels => {
                    let seen = consumer.stats().counters();
                    self.reported = self.reported.peak(&seen);
                    self.sources.push(Source {
                        id,
                        consumer,
                        live: false,
                        quiet_s: 0.0,
                        step: 0,
                        missing: 0,
                        risen: 0,
                        watched: 0,
                        level_sum: 0,
                        behind: false,
                        tail: vec![0.0; self.channels],
                        seen,
                    });
                }
                Order::Join(..) => {}
                Order::Leave(id) => self.sources.retain(|s| s.id != id),
            }
        }
        self.bus.joined.store(self.sources.len(), Ordering::Relaxed);
    }

    pub(crate) fn catch_up(&mut self) {
        for source in &mut self.sources {
            source.behind = source.live;
        }
    }

    pub(crate) fn start_over(&mut self) -> usize {
        let mut discarded = 0;
        for source in &mut self.sources {
            source.seen = source.consumer.stats().counters();
            self.reported = self.reported.peak(&source.seen);
            discarded += source.skip(source.consumer.available_frames());
            source.live = false;
            source.missing = 0;
            source.quiet_s = 0.0;
        }
        discarded
    }

    fn levels(&self) -> [usize; LOGGED_SOURCES] {
        let mut levels = [0; LOGGED_SOURCES];
        for (level, source) in levels.iter_mut().zip(&self.sources) {
            *level = source.consumer.available_frames();
        }
        levels
    }

    pub(crate) fn pull(&mut self, out: &mut [f32], dt_s: f64, target: usize) -> MixReport {
        self.sync();
        let levels = self.levels();

        let Self {
            sources,
            scratch,
            stats,
            channels,
            rate_hz,
            fade_frames,
            bus,
            reported,
            suspect,
        } = self;

        let scratch = &mut scratch[..out.len()];
        let frames = out.len() / *channels;
        let frame_s = dt_s / frames as f64;
        let mut busiest = Counters::default();
        let mut live = 0usize;
        let mut starved = 0usize;
        let mut discarded = 0usize;
        let mut fill = 0usize;
        let mut overdue = true;
        let mut late_samples = 0u64;
        let mut host_gap_us = 0u64;
        let mut read_until_s = None;

        out.fill(0.0);
        for source in sources.iter_mut() {
            let now = source.consumer.stats().counters();
            let delta = now.since(&source.seen);
            source.seen = now;
            busiest = busiest.peak(&now);
            host_gap_us = host_gap_us.max(source.consumer.stats().take_longest_push_gap_us());

            let fresh = delta.push_events > 0;
            if fresh {
                source.quiet_s = 0.0;
                let block = (delta.frames_pushed / delta.push_events) as usize;
                let steady = (delta.frames_pushed as usize).min(block + frames);
                source.step = source.step.max(steady);
                if source.consumer.take_rest() {
                    source.missing = 0;
                }
            } else {
                source.quiet_s += dt_s;
                if source.quiet_s > STALL_S {
                    source.missing = 0;
                }
            }

            if fresh && (!source.live || std::mem::take(&mut source.behind)) {
                let entry = source.entry_level(target, frames);
                let available = source.consumer.available_frames();
                if available >= entry {
                    discarded += source.skip(available - entry);
                    source.live = true;
                }
            }
            if !source.live {
                if source.missing > 0 {
                    source.missing += out.len() as u64;
                }
                continue;
            }
            if fresh {
                late_samples = late_samples.max(std::mem::take(&mut source.missing));
            }

            let step_s = source.step as f64 * frame_s;
            overdue &= source.quiet_s > step_s + dt_s;

            let filled = source.pull(scratch, *fade_frames);
            if filled < out.len() {
                let until_s = source.consumer.read_until_s(*rate_hz);
                read_until_s = Some(read_until_s.map_or(until_s, |s: f64| s.max(until_s)));
            }
            for (sum, add) in out.iter_mut().zip(scratch.iter()) {
                *sum += *add;
            }

            if filled > 0 && source.quiet_s >= QUIET_S.max(2.0 * step_s) {
                source.live = false;
                source.step = 0;
                source.missing += filled as u64;
                continue;
            }
            if let Some(spare) = source.backlog(target, *rate_hz, frame_s, dt_s) {
                discarded += source.skip(spare);
            }
            live += 1;
            fill = fill.max(source.consumer.available_frames());
            if filled > 0 {
                starved += 1;
                source.missing += filled as u64;
                suspect.get_or_insert(levels);
            }
        }

        let gap = (late_samples > 0).then(|| Gap {
            silent_samples: late_samples,
            host_gap_us,
            joined: sources.len(),
            levels: suspect.unwrap_or(levels),
        });
        if sources.iter().all(|s| s.missing == 0) {
            *suspect = None;
        }

        let mut ledger = busiest.since(reported);
        *reported = reported.peak(&busiest);
        ledger.frames_pulled = if live > 0 { frames as u64 } else { 0 };
        ledger.underrun_events = u64::from(gap.is_some());
        ledger.samples_zero_filled = late_samples;

        let limit = if live == 0 {
            RingLimit::Dry
        } else if ledger.overrun_events > 0 {
            RingLimit::Full
        } else if starved == live {
            RingLimit::Empty
        } else {
            RingLimit::Free
        };
        stats.add(&ledger);
        stats.note_push_gap_us(host_gap_us);
        bus.live.store(live, Ordering::Relaxed);

        MixReport {
            fill,
            live,
            joined: sources.len(),
            limit,
            overdue,
            discarded,
            starving: starved > 0,
            read_until_s,
            gap,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deviceout_core::{ring, RingProducer};

    const CHANNELS: usize = 2;
    const TARGET: usize = 8;
    const BLOCK: usize = 4;
    const READY: usize = 20;
    const DT: f64 = 0.01;
    const RATE: f64 = 400.0;

    fn bus() -> Arc<SourceBus> {
        Arc::new(SourceBus::default())
    }

    fn mixer(bus: &Arc<SourceBus>) -> (Mixer, Arc<BridgeStats>) {
        let stats = Arc::new(BridgeStats::default());
        let mut mixer = Mixer::new(Arc::clone(bus), Arc::clone(&stats), CHANNELS, RATE);
        mixer.reserve(BLOCK * CHANNELS);
        mixer.fade_frames = 0;
        (mixer, stats)
    }

    fn feed(tx: &mut RingProducer, frames: usize, value: f32) {
        tx.push(&vec![value; frames * CHANNELS]);
    }

    fn join(mixer: &mut Mixer, value: f32, frames: usize) -> (RingProducer, SourceId) {
        let (mut tx, rx) = ring(64, CHANNELS);
        let id = mixer.bus.join(rx);
        mixer.sync();
        feed(&mut tx, frames, value);
        (tx, id)
    }

    #[test]
    fn a_source_stays_out_of_the_mix_until_it_has_a_full_target() {
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        let (mut tx, _) = join(&mut mixer, 1.0, READY - 2);

        let mut out = vec![-1.0f32; BLOCK * CHANNELS];
        let report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.limit, RingLimit::Dry);
        assert_eq!(report.live, 0);
        assert_eq!(report.joined, 1);
        assert!(out.iter().all(|&s| s == 0.0), "还没攒够就出声了");

        feed(&mut tx, 4, 1.0);
        let report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.live, 1);
        assert_eq!(report.limit, RingLimit::Free);
        assert!(out.iter().all(|&s| s == 1.0));
    }

    #[test]
    fn two_sources_are_summed_not_picked() {
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        let (_a, _) = join(&mut mixer, 0.25, READY);
        let (_b, _) = join(&mut mixer, 0.5, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        let report = mixer.pull(&mut out, DT, TARGET);

        assert_eq!(report.live, 2);
        assert!(
            out.iter().all(|&s| (s - 0.75).abs() < 1e-6),
            "两路没有相加: {out:?}"
        );
    }

    #[test]
    fn one_silent_track_never_drags_the_others_down() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut alive, _) = join(&mut mixer, 1.0, READY);
        let (_dead, _) = join(&mut mixer, 1.0, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        let mut report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.live, 2);

        for _ in 0..60 {
            feed(&mut alive, BLOCK, 1.0);
            report = mixer.pull(&mut out, DT, TARGET);
            assert_ne!(report.limit, RingLimit::Empty, "一路停供不该算作整体欠载");
        }

        assert_eq!(report.live, 1, "停供的那一路应当退出混音");
        assert_eq!(stats.underrun_events(), 0, "停供被记成了断流");
        assert!(out.iter().all(|&s| (s - 1.0).abs() < 1e-6));
    }

    #[test]
    fn a_track_that_comes_back_rejoins_after_it_refills() {
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        let (mut tx, _) = join(&mut mixer, 1.0, READY);
        let mut out = vec![0.0f32; BLOCK * CHANNELS];

        for _ in 0..60 {
            mixer.pull(&mut out, DT, TARGET);
        }
        assert_eq!(mixer.pull(&mut out, DT, TARGET).live, 0);

        feed(&mut tx, READY, 1.0);
        let report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.live, 1);
        assert_eq!(report.limit, RingLimit::Free);
    }

    #[test]
    fn a_late_block_is_one_dropout_once_it_arrives() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut a, _) = join(&mut mixer, 1.0, READY);
        let (mut b, _) = join(&mut mixer, 1.0, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        for _ in 0..READY / BLOCK {
            assert_eq!(mixer.pull(&mut out, DT, TARGET).limit, RingLimit::Free);
        }
        for _ in 0..2 {
            assert_eq!(mixer.pull(&mut out, DT, TARGET).limit, RingLimit::Empty);
        }
        assert_eq!(stats.underrun_events(), 0, "还不知道宿主是迟到还是停了");

        feed(&mut a, READY, 1.0);
        feed(&mut b, READY, 1.0);
        let gap = mixer
            .pull(&mut out, DT, TARGET)
            .gap
            .expect("迟到没有留下记录");
        assert_eq!(gap.silent_samples, (2 * BLOCK * CHANNELS) as u64);
        assert_eq!(&gap.levels[..gap.joined], [0, 0]);
        assert_eq!(stats.underrun_events(), 1, "同一次断流只该记一次");
        assert_eq!(stats.samples_zero_filled(), gap.silent_samples);
    }

    #[test]
    fn a_host_that_stops_is_not_a_dropout() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut tx, _) = join(&mut mixer, 1.0, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        for _ in 0..110 {
            mixer.pull(&mut out, DT, TARGET);
        }
        feed(&mut tx, READY, 1.0);
        assert_eq!(mixer.pull(&mut out, DT, TARGET).live, 1);
        assert_eq!(stats.underrun_events(), 0, "停供被记成了断流");
    }

    #[test]
    fn after_a_reconnect_only_new_sound_is_played() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut tx, _) = join(&mut mixer, 1.0, READY);
        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        assert_eq!(mixer.pull(&mut out, DT, TARGET).live, 1);

        feed(&mut tx, 100, 1.0);
        assert!(tx.stats().overrun_events() > 0);
        assert_eq!(mixer.start_over(), 64);
        assert_eq!(mixer.pull(&mut out, DT, TARGET).live, 0);

        feed(&mut tx, READY, 0.5);
        let report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.live, 1);
        assert!(report.fill < READY, "{}", report.fill);
        assert!(out.iter().all(|&s| s == 0.5), "{out:?}");
        assert!(stats.is_clean(), "断开期间的溢出被记成了断流");
    }

    #[test]
    fn a_track_enters_level_with_the_middle_of_its_sawtooth() {
        const STEP: usize = 2_048;
        const FRAMES: usize = 480;
        const LEVEL: usize = 2_528;

        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        mixer.reserve(FRAMES * CHANNELS);
        let (mut tx, rx) = ring(16_384, CHANNELS);
        bus.join(rx);
        mixer.sync();

        let mut out = vec![0.0f32; FRAMES * CHANNELS];
        let mut pushed = 0;
        let mut fills = Vec::new();
        for period in 0..STEP {
            if period * FRAMES >= pushed {
                feed(&mut tx, STEP, 1.0);
                pushed += STEP;
            }
            let mix = mixer.pull(&mut out, DT, LEVEL);
            if mix.live > 0 {
                fills.push(mix.fill as f64);
            }
        }
        let mean = fills.iter().sum::<f64>() / fills.len() as f64;
        assert!(
            (mean - LEVEL as f64).abs() < FRAMES as f64,
            "起步水位均值 {mean:.0} 偏离目标"
        );
    }

    #[test]
    fn a_gap_fades_out_and_the_sound_fades_back_in() {
        const FRAMES: usize = 480;
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        mixer.fade_frames = FADE_FRAMES;
        mixer.reserve(FRAMES * CHANNELS);
        let (mut tx, rx) = ring(16_384, CHANNELS);
        bus.join(rx);
        mixer.sync();
        feed(&mut tx, 5 * FRAMES / 2, 1.0);

        let mut played: Vec<f32> = Vec::new();
        for period in 0..6 {
            if period == 4 {
                feed(&mut tx, 4 * FRAMES, 1.0);
            }
            let mut out = vec![0.0f32; FRAMES * CHANNELS];
            mixer.pull(&mut out, DT, TARGET);
            played.extend(out.iter().step_by(CHANNELS));
        }
        let jump = played
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(played[0].abs(), f32::max);
        assert!(jump < 0.03, "断流边缘有 {jump} 的跳变");
        assert!(played.contains(&1.0));
        assert!(played.iter().any(|s| *s < 0.001));
    }

    #[test]
    fn the_ledger_counts_the_bridge_once_not_once_per_track() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut a, _) = join(&mut mixer, 1.0, READY);
        let (mut b, _) = join(&mut mixer, 1.0, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        mixer.pull(&mut out, DT, TARGET);
        feed(&mut a, BLOCK, 1.0);
        feed(&mut b, BLOCK, 1.0);
        mixer.pull(&mut out, DT, TARGET);

        assert_eq!(
            stats.frames_pushed(),
            (READY + BLOCK) as u64,
            "推入帧数按路数翻倍了"
        );
        assert_eq!(stats.push_events(), 2);
        assert_eq!(stats.frames_pulled(), (BLOCK * 2) as u64);
    }

    #[test]
    fn two_tracks_pushing_on_alternate_periods_are_not_counted_twice() {
        let bus = bus();
        let (mut mixer, stats) = mixer(&bus);
        let (mut a, _) = join(&mut mixer, 1.0, READY);
        let (mut b, _) = join(&mut mixer, 1.0, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        mixer.pull(&mut out, DT, TARGET);

        for round in 0..8 {
            if round % 2 == 0 {
                feed(&mut a, BLOCK * 2, 1.0);
            } else {
                feed(&mut b, BLOCK * 2, 1.0);
            }
            mixer.pull(&mut out, DT, TARGET);
        }

        assert_eq!(
            stats.frames_pushed(),
            (READY + BLOCK * 2 * 4) as u64,
            "两路错相推送，推入帧数被逐周期取最大值累加而虚高"
        );
    }

    #[test]
    fn leaving_takes_the_track_out_of_the_mix() {
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        let (_a, _) = join(&mut mixer, 0.25, READY);
        let (_b, id) = join(&mut mixer, 0.5, READY);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        assert_eq!(mixer.pull(&mut out, DT, TARGET).live, 2);

        bus.leave(id);
        let report = mixer.pull(&mut out, DT, TARGET);
        assert_eq!(report.joined, 1);
        assert_eq!(report.live, 1);
        assert!(out.iter().all(|&s| (s - 0.25).abs() < 1e-6));
    }

    #[test]
    fn a_ring_with_the_wrong_channel_count_is_refused() {
        let bus = bus();
        let (mut mixer, _) = mixer(&bus);
        let (_tx, rx) = ring(64, 1);
        bus.join(rx);

        let mut out = vec![0.0f32; BLOCK * CHANNELS];
        assert_eq!(mixer.pull(&mut out, DT, TARGET).joined, 0);
    }
}

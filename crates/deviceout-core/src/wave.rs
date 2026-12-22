use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

pub const WAVE_BLOCK_S: f64 = 0.0025;
pub const WAVE_BLOCKS: usize = 4_608;

const EMPTY: i64 = i64::MIN;
const GAPS: usize = 32;
const FOLLOW_S: f64 = 1.0;
const JUMP_S: f64 = 0.1;

#[derive(Debug)]
struct Slot {
    block: AtomicI64,
    low: AtomicU32,
    high: AtomicU32,
}

/// 按宿主时间分格 只许一个线程写
#[derive(Debug)]
pub struct WaveHistory {
    slots: Box<[Slot]>,
    newest: AtomicI64,
    lag_s: AtomicU64,
    gaps: [[AtomicU64; 2]; GAPS],
    gap_count: AtomicU64,
}

impl Default for WaveHistory {
    fn default() -> Self {
        Self {
            slots: (0..WAVE_BLOCKS)
                .map(|_| Slot {
                    block: AtomicI64::new(EMPTY),
                    low: AtomicU32::new(0),
                    high: AtomicU32::new(0),
                })
                .collect(),
            newest: AtomicI64::new(EMPTY),
            lag_s: AtomicU64::new(0),
            gaps: std::array::from_fn(|_| Default::default()),
            gap_count: AtomicU64::new(0),
        }
    }
}

impl WaveHistory {
    pub fn record(&self, interleaved: &[f32], channels: usize, rate_hz: f64, end_s: f64) {
        let frames = interleaved.len() / channels;
        let start_s = end_s - frames as f64 / rate_hz;
        let mut block = (start_s / WAVE_BLOCK_S).floor() as i64;
        let mut done = 0;
        while done < frames {
            let edge_s = (block + 1) as f64 * WAVE_BLOCK_S;
            let until = (((edge_s - start_s) * rate_hz).ceil() as usize).clamp(done, frames);
            if until > done {
                self.widen(
                    block,
                    &interleaved[done * channels..until * channels],
                    channels,
                );
            }
            done = until;
            block += 1;
        }
    }

    fn widen(&self, block: i64, interleaved: &[f32], channels: usize) {
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for frame in interleaved.chunks_exact(channels) {
            let mono = frame.iter().sum::<f32>() / channels as f32;
            low = low.min(mono);
            high = high.max(mono);
        }
        let slot = self.slot(block);
        if slot.block.load(Ordering::Relaxed) == block {
            low = low.min(f32::from_bits(slot.low.load(Ordering::Relaxed)));
            high = high.max(f32::from_bits(slot.high.load(Ordering::Relaxed)));
        }
        slot.low.store(low.to_bits(), Ordering::Relaxed);
        slot.high.store(high.to_bits(), Ordering::Relaxed);
        slot.block.store(block, Ordering::Release);
        self.newest.fetch_max(block, Ordering::Release);
    }

    fn slot(&self, block: i64) -> &Slot {
        &self.slots[block.rem_euclid(WAVE_BLOCKS as i64) as usize]
    }

    pub fn at(&self, block: i64) -> Option<(f32, f32)> {
        let slot = self.slot(block);
        (slot.block.load(Ordering::Acquire) == block).then(|| {
            (
                f32::from_bits(slot.low.load(Ordering::Relaxed)),
                f32::from_bits(slot.high.load(Ordering::Relaxed)),
            )
        })
    }

    pub fn newest(&self) -> i64 {
        self.newest.load(Ordering::Acquire)
    }

    pub fn set_lag_s(&self, lag_s: f64) {
        self.lag_s.store(lag_s.to_bits(), Ordering::Relaxed);
    }

    pub fn lag_s(&self) -> f64 {
        f64::from_bits(self.lag_s.load(Ordering::Relaxed))
    }

    pub fn push_gap(&self, start_s: f64, length_s: f64) {
        let n = self.gap_count.load(Ordering::Relaxed);
        let [start, length] = &self.gaps[n as usize % GAPS];
        start.store(start_s.to_bits(), Ordering::Relaxed);
        length.store(length_s.to_bits(), Ordering::Relaxed);
        self.gap_count.store(n + 1, Ordering::Release);
    }

    pub fn gaps(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let known = self.gap_count.load(Ordering::Acquire).min(GAPS as u64) as usize;
        self.gaps[..known].iter().map(|[start, length]| {
            (
                f64::from_bits(start.load(Ordering::Relaxed)),
                f64::from_bits(length.load(Ordering::Relaxed)),
            )
        })
    }
}

/// 抹平宿主回调的抖动
#[derive(Debug)]
pub struct WaveClock {
    end_s: f64,
}

impl Default for WaveClock {
    fn default() -> Self {
        Self {
            end_s: f64::NEG_INFINITY,
        }
    }
}

impl WaveClock {
    pub fn advance(&mut self, block_s: f64, now_s: f64) -> f64 {
        let arrived_s = now_s + block_s / 2.0;
        let late_s = arrived_s - self.end_s - block_s;
        self.end_s = if late_s.abs() > JUMP_S.max(2.0 * block_s) {
            arrived_s
        } else {
            self.end_s + block_s + late_s * (block_s / FOLLOW_S).min(1.0)
        };
        self.end_s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;
    const FRAMES: usize = 120;

    #[test]
    fn each_block_keeps_the_extremes_of_the_mono_mix() {
        let wave = WaveHistory::default();
        let mut sound = vec![0.0f32; 4 * FRAMES * 2];
        sound[2 * (FRAMES + 7)] = 0.8;
        sound[2 * (2 * FRAMES + 3)] = -0.6;
        sound[2 * (3 * FRAMES + 5)..][..2].copy_from_slice(&[0.5, -0.5]);
        wave.record(&sound, 2, RATE, 1.0);

        assert_eq!(wave.at(396), Some((0.0, 0.0)));
        assert_eq!(wave.at(397), Some((0.0, 0.4)));
        assert_eq!(wave.at(398), Some((-0.3, 0.0)));
        assert_eq!(wave.at(399), Some((0.0, 0.0)));
        assert_eq!((wave.at(395), wave.at(400)), (None, None));
        assert_eq!(wave.newest(), 399);
    }

    #[test]
    fn the_blocks_do_not_depend_on_how_the_sound_was_cut() {
        let sound: Vec<f32> = (0..9_600).map(|n| (n as f32 * 0.137).sin()).collect();
        let whole = WaveHistory::default();
        whole.record(&sound, 1, RATE, 2.0);
        let pieces = WaveHistory::default();
        let mut done = 0;
        for piece in sound.chunks(77) {
            done += piece.len();
            pieces.record(piece, 1, RATE, 1.8 + done as f64 / RATE);
        }
        for block in 721..799 {
            let (a, b) = (whole.at(block).unwrap(), pieces.at(block).unwrap());
            assert!((a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02);
        }
    }

    #[test]
    fn an_old_block_gives_way_to_the_one_that_replaces_it() {
        let wave = WaveHistory::default();
        wave.record(&[0.9; FRAMES], 1, RATE, WAVE_BLOCK_S);
        let later = WAVE_BLOCKS as f64 * WAVE_BLOCK_S;
        wave.record(&[0.1; FRAMES], 1, RATE, later + WAVE_BLOCK_S);
        assert_eq!(wave.at(0), None);
        assert_eq!(wave.at(WAVE_BLOCKS as i64), Some((0.1, 0.1)));
    }

    #[test]
    fn the_clock_ignores_jitter_and_follows_a_pause() {
        let mut clock = WaveClock::default();
        let block_s = 512.0 / RATE;
        let mut last = clock.advance(block_s, 5.0);
        for n in 1..2_000 {
            let jitter = if n % 2 == 0 { 0.004 } else { -0.004 };
            let end = clock.advance(block_s, 5.0 + n as f64 * block_s + jitter);
            assert!((end - last - block_s).abs() < 1.0e-4, "{}", end - last);
            last = end;
        }
        let resumed = 5.0 + 2_000.0 * block_s + 3.0;
        assert_eq!(clock.advance(block_s, resumed), resumed + block_s / 2.0);
    }

    #[test]
    fn gaps_keep_their_place_and_length() {
        let wave = WaveHistory::default();
        assert_eq!(wave.gaps().count(), 0);
        for n in 0..40 {
            wave.push_gap(f64::from(n), 0.09);
        }
        assert_eq!(wave.gaps().count(), GAPS);
        assert!(wave.gaps().any(|gap| gap == (39.0, 0.09)));
        assert!(!wave.gaps().any(|gap| gap.0 == 3.0));
    }
}

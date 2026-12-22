use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

pub const LEVEL_BLOCK_S: f64 = 0.005;
pub const LEVEL_HISTORY: usize = 1024;

const FLOOR_DB: f64 = -42.0;
const RANGE_DB: f64 = 34.0;
const RISE_MS: f64 = 15.0;
const FALL_MS: f64 = 110.0;
const SMOOTH_MS: f64 = 20.0;
const IDLE_BLOCKS: f64 = 20.0;

fn step(tau_ms: f64) -> f64 {
    1.0 - (-LEVEL_BLOCK_S * 1.0e3 / tau_ms).exp()
}

/// 宿主和设备两路须用同一时间轴
pub fn level_clock_s() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[derive(Debug)]
pub struct LevelHistory {
    blocks: [AtomicU32; LEVEL_HISTORY],
    count: AtomicU64,
    heard_at_s: AtomicU64,
}

impl Default for LevelHistory {
    fn default() -> Self {
        Self {
            blocks: std::array::from_fn(|_| AtomicU32::new(0)),
            count: AtomicU64::new(0),
            heard_at_s: AtomicU64::new(0),
        }
    }
}

impl LevelHistory {
    fn push(&self, level: f32) {
        let n = self.count.load(Ordering::Relaxed);
        self.blocks[n as usize % LEVEL_HISTORY].store(level.to_bits(), Ordering::Relaxed);
        self.count.store(n + 1, Ordering::Release);
    }

    pub fn origin_s(&self) -> f64 {
        let count = self.count.load(Ordering::Acquire);
        f64::from_bits(self.heard_at_s.load(Ordering::Relaxed)) - count as f64 * LEVEL_BLOCK_S
    }

    pub fn at(&self, position: f64) -> f32 {
        let count = self.count.load(Ordering::Acquire) as f64;
        if position < 0.0 || position < count - LEVEL_HISTORY as f64 + 2.0 {
            return 0.0;
        }
        if position > count - 1.0 {
            let waited = position - (count - 1.0);
            return if waited < IDLE_BLOCKS && count > 0.0 {
                self.block(count as usize - 1)
            } else {
                0.0
            };
        }
        let first = position as usize;
        let part = (position - first as f64) as f32;
        self.block(first) * (1.0 - part) + self.block(first + 1) * part
    }

    fn block(&self, n: usize) -> f32 {
        f32::from_bits(self.blocks[n % LEVEL_HISTORY].load(Ordering::Relaxed))
    }
}

#[derive(Debug)]
pub struct LevelMeter {
    block_frames: usize,
    frames: usize,
    energy: f64,
    envelope: f64,
    smooth: [f64; 2],
}

impl LevelMeter {
    pub fn new(sample_rate_hz: f64) -> Self {
        Self {
            block_frames: ((sample_rate_hz * LEVEL_BLOCK_S).round() as usize).max(1),
            frames: 0,
            energy: 0.0,
            envelope: 0.0,
            smooth: [0.0; 2],
        }
    }

    pub fn record(
        &mut self,
        interleaved: &[f32],
        channels: usize,
        heard_at_s: f64,
        to: &LevelHistory,
    ) {
        self.fill_silence(interleaved.len() / channels, heard_at_s, to);
        for frame in interleaved.chunks_exact(channels) {
            let mono = frame.iter().map(|s| f64::from(*s)).sum::<f64>() / channels as f64;
            self.energy += mono * mono;
            self.frames += 1;
            if self.frames == self.block_frames {
                let level = self.close_block();
                to.push(level);
            }
        }
        let pending_s = self.frames as f64 / self.block_frames as f64 * LEVEL_BLOCK_S;
        to.heard_at_s
            .store((heard_at_s - pending_s).to_bits(), Ordering::Relaxed);
    }

    fn fill_silence(&mut self, frames: usize, heard_at_s: f64, to: &LevelHistory) {
        let blocks = frames as f64 / self.block_frames as f64;
        let last = f64::from_bits(to.heard_at_s.load(Ordering::Relaxed));
        let missing = (heard_at_s - last) / LEVEL_BLOCK_S - blocks;
        if missing < IDLE_BLOCKS.max(2.0 * blocks) {
            return;
        }
        self.frames = 0;
        self.energy = 0.0;
        for _ in 0..(missing as usize).min(LEVEL_HISTORY) {
            let level = self.close_block();
            to.push(level);
        }
    }

    fn close_block(&mut self) -> f32 {
        let mean = self.energy / self.block_frames as f64;
        self.energy = 0.0;
        self.frames = 0;

        let db = 10.0 * (mean + 1.0e-12).log10();
        let target = ((db - FLOOR_DB) / RANGE_DB).clamp(0.0, 1.0).powi(2);
        let tau = if target > self.envelope {
            RISE_MS
        } else {
            FALL_MS
        };
        self.envelope += (target - self.envelope) * step(tau);
        let mut value = self.envelope;
        for stage in &mut self.smooth {
            *stage += (value - *stage) * step(SMOOTH_MS);
            value = *stage;
        }
        value as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    #[test]
    fn the_levels_match_the_reference_block_by_block() {
        let wav = include_bytes!("../tests/data/level-test.wav");
        let samples: Vec<f32> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
            .collect();
        let expected: Vec<f32> = include_str!("../tests/data/level-test.csv")
            .lines()
            .skip(1)
            .map(|line| line.rsplit(',').next().unwrap().trim().parse().unwrap())
            .collect();

        let mut meter = LevelMeter::new(RATE);
        for (n, block) in samples.chunks_exact(meter.block_frames).enumerate() {
            let history = LevelHistory::default();
            meter.record(block, 1, 0.0, &history);
            let level = history.at(0.0);
            assert!(
                (level - expected[n]).abs() <= 1.0e-3,
                "第 {n} 块: {level} 应为 {}",
                expected[n]
            );
        }
        assert_eq!(samples.len() / meter.block_frames, expected.len());
    }

    #[test]
    fn stereo_is_measured_as_its_mono_mix() {
        let history = LevelHistory::default();
        let mut meter = LevelMeter::new(RATE);
        let opposed: Vec<f32> = [0.5, -0.5].repeat(4_800);
        meter.record(&opposed, 2, 0.1, &history);
        assert_eq!(history.at(5.0), 0.0);
        meter.record(&[0.5; 9_600], 2, 0.2, &history);
        assert!(history.at(38.0) > 0.4);
    }

    #[test]
    fn a_host_that_went_away_leaves_silence_behind() {
        let history = LevelHistory::default();
        let mut meter = LevelMeter::new(RATE);
        let loud = vec![0.5f32; 4_800];
        meter.record(&loud, 1, 1.0, &history);
        meter.record(&loud, 1, 3.0, &history);

        let origin = history.origin_s();
        let level = |at_s: f64| history.at((at_s - origin) / LEVEL_BLOCK_S);
        assert!(level(0.99) > 0.4, "{}", level(0.99));
        assert!(level(2.5) < 0.01, "{}", level(2.5));
        assert!(level(2.99) > 0.4, "{}", level(2.99));
        assert!(level(3.02) > 0.4, "刚到的最后一块应当先保持");
        assert_eq!(level(3.5), 0.0);
    }
}

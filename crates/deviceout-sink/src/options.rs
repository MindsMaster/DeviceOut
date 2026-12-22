use std::time::Duration;

const EARLY_WAKE: f64 = 0.25;

pub const MIN_QUEUE_PERIODS: u32 = 1;
pub const MAX_QUEUE_PERIODS: u32 = 4;
pub const DEFAULT_QUEUE_PERIODS: u32 = 4;

#[derive(Debug, Clone, Copy)]
pub struct SinkOptions {
    pub buffer_ms: u32,
    pub queue_periods: u32,
    pub exclusive: bool,
}

impl Default for SinkOptions {
    fn default() -> Self {
        Self {
            buffer_ms: 80,
            queue_periods: DEFAULT_QUEUE_PERIODS,
            exclusive: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
    NotAllowed,
    InUse,
    Format,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusiveRefusal {
    pub kind: RefusalKind,
    pub detail: String,
}

pub fn device_queue_limit(period_frames: usize, buffer_frames: usize, periods: u32) -> usize {
    let periods = periods.clamp(MIN_QUEUE_PERIODS, MAX_QUEUE_PERIODS) as usize;
    period_frames
        .saturating_mul(periods)
        .clamp(1, buffer_frames.max(1))
}

/// 设备空一整个周期才会静音
pub fn silent_frames(empty_for: Duration, period_frames: usize, rate_hz: u32) -> usize {
    let periods = empty_for.as_secs_f64() * f64::from(rate_hz) / period_frames as f64;
    (periods + EARLY_WAKE).floor() as usize * period_frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_queue_holds_the_requested_periods_not_the_whole_buffer() {
        assert_eq!(device_queue_limit(480, 4_800, 2), 960);
        assert_eq!(device_queue_limit(480, 4_800, 3), 1_440);
        assert_eq!(device_queue_limit(480, 4_800, 4), 1_920);
        assert_eq!(device_queue_limit(128, 4_800, 2), 256);
    }

    #[test]
    fn a_queue_refilled_within_its_period_was_never_silent() {
        let silent = |ms: u64| silent_frames(Duration::from_millis(ms), 480, 48_000);
        assert_eq!(silent(0), 0);
        assert_eq!(silent(6), 0);
        assert_eq!(silent(10), 480);
        assert_eq!(silent(300), 14_400);
    }

    #[test]
    fn a_silly_period_count_is_pulled_back_into_range() {
        assert_eq!(device_queue_limit(480, 4_800, 0), 480);
        assert_eq!(device_queue_limit(480, 4_800, 1), 480);
        assert_eq!(device_queue_limit(480, 4_800, u32::MAX), 1_920);
    }

    #[test]
    fn the_device_queue_never_exceeds_the_allocated_buffer() {
        assert_eq!(device_queue_limit(480, 480, 2), 480);
        assert_eq!(device_queue_limit(480, 0, 2), 1);
        assert_eq!(device_queue_limit(usize::MAX, 1_920, 2), 1_920);
    }
}

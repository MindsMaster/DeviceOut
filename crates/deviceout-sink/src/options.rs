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

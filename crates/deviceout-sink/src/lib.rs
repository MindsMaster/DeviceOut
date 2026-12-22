pub mod device;
pub mod error;
pub mod options;

#[cfg(windows)]
pub mod priority;
#[cfg(windows)]
pub mod render;
#[cfg(windows)]
pub mod wasapi;

pub use device::{DeviceInfo, SampleFormat, StreamFormat};
pub use error::SinkError;
pub use options::{
    device_queue_limit, silent_frames, ExclusiveRefusal, RefusalKind, SinkOptions,
    DEFAULT_QUEUE_PERIODS, MAX_QUEUE_PERIODS, MIN_QUEUE_PERIODS,
};
#[cfg(windows)]
pub use priority::AudioPriority;
#[cfg(windows)]
pub use render::WasapiSink;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WriteReport {
    pub queued_frames: usize,
    pub thinnest_frames: usize,
    pub silent_frames: usize,
}

pub trait AudioSink: Send {
    fn format(&self) -> StreamFormat;
    fn period_frames(&self) -> usize;
    fn buffer_frames(&self) -> usize;
    fn queue_limit_frames(&self) -> usize {
        self.buffer_frames()
    }
    fn min_period_frames(&self) -> usize {
        0
    }
    fn prefill_silence(&mut self) -> Result<usize, SinkError>;
    fn exclusive(&self) -> bool {
        false
    }
    fn exclusive_refusal(&self) -> Option<&ExclusiveRefusal> {
        None
    }
    fn start(&mut self) -> Result<(), SinkError>;
    fn stop(&mut self) -> Result<(), SinkError>;
    fn write(&mut self, interleaved: &[f32]) -> Result<WriteReport, SinkError>;
}

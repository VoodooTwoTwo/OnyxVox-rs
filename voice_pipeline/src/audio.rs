use anyhow::Result;
use std::time::Duration;

/// Audio data container produced by [`AudioSource`] implementations.
pub type AudioBuffer = Vec<f32>;

/// Captures the framing strategy applied by an [`AudioSource`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioCaptureConfig {
    /// PCM sample rate expressed in Hertz.
    pub sample_rate_hz: u32,
    /// Number of interleaved channels. The pipeline consumes mono buffers, but
    /// sources may deliver multi-channel data that gets down-mixed.
    pub channels: u16,
    /// Number of samples that form a logical frame.
    pub frame_length: usize,
    /// Temporal stride between consecutive frames.
    pub hop_length: usize,
}

impl AudioCaptureConfig {
    /// Convenience constructor frequently used with NNAPI assisted models that
    /// expect 16 kHz mono input.
    pub fn speech_default() -> Self {
        Self {
            sample_rate_hz: 16_000,
            channels: 1,
            frame_length: 512,
            hop_length: 160,
        }
    }

    /// Returns the frame duration.
    pub fn frame_duration(&self) -> Duration {
        let samples_per_second = self.sample_rate_hz as f32;
        let seconds = self.frame_length as f32 / samples_per_second;
        Duration::from_secs_f32(seconds)
    }
}

/// Abstract audio input.
pub trait AudioSource: Send {
    /// Returns the capture configuration describing the emitted buffers.
    fn config(&self) -> &AudioCaptureConfig;

    /// Fetches the next audio frame, or `Ok(None)` when the stream has ended.
    fn next_frame(&mut self) -> Result<Option<AudioBuffer>>;
}

/// Helper that applies a mono mix-down on multi-channel buffers.
pub fn downmix_to_mono(buffer: &[f32], channels: u16) -> AudioBuffer {
    if channels <= 1 {
        return buffer.to_vec();
    }

    buffer
        .chunks(channels as usize)
        .map(|frame| frame.iter().copied().sum::<f32>() / channels as f32)
        .collect()
}

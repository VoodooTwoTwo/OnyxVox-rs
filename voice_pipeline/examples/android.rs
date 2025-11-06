use anyhow::Result;
use voice_pipeline::audio::{AudioBuffer, AudioCaptureConfig, AudioSource};
use voice_pipeline::features::{MelSpectrogram, MelSpectrogramConfig};
use voice_pipeline::pipeline::VoicePipelineBuilder;

/// Minimal dummy source that generates silence. Real applications should
/// implement [`AudioSource`] using Android's `AAudio` or `Oboe` layers.
struct SilenceSource {
    config: AudioCaptureConfig,
    frames_remaining: usize,
}

impl SilenceSource {
    fn new(config: AudioCaptureConfig, frames: usize) -> Self {
        Self {
            config,
            frames_remaining: frames,
        }
    }
}

impl AudioSource for SilenceSource {
    fn config(&self) -> &AudioCaptureConfig {
        &self.config
    }

    fn next_frame(&mut self) -> Result<Option<AudioBuffer>> {
        if self.frames_remaining == 0 {
            return Ok(None);
        }
        self.frames_remaining -= 1;
        Ok(Some(vec![0.0; self.config.frame_length]))
    }
}

fn main() -> Result<()> {
    let capture = AudioCaptureConfig::speech_default();
    let extractor = MelSpectrogram::new(MelSpectrogramConfig::from_capture(&capture))?;
    let source = SilenceSource::new(capture.clone(), 5);

    let mut pipeline = VoicePipelineBuilder::new(source, extractor)
        .with_model_from_file("/sdcard/models/command_recognizer.onnx")?;

    while let Ok(logits) = pipeline.process_next() {
        println!("Frame logits: {:?}", logits);
    }

    Ok(())
}

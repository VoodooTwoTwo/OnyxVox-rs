# Voice Pipeline

A modular voice processing pipeline written in Rust targeting Android devices.
It wires together audio capture, feature extraction, and ONNX Runtime inference
(with NNAPI acceleration) so that teams can rapidly prototype wake-word or
command-recognition workloads.

## Highlights

- **Modular stages** – plug in custom audio sources, feature extractors, or
  ONNX models without rewriting orchestration code.
- **ONNX Runtime + NNAPI** – leverages the Android Neural Networks API via the
  official ONNX Runtime execution provider for low-latency inference on mobile
  hardware.
- **Pure Rust feature extraction** – provides a light-weight mel-spectrogram
  implementation with no external FFT dependencies, making it easy to audit and
  ship in constrained environments.

## Getting Started

```bash
cargo add voice_pipeline --path ./voice_pipeline
```

```rust
use voice_pipeline::{
    AudioCaptureConfig, MelSpectrogram, MelSpectrogramConfig, VoicePipelineBuilder,
};

# fn build_pipeline() -> anyhow::Result<()> {
let capture = AudioCaptureConfig::speech_default();
let extractor = MelSpectrogram::new(MelSpectrogramConfig::from_capture(&capture))?;
let source = MyAndroidSource::new(capture.clone());
let mut pipeline = VoicePipelineBuilder::new(source, extractor)
    .with_model_from_file("/sdcard/models/command_recognizer.onnx")?;
# Ok(())
# }
```

## Android Integration Notes

1. Install the pre-built ONNX Runtime shared library for Android and ensure it
   is packaged with your Rust JNI layer or NDK project.
2. Set the `ORT_NNAPI_HOME` environment variable to the directory that contains
   `libonnxruntime_providers_nnapi.so` before creating the session.
3. Combine the crate with Android audio capture APIs (e.g. [Oboe] or the NDK
   `AAudio` API) to feed real microphone data into the pipeline.
4. Use the provided `examples/android.rs` entry point as a template for your JNI
   bridge or command-line prototype.

[Oboe]: https://github.com/google/oboe

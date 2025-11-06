//! Modular voice processing pipeline with ONNX Runtime + NNAPI support.
//!
//! This crate provides an opinionated yet composable set of building blocks for
//! creating low-latency voice assistants on Android. The focus is to keep
//! components decoupled so that application developers can swap audio capture,
//! feature extraction, and model inference pieces while retaining a consistent
//! orchestration surface.

pub mod audio;
pub mod features;
pub mod inference;
pub mod pipeline;

pub use crate::audio::{AudioBuffer, AudioCaptureConfig, AudioSource};
pub use crate::features::{FeatureExtractor, MelSpectrogramConfig};
pub use crate::inference::{OnnxInferenceSession, OnnxSessionBuilder};
pub use crate::pipeline::{PipelineError, PipelineInitError, VoicePipeline, VoicePipelineBuilder};

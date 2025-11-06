use crate::audio::{downmix_to_mono, AudioSource};
use crate::features::FeatureExtractor;
use crate::inference::{OnnxInferenceSession, OnnxSessionBuilder};
use std::path::Path;
use thiserror::Error;

/// Errors produced while orchestrating the streaming voice pipeline.
#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("audio source error: {0}")]
    Audio(#[source] anyhow::Error),
    #[error("feature extraction error: {0}")]
    Features(#[source] anyhow::Error),
    #[error("onnx runtime error: {0}")]
    Inference(#[from] onnxruntime::error::OrtError),
    #[error("audio stream ended")]
    EndOfStream,
}

/// Errors produced while constructing the pipeline.
#[derive(Debug, Error)]
pub enum PipelineInitError {
    #[error("failed to configure inference session: {0}")]
    Inference(#[source] onnxruntime::error::OrtError),
}

/// Builder that composes the audio, feature, and inference stages into a
/// reusable [`VoicePipeline`].
pub struct VoicePipelineBuilder<S, F> {
    source: S,
    extractor: F,
    session_builder: OnnxSessionBuilder,
}

impl<S, F> VoicePipelineBuilder<S, F> {
    pub fn new(source: S, extractor: F) -> Self {
        Self {
            source,
            extractor,
            session_builder: OnnxSessionBuilder::default(),
        }
    }

    pub fn session_builder(mut self, builder: OnnxSessionBuilder) -> Self {
        self.session_builder = builder;
        self
    }

    pub fn with_nnapi(mut self, enabled: bool) -> Self {
        self.session_builder = self.session_builder.with_nnapi(enabled);
        self
    }

    pub fn with_model_from_file<P: AsRef<Path>>(
        self,
        model_path: P,
    ) -> Result<VoicePipeline<S, F>, PipelineInitError>
    where
        S: AudioSource,
        F: FeatureExtractor,
    {
        let session = self
            .session_builder
            .build_from_file(model_path)
            .map_err(PipelineInitError::Inference)?;
        Ok(VoicePipeline::new(self.source, self.extractor, session))
    }
}

/// Runtime pipeline orchestrating all modular stages.
pub struct VoicePipeline<S, F> {
    source: S,
    extractor: F,
    session: OnnxInferenceSession,
}

impl<S, F> VoicePipeline<S, F> {
    pub fn new(source: S, extractor: F, session: OnnxInferenceSession) -> Self {
        Self {
            source,
            extractor,
            session,
        }
    }
}

impl<S, F> VoicePipeline<S, F>
where
    S: AudioSource,
    F: FeatureExtractor,
{
    pub fn process_next(&mut self) -> Result<Vec<f32>, PipelineError> {
        let frame = self
            .source
            .next_frame()
            .map_err(PipelineError::Audio)?
            .ok_or(PipelineError::EndOfStream)?;
        let channels = self.source.config().channels;
        let mono = downmix_to_mono(&frame, channels);
        let features = self
            .extractor
            .extract(&mono)
            .map_err(PipelineError::Features)?;
        let logits = self
            .session
            .run(features)
            .map_err(PipelineError::Inference)?;
        Ok(logits)
    }
}

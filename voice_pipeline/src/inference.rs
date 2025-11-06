use ndarray::{Array2, IxDyn};
use once_cell::sync::Lazy;
use onnxruntime::{
    environment::Environment,
    error::OrtResult,
    execution_providers::{ExecutionProvider, NnapiExecutionProviderOptions},
    ndarray_tensor::NdArrayTensor,
    session::Session,
    tensor::OrtOwnedTensor,
    GraphOptimizationLevel, LoggingLevel,
};
use std::path::Path;
use std::sync::Arc;

/// Shared ONNX Runtime environment to amortize initialization costs on mobile
/// devices. Android applications typically host a single process so using a
/// lazily initialized global is acceptable and avoids repeated heap
/// allocations.
static GLOBAL_ENVIRONMENT: Lazy<Arc<Environment>> = Lazy::new(|| {
    Arc::new(
        Environment::builder()
            .with_name("voice-pipeline")
            .with_log_level(LoggingLevel::Warning)
            .build()
            .expect("failed to create ONNX Runtime environment"),
    )
});

/// Builder that captures ONNX Runtime session preferences before loading a
/// model.
#[derive(Debug, Clone)]
pub struct OnnxSessionBuilder {
    pub optimization_level: GraphOptimizationLevel,
    pub use_nnapi: bool,
    pub intra_threads: Option<usize>,
}

impl Default for OnnxSessionBuilder {
    fn default() -> Self {
        Self {
            optimization_level: GraphOptimizationLevel::All,
            use_nnapi: true,
            intra_threads: Some(2),
        }
    }
}

impl OnnxSessionBuilder {
    pub fn with_optimization_level(mut self, level: GraphOptimizationLevel) -> Self {
        self.optimization_level = level;
        self
    }

    pub fn with_nnapi(mut self, enabled: bool) -> Self {
        self.use_nnapi = enabled;
        self
    }

    pub fn with_intra_threads(mut self, threads: Option<usize>) -> Self {
        self.intra_threads = threads;
        self
    }

    pub fn build_from_file<P: AsRef<Path>>(self, model_path: P) -> OrtResult<OnnxInferenceSession> {
        let environment = GLOBAL_ENVIRONMENT.clone();
        let mut session_builder = environment
            .new_session_builder()?
            .with_optimization_level(self.optimization_level)?;

        if let Some(threads) = self.intra_threads {
            session_builder = session_builder.with_intra_threads(threads as i16)?;
        }

        if self.use_nnapi {
            let nnapi_options = NnapiExecutionProviderOptions::default();
            session_builder =
                session_builder.with_execution_provider(ExecutionProvider::Nnapi(nnapi_options))?;
        }

        let session = session_builder.with_model_from_file(model_path)?;
        Ok(OnnxInferenceSession {
            session,
            environment,
        })
    }
}

/// Wrapper around a configured ONNX Runtime session.
pub struct OnnxInferenceSession {
    session: Session,
    environment: Arc<Environment>,
}

impl OnnxInferenceSession {
    pub fn run(&self, features: Array2<f32>) -> OrtResult<Vec<f32>> {
        let input_tensor = NdArrayTensor::from_array(features.into_dyn());
        let outputs: Vec<OrtOwnedTensor<f32, IxDyn>> = self.session.run(vec![input_tensor])?;
        let mut flattened = Vec::new();
        for output in outputs {
            flattened.extend_from_slice(output.as_slice()?);
        }
        Ok(flattened)
    }
}


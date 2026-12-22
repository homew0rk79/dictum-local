mod live_vendors;
pub mod native;
pub mod prosody;
pub mod realtime;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct TranscribeOpts {
    pub model: String,
    pub language: Option<String>,
    pub biasing: Vec<String>,
    pub cancellation: tokio_util::sync::CancellationToken,
    /// Local streaming only: add question marks from the final pitch contour.
    pub intonation_questions: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Transcript {
    pub text: String,
    pub cost_usd: Option<f64>,
    pub language: Option<String>,
    #[serde(default)]
    pub segments: Vec<serde_json::Value>,
}

#[derive(Debug, Error)]
pub enum TranscribeError {
    #[error("the local engine is unavailable: {0}")]
    Unavailable(String),
    #[error("local transcription failed: {0}")]
    InvalidResponse(String),
    #[error("transcription was cancelled")]
    Cancelled,
}

impl TranscribeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unavailable(_) => "provider_error",
            Self::InvalidResponse(_) => "provider_error",
            Self::Cancelled => "cancelled",
        }
    }
}

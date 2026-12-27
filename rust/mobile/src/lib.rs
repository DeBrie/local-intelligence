//! Shared Swift/Kotlin surface. The host owns the sandbox and model lifecycle.
use local_intelligence::{onnx::Bert, Error};
use local_intelligence_retrieval::Retrieval;
use local_intelligence_tokenizer::{TokenizerError, WordPieceTokenizer};
use std::path::Path;
use std::sync::{Arc, Mutex};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("Input exceeds the model sequence length")]
    TooLong,
    #[error("{detail}")]
    Failure { detail: String },
}

fn failure(error: impl std::fmt::Display) -> MobileError {
    MobileError::Failure {
        detail: error.to_string(),
    }
}

impl From<Error> for MobileError {
    fn from(error: Error) -> Self {
        match error {
            Error::Tokenizer(TokenizerError::Truncated) => Self::TooLong,
            _ => failure(error),
        }
    }
}

#[derive(uniffi::Record)]
pub struct SentimentScores {
    pub label: String,
    pub confidence: f64,
    pub positive: f64,
    pub negative: f64,
    pub truncated: bool,
}

#[derive(uniffi::Record)]
pub struct PiiSpan {
    pub kind: String,
    pub start_index: i32,
    pub end_index: i32,
    pub confidence: f64,
}

#[derive(uniffi::Object)]
pub struct BertSession {
    model: Mutex<Bert>,
    intra_op_num_threads: Option<u32>,
}

#[uniffi::export]
impl BertSession {
    #[uniffi::constructor]
    pub fn load(model_path: String, vocab_path: String) -> Result<Arc<Self>, MobileError> {
        Self::load_with_threads(model_path, vocab_path, None)
    }

    #[uniffi::constructor]
    pub fn load_with_threads(
        model_path: String,
        vocab_path: String,
        intra_op_num_threads: Option<u32>,
    ) -> Result<Arc<Self>, MobileError> {
        let model = Bert::load_files_with_threads(
            Path::new(&model_path),
            Path::new(&vocab_path),
            intra_op_num_threads,
        )?;
        Ok(Arc::new(Self {
            model: Mutex::new(model),
            intra_op_num_threads,
        }))
    }

    /// Returns the requested override, not the size of the runtime's worker pool.
    pub fn intra_op_num_threads(&self) -> Option<u32> {
        self.intra_op_num_threads
    }

    pub fn sentiment(&self, text: String, threshold: f64) -> Result<SentimentScores, MobileError> {
        let scores = self
            .model
            .lock()
            .map_err(failure)?
            .sentiment(&text, threshold as f32)?;
        Ok(SentimentScores {
            label: scores.label.into(),
            confidence: scores.confidence.into(),
            positive: scores.positive.into(),
            negative: scores.negative.into(),
            truncated: scores.truncated,
        })
    }

    pub fn detect(&self, text: String, threshold: f64) -> Result<Vec<PiiSpan>, MobileError> {
        let spans = self
            .model
            .lock()
            .map_err(failure)?
            .detect(&text, threshold as f32)?;
        Ok(spans
            .into_iter()
            .map(|span| PiiSpan {
                kind: span.kind.into(),
                start_index: span.start_index,
                end_index: span.end_index,
                confidence: span.confidence.into(),
            })
            .collect())
    }
}

#[derive(uniffi::Record)]
pub struct MobileTokens {
    pub input_ids: Vec<i32>,
    pub attention_mask: Vec<i32>,
    pub token_to_char_start: Vec<i32>,
    pub token_to_char_end: Vec<i32>,
    pub token_count: u32,
    pub truncated: bool,
}

#[derive(uniffi::Object)]
pub struct MobileTokenizer(WordPieceTokenizer);

#[uniffi::export]
impl MobileTokenizer {
    #[uniffi::constructor]
    pub fn load(path: String) -> Result<Arc<Self>, MobileError> {
        Ok(Arc::new(Self(
            WordPieceTokenizer::from_file(path).map_err(failure)?,
        )))
    }

    pub fn encode(
        &self,
        text: String,
        max_length: u32,
        add_special_tokens: bool,
    ) -> Result<MobileTokens, MobileError> {
        let tokens = self
            .0
            .tokenize(&text, max_length as usize, add_special_tokens)
            .map_err(failure)?;
        Ok(MobileTokens {
            input_ids: tokens.input_ids,
            attention_mask: tokens.attention_mask,
            token_to_char_start: tokens.token_to_char_start,
            token_to_char_end: tokens.token_to_char_end,
            token_count: tokens.token_count,
            truncated: tokens.truncated,
        })
    }
}

#[derive(uniffi::Object, Default)]
pub struct MobileRetrieval(Retrieval);

#[uniffi::export]
impl MobileRetrieval {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn execute_retrieval(
        &self,
        request: String,
        database_directory: String,
    ) -> Result<String, MobileError> {
        #[cfg(feature = "portable")]
        return local_intelligence_sdk::hybrid::dispatch_mobile(
            &self.0,
            &request,
            &database_directory,
        )
        .map_err(failure);
        #[cfg(not(feature = "portable"))]
        self.0
            .dispatch_in(&request, &database_directory)
            .map_err(failure)
    }
}

/// React Native uses the same local model files and request format as standalone SDKs.
#[cfg(feature = "portable")]
#[uniffi::export(callback_interface)]
pub trait MobileDeltaListener: Send + Sync {
    fn on_delta(&self, delta: String) -> bool;
}

#[cfg(feature = "portable")]
#[uniffi::export]
pub fn execute_local(
    request: String,
    listener: Option<Box<dyn MobileDeltaListener>>,
) -> Result<String, MobileError> {
    local_intelligence_sdk::dispatch(request, |delta| {
        listener
            .as_ref()
            .is_none_or(|sink| sink.on_delta(delta.to_owned()))
    })
    .map_err(failure)
}

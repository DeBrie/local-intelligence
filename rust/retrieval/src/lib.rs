//! SQLite-backed local vector storage and source-grounded text retrieval.
mod database;
mod dispatch;
mod grounding;
mod hybrid;
mod rag;
mod vector;

pub use dispatch::{dispatch, dispatch_with, Retrieval};
pub use grounding::{contains_mask, sentences, StrictQuery};
pub use hybrid::Hybrid;
pub use rag::{Answer, Passage, Rag, RetrievalOptions};
pub use vector::{Entry, IndexConfig, SearchOptions, SearchResult, Stats, VectorStore};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Index storage: {0}")]
    Storage(#[from] std::io::Error),
    #[error("Embedding failed: {0}")]
    Embedding(String),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

// Identifiers must be interpolated in SQLite. Bind all document values separately.
fn validate_table(name: &str) -> Result<()> {
    if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(Error::Invalid("Invalid table name"));
    }
    Ok(())
}

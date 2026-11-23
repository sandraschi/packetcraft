//! Error types for PacketCraft L1 core.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PacketError {
    #[error("Request or resource not found: {0}")]
    NotFound(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("JSON parse or serialization error: {0}")]
    Serialization(String),

    #[error("SQLite storage error: {0}")]
    Storage(String),

    #[error("Not implemented: {0}")]
    NotImplemented(String),
}

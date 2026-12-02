//! Error and cancellation types matching `@clack/prompts`.

use std::fmt;
use std::io;

/// Error returned by interactive prompts and terminal operations.
#[derive(Debug)]
pub enum PromptError {
    /// The user canceled the prompt (for example via `Ctrl+C` or `Esc`).
    Cancelled,
    /// An underlying terminal or I/O error occurred.
    Io(io::Error),
}

/// Convenience result alias used across `rprompts`.
pub type PromptResult<T> = Result<T, PromptError>;

impl PromptError {
    /// Returns `true` if this error represents user cancellation.
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

impl fmt::Display for PromptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Operation canceled"),
            Self::Io(err) => write!(f, "terminal I/O error: {err}"),
        }
    }
}

impl std::error::Error for PromptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cancelled => None,
            Self::Io(err) => Some(err),
        }
    }
}

impl From<io::Error> for PromptError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Returns `true` when a prompt result represents user cancellation.
///
/// Mirrors `isCancel(value)` from `@clack/prompts`.
pub fn is_cancel<T>(result: &PromptResult<T>) -> bool {
    matches!(result, Err(PromptError::Cancelled))
}

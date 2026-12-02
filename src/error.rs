use std::fmt;
use std::io;

#[derive(Debug)]
pub enum PromptError {
    Cancelled,

    Io(io::Error),
}

pub type PromptResult<T> = Result<T, PromptError>;

impl PromptError {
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

pub fn is_cancel<T>(result: &PromptResult<T>) -> bool {
    matches!(result, Err(PromptError::Cancelled))
}

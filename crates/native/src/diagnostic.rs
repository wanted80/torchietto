use std::{fmt, ops::Range};
use torchietto_model::SourceError;

/// Location offsets are recorded when adding context. Neither file names nor
/// author-provided messages need to be parsed to recover a source location.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Diagnostic {
    message: String,
    path: Option<Range<usize>>,
    line: Option<usize>,
    detail_start: usize,
}

impl Diagnostic {
    pub(crate) fn at(path: impl fmt::Display, detail: impl fmt::Display) -> Self {
        Self::from(detail.to_string()).with_path(path)
    }

    pub(crate) fn at_line(path: &str, line: usize, detail: impl fmt::Display) -> Self {
        Self::from(detail.to_string()).with_context_at_line(path, line)
    }

    pub(crate) fn source(path: impl fmt::Display, error: SourceError) -> Self {
        Self::from(error).with_path(path)
    }

    pub(crate) fn with_path(self, path: impl fmt::Display) -> Self {
        let path = path.to_string();
        self.prepend(path.len(), None, format!("{path}: "))
    }

    /// Keep a nested error's original location while including its caller in the message.
    pub(crate) fn with_context_at_line(self, path: &str, line: usize) -> Self {
        self.prepend(path.len(), Some(line), format!("{path}:{line}: "))
    }

    fn prepend(mut self, path_len: usize, line: Option<usize>, mut prefix: String) -> Self {
        let offset = prefix.len();
        self.path = Some(match self.path {
            Some(original) => original.start + offset..original.end + offset,
            None => {
                self.line = self.line.or(line);
                0..path_len
            }
        });
        self.detail_start += offset;
        prefix.push_str(&self.message);
        self.message = prefix;
        self
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn into_message(self) -> String {
        self.message
    }

    pub(crate) fn location(&self) -> Option<(&str, Option<usize>, &str)> {
        Some((
            &self.message[self.path.clone()?],
            self.line,
            &self.message[self.detail_start..],
        ))
    }
}

impl From<SourceError> for Diagnostic {
    fn from(error: SourceError) -> Self {
        let message = error.to_string();
        Self {
            detail_start: message.len() - error.detail.len(),
            message,
            path: None,
            line: error.line,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.message)
    }
}

impl std::error::Error for Diagnostic {}

impl From<String> for Diagnostic {
    fn from(message: String) -> Self {
        Self {
            message,
            path: None,
            line: None,
            detail_start: 0,
        }
    }
}

impl From<&str> for Diagnostic {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl From<Diagnostic> for String {
    fn from(error: Diagnostic) -> Self {
        error.into_message()
    }
}

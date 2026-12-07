use std::{fmt, ops::Range};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Diagnostic {
    message: String,
    location: Option<Location>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Location {
    path: Range<usize>,
    detail_start: usize,
    line: Option<usize>,
}

impl Diagnostic {
    pub(crate) fn at(path: impl fmt::Display, detail: impl fmt::Display) -> Self {
        let path = path.to_string();
        let message = format!("{path}: {detail}");
        let mut detail_start = path.len() + 2;
        // Model and front matter parsers supply a line relative to the file.
        let line = message[detail_start..]
            .strip_prefix("line ")
            .and_then(|tail| tail.split_once(": "))
            .and_then(|(number, _)| {
                let line = number.parse().ok()?;
                detail_start += "line ".len() + number.len() + 2;
                Some(line)
            });
        Self {
            message,
            location: Some(Location {
                path: 0..path.len(),
                detail_start,
                line,
            }),
        }
    }

    pub(crate) fn at_line(path: &str, line: usize, detail: impl fmt::Display) -> Self {
        let prefix = format!("{path}:{line}: ");
        Self {
            message: format!("{prefix}{detail}"),
            location: Some(Location {
                path: 0..path.len(),
                detail_start: prefix.len(),
                line: Some(line),
            }),
        }
    }

    /// Include the caller in the message while pointing the terminal at the original error.
    pub(crate) fn with_context_at_line(self, path: &str, line: usize) -> Self {
        let mut diagnostic = Self::at_line(path, line, &self.message);
        if let Some(mut location) = self.location {
            let prefix_len = diagnostic.message.len() - self.message.len();
            location.path = location.path.start + prefix_len..location.path.end + prefix_len;
            location.detail_start += prefix_len;
            diagnostic.location = Some(location);
        }
        diagnostic
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn into_message(self) -> String {
        self.message
    }

    pub(crate) fn location(&self) -> Option<(&str, Option<usize>, &str)> {
        let location = self.location.as_ref()?;
        Some((
            &self.message[location.path.clone()],
            location.line,
            &self.message[location.detail_start..],
        ))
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
            location: None,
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

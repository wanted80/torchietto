use alloc::string::String;
use core::fmt;

/// A problem in source text. The caller supplies the file path, if known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceError {
    /// One-based line in the original file, including any front matter.
    pub line: Option<usize>,
    /// Explanation without a location prefix.
    pub detail: String,
}

impl SourceError {
    /// Locate a problem on a specific source line.
    pub fn at(line: usize, detail: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            detail: detail.into(),
        }
    }
}
impl fmt::Display for SourceError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(out, "line {line}: ")?;
        }
        out.write_str(&self.detail)
    }
}
impl core::error::Error for SourceError {}

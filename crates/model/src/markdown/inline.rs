//! Inline scanning shared by the original and extended Markdown grammars.
//!
//! All cursors are UTF-8 byte offsets. Only ASCII markers advance by one byte.
//! The pending literal starts at `plain` and includes any rejected openers. Only
//! a complete span flushes it, so malformed syntax cannot split a text node
//! or silently increase the node count.
//!
//! Each pass advances monotonically. Matched siblings occupy disjoint byte
//! ranges. A nested body is scanned again with its own delimiter offsets,
//! bounded by the 16-level limit. The marker loop also pays for ordered map
//! lookups and grammar-specific searches for complete destinations.

use super::{
    code_end,
    styles::{Pairs, Style},
};
use crate::SourceError;
use alloc::{string::String, vec::Vec};

/// A grammar can consume a complete span or leave its opener in the literal.
pub(super) enum Step<N> {
    Literal(usize),
    Emit(usize, N),
}

/// Grammar-specific spans are resolved against the same source slice that
/// supplied the delimiter index. Recursion creates a fresh index for each
/// label and style body. Siblings never share or revisit consumed input.
pub(super) trait Grammar {
    type Node;
    fn text(value: String) -> Self::Node;
    fn code(value: String) -> Self::Node;
    fn styled(
        &mut self,
        style: Style,
        body: &str,
        line: usize,
        depth: usize,
    ) -> Result<Self::Node, SourceError>;
    fn special(
        &mut self,
        pos: usize,
        line: usize,
        depth: usize,
        preceding: &str,
    ) -> Result<Step<Self::Node>, SourceError>;
}

pub(super) fn scan<G: Grammar>(
    source: &str,
    mut line: usize,
    depth: usize,
    styles: Pairs,
    mut grammar: G,
) -> Result<Vec<G::Node>, SourceError> {
    if depth > 16 {
        return Err(SourceError::at(line, "inline nesting exceeds 16 levels"));
    }
    let mut out = Vec::new();
    let (mut plain, mut pos) = (0, 0);
    while let Some(offset) = source[pos..].find(['`', '[', '!', '*', '~', '\\', '\n']) {
        let start = pos + offset;
        let rest = &source[start..];
        let mut text = &source[plain..start];
        // Code is opaque. Matched styles consume both delimiters and recurse
        // only on their body. The dialect then handles links and escapes.
        let step = if let Some(tail) = rest.strip_prefix('`')
            && let Some(n) = code_end(tail)
        {
            Step::Emit(n + 2, G::code(tail[..n].into()))
        } else if let Some(&(style, close)) = styles.get(&start) {
            let width = style.width();
            let body = &source[start + width..close];
            Step::Emit(
                close + width - start,
                grammar.styled(style, body, line, depth + 1)?,
            )
        } else {
            grammar.special(start, line, depth, text)?
        };
        let consumed = match step {
            Step::Literal(len) => len,
            Step::Emit(len, node) => {
                if rest.starts_with('\n') {
                    text = text.trim_end_matches(' ');
                }
                if !text.is_empty() {
                    out.push(G::text(text.into()));
                }
                out.push(node);
                plain = start + len;
                len
            }
        };
        // Newline is itself a marker, so the skipped plain run has no line
        // breaks. Count the accepted span once, including nested newlines.
        pos = start + consumed;
        line += source[start..pos].bytes().filter(|&b| b == b'\n').count();
    }
    if plain < source.len() {
        out.push(G::text(source[plain..].into()));
    }
    Ok(out)
}

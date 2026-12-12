//! Pair markers before parsing their contents. Code spans and the complete
//! spans recognized by the grammar's `skip` callback are opaque at this level.
//!
//! The stack contains unmatched openers in source order. Only its top may
//! close, so pairs cannot cross. An asterisk run first closes as many spans
//! as fit, then opens strong pairs before any single emphasis marker. Spaces
//! on the inside prevent asterisks from opening or closing. Tildes always
//! pair two at a time and allow adjacent whitespace.
//!
//! For n bytes and k delimiters, each opener is pushed and popped at most
//! once. Including the ordered map, pairing costs O(n + k log(k + 1)) time
//! and O(k) space per pass, plus the grammar's own work in `skip`.
use super::code_end;
use alloc::{collections::BTreeMap, vec::Vec};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Emphasis,
    Strong,
    Strike,
}
impl Style {
    pub(super) fn width(self) -> usize {
        if self == Self::Emphasis { 1 } else { 2 }
    }
}
pub(super) type Pairs = BTreeMap<usize, (Style, usize)>;

pub(super) fn pairs(source: &str, mut skip: impl FnMut(usize) -> usize) -> Pairs {
    let mut pairs = Pairs::new();
    if !source.contains(['*', '~']) {
        return pairs;
    }
    let mut stack: Vec<(usize, Style)> = Vec::new();
    let mut pos = 0;
    while let Some(offset) = source[pos..].find(['*', '~', '[', '!', '\\', '`']) {
        pos += offset;
        let marker = source.as_bytes()[pos];
        if marker == b'`' {
            pos += 1;
            if let Some(len) = code_end(&source[pos..]) {
                pos += len + 1;
            }
            continue;
        }
        if !matches!(marker, b'*' | b'~') {
            pos += skip(pos);
            continue;
        }
        let count = source.as_bytes()[pos..]
            .iter()
            .take_while(|&&b| b == marker)
            .count();
        let end = pos + count;
        let strike = marker == b'~';
        // Consume inner closers first. A run can also start a new span,
        // as in *one***two**.
        if pos > 0 && (strike || !source[..pos].ends_with(char::is_whitespace)) {
            while let Some(&(start, style)) = stack.last() {
                if (style == Style::Strike) != strike || end - pos < style.width() {
                    break;
                }
                pairs.insert(start, (style, pos));
                stack.pop();
                pos += style.width();
            }
        }
        if end < source.len() && (strike || !source[end..].starts_with(char::is_whitespace)) {
            while pos < end {
                let style = match (strike, end - pos) {
                    (true, 1) => break,
                    (true, _) => Style::Strike,
                    (false, 1) => Style::Emphasis,
                    _ => Style::Strong,
                };
                stack.push((pos, style));
                pos += style.width();
            }
        }
        pos = end;
    }
    pairs
}

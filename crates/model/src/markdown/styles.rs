//! Pair markers before parsing their contents. Each document model
//! supplies its own link and escape syntax.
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

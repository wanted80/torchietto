//! Pair markers before parsing their contents. Code spans and the complete
//! spans recognized by the grammar's `skip` callback are opaque at this level.
//!
//! Each style has a stack of unmatched openers. A closer can bypass a
//! mismatched opener, leaving it literal. Closing a span discards every
//! unmatched opener inside it so no two pairs can cross. Asterisks cannot
//! enclose adjacent whitespace. Tildes allow it and pair two at a time.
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

#[derive(Default)]
struct Openers {
    emphasis: Vec<usize>,
    strong: Vec<usize>,
    strike: Vec<usize>,
}

impl Openers {
    fn closes_strong(&self, remaining: usize) -> bool {
        let Some(strong) = self.strong.last() else {
            return false;
        };
        match remaining {
            1 => false,
            // A final double closer can close two nested emphasis spans. A
            // lone inner star, as in `**2*3**`, must stay literal instead.
            2 => self
                .emphasis
                .iter()
                .rev()
                .nth(1)
                .is_none_or(|second| second < strong),
            // Longer runs close the innermost span first in either nesting order.
            _ => self.emphasis.last().is_none_or(|single| single < strong),
        }
    }

    fn close(&mut self, strike: bool, remaining: usize) -> Option<(usize, Style)> {
        let (start, style) = if strike {
            if remaining < 2 {
                return None;
            }
            (self.strike.pop()?, Style::Strike)
        } else if self.closes_strong(remaining) {
            let mut start = self.strong.pop()?;
            if self.emphasis.last() == Some(&(start + 2)) {
                // In `***a** b*` the double closer selects the two rightmost
                // stars of the opener, leaving its first star for emphasis.
                self.emphasis.pop();
                self.emphasis.push(start);
                start += 1;
            }
            (start, Style::Strong)
        } else {
            (self.emphasis.pop()?, Style::Emphasis)
        };
        for stack in [&mut self.emphasis, &mut self.strong, &mut self.strike] {
            while stack.last().is_some_and(|&offset| offset > start) {
                stack.pop();
            }
        }
        Some((start, style))
    }
}

pub(super) fn pairs(source: &str, mut skip: impl FnMut(usize) -> usize) -> Pairs {
    let mut pairs = Pairs::new();
    if !source.contains(['*', '~']) {
        return pairs;
    }
    let mut openers = Openers::default();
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
            while pos < end
                && let Some((start, style)) = openers.close(strike, end - pos)
            {
                pairs.insert(start, (style, pos));
                pos += style.width();
            }
        }
        if end < source.len() && (strike || !source[end..].starts_with(char::is_whitespace)) {
            while end - pos >= 2 {
                if strike {
                    openers.strike.push(pos);
                } else {
                    openers.strong.push(pos);
                }
                pos += 2;
            }
            if !strike && pos < end {
                openers.emphasis.push(pos);
            }
        }
        pos = end;
    }
    pairs
}

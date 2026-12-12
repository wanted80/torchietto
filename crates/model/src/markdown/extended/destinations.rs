//! End positions for inline destinations in a single inline parsing pass.
//!
//! A reverse scan records each `](` candidate in increasing order of the
//! remaining byte length. Lookups must use a suffix of that exact source.
//! A nested label or style body gets its own index. Newlines reset the stack
//! so parentheses on different lines can never match.
//!
//! The stack and index take linear space in the worst case. Finding bounds
//! among k candidates takes O(log(k + 1)) time. Reading a quoted title and
//! validating a URL also cost time proportional to the text examined.
use super::super::{valid_target, valid_target_char, valid_target_scheme};
use super::quoted_title;
use alloc::vec::Vec;

struct Bounds {
    suffix_len: usize,
    balanced_end: Option<usize>,
    title_space: Option<usize>,
    legacy_end: Option<usize>,
}

pub(super) struct Destinations(Vec<Bounds>);

impl Destinations {
    pub(super) fn new(source: &str) -> Self {
        let mut entries = Vec::new();
        if !source.contains("](") {
            return Self(entries);
        }

        // Scan backwards so all candidates, including incomplete ones, share the
        // work of finding a closing parenthesis and optional top-level title.
        let mut closers = Vec::new();
        let mut space = None;
        let mut after_spaces = None;
        let mut raw_end = None;
        let mut valid_chars = true;
        let mut first_delimiter = None;
        for (i, ch) in source.char_indices().rev() {
            match ch {
                '\n' => {
                    closers.clear();
                    space = None;
                    raw_end = None;
                }
                ')' => {
                    // Matching '(' restores the whitespace position outside this pair.
                    closers.push((i, space));
                    space = None;
                    raw_end = Some(i);
                    valid_chars = true;
                    first_delimiter = None;
                }
                '(' => {
                    let closer = closers.pop();
                    if source[..i].ends_with(']') {
                        let start = i + 1;
                        let input = &source[start..];
                        let title_space = if input.starts_with([' ', '\t']) {
                            after_spaces
                        } else {
                            space
                        };
                        // The original link grammar accepted a valid URL up to the
                        // first ')' even when its parentheses were unbalanced.
                        let legacy_end = raw_end.filter(|&end| {
                            end > start
                                && valid_chars
                                && !input.starts_with("//")
                                && valid_target_scheme(
                                    &source[start..end],
                                    first_delimiter.map(|pos| pos - start),
                                )
                        });
                        entries.push(Bounds {
                            suffix_len: input.len(),
                            balanced_end: closer.map(|(end, _)| end - start),
                            title_space: title_space.map(|pos| pos - start),
                            legacy_end: legacy_end.map(|end| end - start),
                        });
                    }
                    space = closer.and_then(|(_, following_space)| following_space);
                }
                ' ' | '\t' => {
                    // Leading padding is allowed before a URL. Remember the next
                    // separator beyond this run in case it follows the opener.
                    if !source[i + 1..].starts_with([' ', '\t']) {
                        after_spaces = space;
                    }
                    space = Some(i);
                    valid_chars = false;
                }
                ':' | '/' | '#' | '?' => first_delimiter = Some(i),
                _ => valid_chars &= valid_target_char(ch, &source[i..]),
            }
        }
        Self(entries)
    }

    // Every input is a suffix of the source used to construct this index.
    pub(super) fn parse<'a>(
        &self,
        input: &'a str,
        image: bool,
    ) -> Option<(&'a str, Option<&'a str>, &'a str)> {
        let index = self
            .0
            .binary_search_by_key(&input.len(), |b| b.suffix_len)
            .ok()?;
        let bounds = &self.0[index];
        let titled = bounds.title_space.and_then(|pos| {
            let suffix = input[pos..].trim_start_matches([' ', '\t']);
            let (title, after) = quoted_title(suffix)?;
            let after = after.trim_start_matches([' ', '\t']).strip_prefix(')')?;
            Some((
                input[..pos].trim_start_matches([' ', '\t']),
                Some(title),
                after,
            ))
        });
        let parsed = titled.or_else(|| {
            let end = bounds.balanced_end?;
            Some((
                input[..end].trim_matches([' ', '\t']),
                None,
                &input[end + 1..],
            ))
        });
        if !image
            && parsed.is_none_or(|(url, _, _)| url.contains(')') && !valid_target(url))
            && let Some(end) = bounds.legacy_end
        {
            return Some((&input[..end], None, &input[end + 1..]));
        }
        parsed
    }
}

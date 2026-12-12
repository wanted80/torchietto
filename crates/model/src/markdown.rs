//! The original Markdown model. See [extended] for the grammar used by the publisher.
pub mod extended;
mod styles;
#[cfg(test)]
#[path = "tests/markdown.rs"]
mod tests;
use crate::SourceError;
use alloc::string::ToString;
use alloc::{format, string::String, vec::Vec};

/// A parsed Markdown document in source order.
#[derive(Debug)]
pub struct Document {
    /// Top-level blocks in reading order.
    pub blocks: Vec<Block>,
}
/// A top-level Markdown element.
#[derive(Debug)]
pub enum Block {
    /// A paragraph of inline content.
    Paragraph(Vec<Inline>),
    /// A heading with its source level and inline text.
    Heading(u8, Vec<Inline>),
    /// A flat list with an ordered flag and inline content for each item.
    List(bool, Vec<Vec<Inline>>),
    /// A fenced block with its language label and literal code.
    Code(String, String),
    /// A thematic break.
    Break,
}
/// An inline element within a paragraph, heading or list item.
#[derive(Debug)]
pub enum Inline {
    /// Literal author text.
    Text(String),
    /// Literal text enclosed in backticks.
    Code(String),
    /// Emphasized inline content.
    Emphasis(Vec<Inline>),
    /// Strongly emphasized inline content.
    Strong(Vec<Inline>),
    /// Struck-through inline content.
    Strike(Vec<Inline>),
    /// A hyperlink with its location for validation diagnostics.
    Link {
        /// Visible inline text of the link.
        label: Vec<Inline>,
        /// Destination as written in the document.
        target: String,
        /// One-based source line containing the link.
        line: usize,
    },
}

fn plain_text(nodes: &[Inline]) -> String {
    fn append(nodes: &[Inline], out: &mut String) {
        for node in nodes {
            match node {
                Inline::Text(s) | Inline::Code(s) => out.push_str(s),
                Inline::Emphasis(v)
                | Inline::Strong(v)
                | Inline::Strike(v)
                | Inline::Link { label: v, .. } => append(v, out),
            }
        }
    }
    let mut text = String::new();
    append(nodes, &mut text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_source(source: &str) -> Result<String, SourceError> {
    if source.trim().is_empty() {
        return Err(SourceError {
            line: None,
            detail: "Markdown must contain text".into(),
        });
    }
    Ok(source.replace("\r\n", "\n").replace(
        ['\r', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'],
        "\n",
    ))
}

fn fence(s: &str) -> Option<&str> {
    s.strip_prefix("```")
        .map(|s| s.trim_end_matches([' ', '\t']))
        .filter(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
}
fn heading(s: &str) -> Option<(u8, &str)> {
    let n = s.bytes().take_while(|b| *b == b'#').count();
    ((1..=3).contains(&n) && s[n..].starts_with([' ', '\t']))
        .then(|| (n as u8, s[n..].trim_start_matches([' ', '\t'])))
}
fn advance_heading(previous: &mut u8, level: u8, line: usize) -> Result<(), SourceError> {
    if level > *previous + 1 {
        return Err(SourceError::at(
            line,
            format!("heading skips level {}", *previous + 1),
        ));
    }
    *previous = level;
    Ok(())
}
fn rule(s: &str) -> bool {
    let s = s.trim_end_matches([' ', '\t']);
    s.len() >= 3 && (s.bytes().all(|b| b == b'-') || s.bytes().all(|b| b == b'*'))
}
fn marker(s: &str) -> Option<(bool, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    let (ordered, tail) = if n > 0 {
        (true, s[n..].strip_prefix('.')?)
    } else {
        (false, s.strip_prefix(['*', '-'])?)
    };
    tail.starts_with([' ', '\t'])
        .then(|| (ordered, tail.trim_start_matches([' ', '\t'])))
}
impl Document {
    /// Parse the supported Markdown grammar and report malformed structure with source lines.
    pub fn parse(source: &str) -> Result<Self, String> {
        Self::parse_after(source, 0)
    }
    /// Parse a body following a header and retain line numbers in the complete source file.
    pub fn parse_after(source: &str, header_lines: usize) -> Result<Self, String> {
        Self::parse_detailed(source, header_lines).map_err(|error| error.to_string())
    }

    /// Parse a body and retain a structured error relative to the complete file.
    pub fn parse_detailed(source: &str, header_lines: usize) -> Result<Self, SourceError> {
        let source = normalize_source(source)?;
        let lines: Vec<_> = source.split('\n').collect();
        let (mut i, mut previous) = (0, 0);
        let mut blocks = Vec::new();
        while i < lines.len() {
            let s = lines[i];
            let start = i;
            i += 1;
            let block = if s.is_empty() {
                continue;
            } else if let Some(lang) = fence(s) {
                let end = lines[i..]
                    .iter()
                    .position(|l| fence(l) == Some(""))
                    .ok_or_else(|| {
                        SourceError::at(header_lines + start + 1, "unclosed code fence")
                    })?
                    + i;
                let code = lines[i..end].join("\n");
                i = end + 1;
                Block::Code(lang.into(), code)
            } else if rule(s) {
                Block::Break
            } else if let Some((level, title)) = heading(s) {
                advance_heading(&mut previous, level, header_lines + i)?;
                Block::Heading(level, inlines(title, header_lines + i, 0)?)
            } else if let Some((ordered, text)) = marker(s) {
                let mut items = alloc::vec![inlines(text, header_lines + i, 0)?];
                while let Some((kind, txt)) = lines.get(i).and_then(|l| marker(l)) {
                    if kind != ordered {
                        break;
                    }
                    i += 1;
                    items.push(inlines(txt, header_lines + i, 0)?)
                }
                Block::List(ordered, items)
            } else {
                while let Some(&next) = lines.get(i) {
                    if next.is_empty()
                        || rule(next)
                        || heading(next).is_some()
                        || marker(next).is_some()
                        || fence(next).is_some()
                    {
                        break;
                    }
                    i += 1
                }
                Block::Paragraph(inlines(
                    &lines[start..i].join("\n"),
                    header_lines + start + 1,
                    0,
                )?)
            };
            blocks.push(block);
        }
        Ok(Self { blocks })
    }
    /// Take a leading level-one heading as the document title, promoting its subheadings.
    pub fn take_title(&mut self) -> Option<String> {
        let Block::Heading(1, text) = self.blocks.first()? else {
            return None;
        };
        let title = plain_text(text);
        self.blocks.remove(0);
        for block in &mut self.blocks {
            if let Block::Heading(level, _) = block {
                *level = level.saturating_sub(1).max(1);
            }
        }
        Some(title)
    }
    /// Read the first paragraph as plain text, collapsing Markdown whitespace.
    pub fn first_paragraph(&self) -> Option<String> {
        self.blocks.iter().find_map(|block| match block {
            Block::Paragraph(text) => Some(plain_text(text)),
            _ => None,
        })
    }
    /// Count blocks, list items and inline nodes, including nested content.
    pub fn node_count(&self) -> usize {
        fn count(ns: &[Inline]) -> usize {
            ns.iter()
                .map(|n| {
                    1 + match n {
                        Inline::Emphasis(v)
                        | Inline::Strike(v)
                        | Inline::Strong(v)
                        | Inline::Link { label: v, .. } => count(v),
                        _ => 0,
                    }
                })
                .sum()
        }
        self.blocks
            .iter()
            .map(|b| {
                1 + match b {
                    Block::Paragraph(v) | Block::Heading(_, v) => count(v),
                    Block::List(_, items) => items.iter().map(|v| 1 + count(v)).sum(),
                    _ => 0,
                }
            })
            .sum()
    }
    /// Collect link destinations and their one-based source lines in document order.
    pub fn links(&self) -> Vec<(&str, usize)> {
        fn visit<'a>(nodes: &'a [Inline], out: &mut Vec<(&'a str, usize)>) {
            for n in nodes {
                match n {
                    Inline::Link {
                        label,
                        target,
                        line,
                    } => {
                        out.push((target, *line));
                        visit(label, out)
                    }
                    Inline::Emphasis(v) | Inline::Strong(v) | Inline::Strike(v) => visit(v, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for b in &self.blocks {
            match b {
                Block::Paragraph(v) | Block::Heading(_, v) => visit(v, &mut out),
                Block::List(_, items) => {
                    for v in items {
                        visit(v, &mut out)
                    }
                }
                _ => {}
            }
        }
        out
    }
}
fn valid_target(t: &str) -> bool {
    !t.is_empty()
        && !t.starts_with("//")
        && t.char_indices()
            .all(|(i, ch)| valid_target_char(ch, &t[i..]))
        && valid_target_scheme(t, t.find([':', '/', '#', '?']))
}

fn valid_target_char(ch: char, tail: &str) -> bool {
    !ch.is_control()
        && !ch.is_whitespace()
        && !"<>\"\\{}|".contains(ch)
        && (ch != '%'
            || tail
                .as_bytes()
                .get(1..3)
                .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit)))
}

fn valid_target_scheme(t: &str, first_delimiter: Option<usize>) -> bool {
    if let Some(i) = first_delimiter
        && t.as_bytes()[i] == b':'
    {
        let (scheme, rest) = (&t[..i], &t[i + 1..]);
        return (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            && rest
                .strip_prefix("//")
                .and_then(|s| s.split(['/', '?', '#']).next())
                .and_then(|s| crate::authority(s.rsplit('@').next()?, 443))
                .is_some();
    }
    true
}
fn code_end(tail: &str) -> Option<usize> {
    tail.find(['`', '\n'])
        .filter(|&n| n > 0 && tail.as_bytes()[n] == b'`')
}
fn label_end(tail: &str) -> Option<usize> {
    let mut pos = 0;
    while let Some(n) = tail[pos..].find([']', '`', '\n']) {
        pos += n;
        match tail.as_bytes()[pos] {
            b']' => return Some(pos),
            b'\n' => return None,
            _ => {
                pos += 1;
                if let Some(end) = code_end(&tail[pos..]) {
                    pos += end + 1
                }
            }
        }
    }
    None
}
fn link_bounds(tail: &str) -> Option<(&str, &str)> {
    let n = label_end(tail)?;
    let target = tail[n..].strip_prefix("](")?;
    let (target, _) = legacy_link_target(target)?;
    Some((&tail[..n], target))
}
fn legacy_link_target(input: &str) -> Option<(&str, &str)> {
    let end = input.find([')', '\n'])?;
    (end > 0 && input.as_bytes()[end] == b')').then(|| (&input[..end], &input[end + 1..]))
}
fn style_pairs(source: &str) -> styles::Pairs {
    let mut skip_until = 0;
    styles::pairs(source, |pos| {
        if source.as_bytes()[pos] == b'[' && pos >= skip_until && !source[..pos].ends_with('!') {
            let tail = &source[pos + 1..];
            if let Some((label, target)) = link_bounds(tail) {
                return label.len() + target.len() + 4;
            }
            skip_until = pos + 1 + tail.find([']', '\n']).unwrap_or(tail.len());
        }
        1
    })
}
fn inlines(s: &str, mut line: usize, depth: usize) -> Result<Vec<Inline>, SourceError> {
    if depth > 16 {
        return Err(SourceError::at(line, "inline nesting exceeds 16 levels"));
    }
    let mut out = Vec::new();
    let styles = style_pairs(s);
    let mut skip_brackets_until = 0;
    let (mut plain, mut pos) = (0, 0);
    while let Some(off) = s[pos..].find(['`', '[', '*', '~']) {
        let i = pos + off;
        line += s[pos..i].bytes().filter(|b| *b == b'\n').count();
        let rest = &s[i..];
        let mut matched = None;
        if let Some(tail) = rest.strip_prefix('`')
            && let Some(n) = code_end(tail)
        {
            matched = Some((n + 2, Inline::Code(tail[..n].into())))
        } else if let Some(tail) = rest.strip_prefix('[')
            && i >= skip_brackets_until
            && !s[..i].ends_with('!')
        {
            let Some((label, target)) = link_bounds(tail) else {
                skip_brackets_until = i + 1 + tail.find([']', '\n']).unwrap_or(tail.len());
                pos = i + 1;
                continue;
            };
            if label.trim().is_empty() || !valid_target(target) {
                return Err(SourceError::at(
                    line,
                    format!("invalid Markdown link '{target}'"),
                ));
            }
            matched = Some((
                label.len() + target.len() + 4,
                Inline::Link {
                    label: inlines(label, line, depth + 1)?,
                    target: target.into(),
                    line,
                },
            ));
        } else if let Some(&(style, close)) = styles.get(&i) {
            let inner = inlines(&s[i + style.width()..close], line, depth + 1)?;
            let node = match style {
                styles::Style::Strong => Inline::Strong(inner),
                styles::Style::Strike => Inline::Strike(inner),
                styles::Style::Emphasis => Inline::Emphasis(inner),
            };
            matched = Some((close + style.width() - i, node));
        }
        if let Some((len, node)) = matched {
            if plain < i {
                out.push(Inline::Text(s[plain..i].into()))
            }
            out.push(node);
            pos = i + len;
            plain = pos;
            line += s[i..pos].bytes().filter(|b| *b == b'\n').count()
        } else {
            pos = i + 1
        }
    }
    if plain < s.len() {
        out.push(Inline::Text(s[plain..].into()))
    }
    Ok(out)
}

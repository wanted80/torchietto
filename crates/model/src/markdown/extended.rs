//! Markdown with nested blocks, tables, images, and reference definitions.
mod blocks;
mod destinations;
use super::{code_end, normalize_source, valid_target};
use destinations::Destinations;
#[cfg(test)]
#[path = "../tests/markdown_extended.rs"]
mod tests;
use alloc::{collections::BTreeMap, format, string::String, vec::Vec};

const MAX_ATTRIBUTE_BYTES: usize = 5 * 1024 * 1024;

/// A parsed Markdown document in source order.
#[derive(Debug)]
pub struct Document {
    /// Top-level blocks in reading order.
    pub blocks: Vec<Block>,
}
/// A Markdown block, including containers that may hold other blocks.
#[derive(Debug)]
pub enum Block {
    /// A paragraph of inline content.
    Paragraph(Vec<Inline>),
    /// A heading with its source level and inline text.
    Heading(u8, Vec<Inline>),
    /// An ordered or unordered list.
    List(List),
    /// A quotation containing blocks in source order.
    Quote(Vec<Block>),
    /// A pipe table with column headers.
    Table(Table),
    /// A fenced block with its language label and literal code.
    Code(String, String),
    /// A thematic break.
    Break,
}

/// A list that can contain nested blocks and task items.
#[derive(Debug)]
pub struct List {
    /// The first ordinal for an ordered list, or none for an unordered list.
    pub start: Option<u32>,
    /// Whether paragraphs inside items omit their paragraph tags.
    pub tight: bool,
    /// Items in source order.
    pub items: Vec<ListItem>,
}

/// A single list item.
#[derive(Debug)]
pub struct ListItem {
    /// Checked or unchecked for a task item, or none for an ordinary item.
    pub checked: Option<bool>,
    /// Blocks belonging to the item.
    pub blocks: Vec<Block>,
}

/// Column alignment indicated by the table's delimiter row.
#[derive(Clone, Copy, Debug)]
pub enum Alignment {
    /// Follow the surrounding text direction.
    Default,
    /// Align text to the left.
    Left,
    /// Center the content.
    Center,
    /// Align text to the right.
    Right,
}

/// A table with a header row and optional body rows.
#[derive(Debug)]
pub struct Table {
    /// Alignment for each column.
    pub alignments: Vec<Alignment>,
    /// The cells of the header row.
    pub header: Vec<Vec<Inline>>,
    /// Body rows and their populated cells.
    pub rows: Vec<Vec<Vec<Inline>>>,
}

/// A URL accepted by the Markdown link grammar.
#[derive(Debug)]
pub struct LinkTarget(String);

impl LinkTarget {
    /// Validate a local or HTTP(S) link destination.
    pub fn parse(target: &str) -> Option<Self> {
        valid_target(target).then(|| Self(target.into()))
    }

    /// Return the original destination.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A URL accepted by the Markdown image grammar.
#[derive(Debug)]
pub struct ImageSource(String);

impl ImageSource {
    /// Validate a local or HTTP(S) image source with a path or an authority.
    pub fn parse(source: &str) -> Option<Self> {
        (valid_target(source) && !source.starts_with(['?', '#'])).then(|| Self(source.into()))
    }

    /// Return the original image URL.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An inline element within a paragraph, heading or list item.
#[derive(Debug)]
pub enum Inline {
    /// Literal author text.
    Text(String),
    /// Literal text enclosed in backticks.
    Code(String),
    /// An explicit line break within a block.
    HardBreak,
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
        target: LinkTarget,
        /// Optional title shown by the browser.
        title: Option<String>,
        /// One-based source line containing the link.
        line: usize,
    },
    /// An embedded image with plain alternative text.
    Image {
        /// Text describing the image, or empty for a decorative image.
        alt: String,
        /// Image URL as written in the document.
        source: ImageSource,
        /// Optional title shown by the browser.
        title: Option<String>,
        /// One-based source line containing the image.
        line: usize,
    },
}

/// Extract inline text, including image descriptions, and collapse whitespace.
pub fn plain_text(nodes: &[Inline]) -> String {
    fn append(nodes: &[Inline], out: &mut String) {
        for node in nodes {
            match node {
                Inline::Text(s) | Inline::Code(s) | Inline::Image { alt: s, .. } => out.push_str(s),
                Inline::HardBreak => out.push(' '),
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

impl Document {
    /// Parse the supported Markdown grammar and report malformed structure with source lines.
    pub fn parse(source: &str) -> Result<Self, String> {
        Self::parse_after(source, 0)
    }
    /// Parse a body following a header and retain line numbers in the complete source file.
    pub fn parse_after(source: &str, header_lines: usize) -> Result<Self, String> {
        let mut remaining = MAX_ATTRIBUTE_BYTES;
        Self::parse_with_attribute_budget(source, header_lines, &mut remaining)
    }
    /// Parse a body and deduct expanded link and image attributes from a shared byte budget.
    ///
    /// A single document may use up to 5 MiB. The budget counts HTML-escaped bytes
    /// at each use of a destination or title, including content from reference definitions.
    /// On failure the caller's budget is unchanged.
    pub fn parse_with_attribute_budget(
        source: &str,
        header_lines: usize,
        remaining: &mut usize,
    ) -> Result<Self, String> {
        if source.trim().is_empty() {
            return Err("Markdown must contain text".into());
        }
        let source = normalize_source(source);
        let allowance = (*remaining).min(MAX_ATTRIBUTE_BYTES);
        let mut available = allowance;
        let document = blocks::parse(&source, header_lines, &mut available)?;
        *remaining -= allowance - available;
        Ok(document)
    }
    /// Take a leading level-one heading as the document title, promoting its subheadings.
    pub fn take_title(&mut self) -> Option<String> {
        fn promote(blocks: &mut [Block]) {
            for block in blocks {
                match block {
                    Block::Heading(level, _) => *level = level.saturating_sub(1).max(1),
                    Block::Quote(children) => promote(children),
                    Block::List(list) => {
                        for item in &mut list.items {
                            promote(&mut item.blocks);
                        }
                    }
                    _ => {}
                }
            }
        }

        let Block::Heading(1, text) = self.blocks.first()? else {
            return None;
        };
        let title = plain_text(text);
        self.blocks.remove(0);
        promote(&mut self.blocks);
        Some(title)
    }
    /// Read the first nonempty top-level paragraph, falling back to nested prose.
    ///
    /// Collapses Markdown whitespace in the returned plain text.
    pub fn first_paragraph(&self) -> Option<String> {
        fn paragraph(block: &Block) -> Option<String> {
            let Block::Paragraph(nodes) = block else {
                return None;
            };
            let text = plain_text(nodes);
            (!text.is_empty()).then_some(text)
        }

        fn in_source_order(block: &Block) -> Option<String> {
            match block {
                Block::Quote(children) => children.iter().find_map(in_source_order),
                Block::List(list) => list
                    .items
                    .iter()
                    .find_map(|item| item.blocks.iter().find_map(in_source_order)),
                _ => paragraph(block),
            }
        }

        self.blocks
            .iter()
            .find_map(paragraph)
            .or_else(|| self.blocks.iter().find_map(in_source_order))
    }
    /// Count rendered blocks, list items, and inline nodes.
    ///
    /// Tight list paragraphs contribute their inline nodes without a paragraph wrapper.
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
        fn count_block(block: &Block) -> usize {
            1 + match block {
                Block::Paragraph(v) | Block::Heading(_, v) => count(v),
                Block::Quote(children) => children.iter().map(count_block).sum(),
                Block::List(list) => list
                    .items
                    .iter()
                    .map(|item| {
                        1 + item
                            .blocks
                            .iter()
                            .map(|block| match block {
                                Block::Paragraph(v) if list.tight => count(v),
                                _ => count_block(block),
                            })
                            .sum::<usize>()
                    })
                    .sum(),
                Block::Table(table) => {
                    let cells = table.alignments.len() * (1 + table.rows.len());
                    let inlines = table
                        .header
                        .iter()
                        .chain(table.rows.iter().flatten())
                        .map(|cell| count(cell))
                        .sum::<usize>();
                    cells + 1 + table.rows.len() + inlines
                }
                _ => 0,
            }
        }
        self.blocks.iter().map(count_block).sum()
    }
    /// Collect link destinations and their one-based source lines in document order.
    pub fn links(&self) -> Vec<(&str, usize)> {
        self.targets(false)
    }

    /// Collect image sources and their one-based source lines in document order.
    pub fn images(&self) -> Vec<(&str, usize)> {
        self.targets(true)
    }

    fn targets(&self, images: bool) -> Vec<(&str, usize)> {
        fn visit<'a>(nodes: &'a [Inline], images: bool, out: &mut Vec<(&'a str, usize)>) {
            for n in nodes {
                match n {
                    Inline::Link {
                        label,
                        target,
                        line,
                        ..
                    } => {
                        if !images {
                            out.push((target.as_str(), *line));
                        }
                        visit(label, images, out)
                    }
                    Inline::Image { source, line, .. } if images => {
                        out.push((source.as_str(), *line));
                    }
                    Inline::Emphasis(v) | Inline::Strong(v) | Inline::Strike(v) => {
                        visit(v, images, out)
                    }
                    _ => {}
                }
            }
        }
        fn visit_blocks<'a>(blocks: &'a [Block], images: bool, out: &mut Vec<(&'a str, usize)>) {
            for block in blocks {
                match block {
                    Block::Paragraph(v) | Block::Heading(_, v) => visit(v, images, out),
                    Block::Quote(children) => visit_blocks(children, images, out),
                    Block::List(list) => {
                        for item in &list.items {
                            visit_blocks(&item.blocks, images, out);
                        }
                    }
                    Block::Table(table) => {
                        for cell in table.header.iter().chain(table.rows.iter().flatten()) {
                            visit(cell, images, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        visit_blocks(&self.blocks, images, &mut out);
        out
    }
}

#[derive(Clone, Copy)]
struct Reference<'a> {
    target: &'a str,
    title: Option<&'a str>,
}

type References<'a> = BTreeMap<String, Reference<'a>>;

fn reference_key(label: &str) -> Option<String> {
    if label.contains(['[', ']']) {
        return None;
    }
    let key = label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    (!key.is_empty()).then_some(key)
}

fn quoted_title(text: &str) -> Option<(&str, &str)> {
    let &quote = text
        .as_bytes()
        .first()
        .filter(|&&b| matches!(b, b'"' | b'\''))?;
    let mut i = 1;
    while let Some(&byte) = text.as_bytes().get(i) {
        if byte == b'\n' {
            break;
        }
        if byte == quote {
            return Some((&text[1..i], &text[i + 1..]));
        }
        i += if byte == b'\\' && escaped_punctuation(&text[i..]).is_some() {
            2
        } else {
            1
        };
    }
    None
}

fn title_characters(title: &str) -> impl Iterator<Item = char> + '_ {
    let mut chars = title.chars().peekable();
    core::iter::from_fn(move || {
        let ch = chars.next()?;
        Some(if ch == '\\' {
            chars.next_if(char::is_ascii_punctuation).unwrap_or(ch)
        } else {
            ch
        })
    })
}

fn charge_attributes(
    remaining: &mut usize,
    target: &str,
    title: Option<&str>,
    line: usize,
) -> Result<(), String> {
    // Count each occurrence before allocating owned strings. HTML escaping
    // can expand these values further, so include its cost in the budget.
    let cost = target
        .chars()
        .chain(title_characters(title.unwrap_or_default()))
        .fold(0usize, |total, ch| {
            total.saturating_add(match ch {
                '&' => 5,
                '<' | '>' => 4,
                '"' | '\'' => 6,
                _ => ch.len_utf8(),
            })
        });
    *remaining = remaining
        .checked_sub(cost)
        .ok_or_else(|| format!("line {line}: exceeds expanded Markdown link and image budget"))?;
    Ok(())
}

fn definition(text: &str, padding: usize) -> Option<(String, Reference<'_>)> {
    let trimmed = text.trim_start_matches(' ');
    if text.len() - trimmed.len() + padding > 3 {
        return None;
    }
    let (label, destination) = trimmed.strip_prefix('[')?.split_once("]:")?;
    let destination = destination.trim();
    let split = destination
        .find(char::is_whitespace)
        .unwrap_or(destination.len());
    let (target, suffix) = destination.split_at(split);
    if target.is_empty() {
        return None;
    }
    let target = target
        .strip_prefix('<')
        .and_then(|url| url.strip_suffix('>'))
        .unwrap_or(target);
    let title = if suffix.is_empty() {
        None
    } else {
        let (title, after) = quoted_title(suffix.trim_start())?;
        if !after.trim().is_empty() {
            return None;
        }
        Some(title)
    };
    Some((reference_key(label)?, Reference { target, title }))
}

fn escaped_punctuation(tail: &str) -> Option<u8> {
    tail.as_bytes()
        .get(1)
        .copied()
        .filter(u8::is_ascii_punctuation)
}

struct Destination<'a> {
    label: &'a str,
    target: &'a str,
    title: Option<&'a str>,
    // Number of bytes from the opening bracket through the end of the destination.
    len: usize,
}

struct InlineSpans<'a> {
    references: &'a References<'a>,
    destinations: Destinations,
}

impl<'a> InlineSpans<'a> {
    fn new(source: &str, references: &'a References<'a>) -> Self {
        Self {
            references,
            destinations: Destinations::new(source),
        }
    }

    // On failure return the earliest nested opener worth trying independently.
    fn label_end(&self, tail: &'a str, mut skip_images: bool) -> Result<usize, usize> {
        let mut pos = 0;
        let link = skip_images;
        let mut openers = Vec::new();
        let mut first_nested = None;
        while let Some(n) = tail[pos..].find(['[', ']', '`', '\n', '!', '\\']) {
            pos += n;
            match tail.as_bytes()[pos] {
                b']' if openers.is_empty() => return Ok(pos),
                b']' => {
                    if let Some(open) = openers.pop()
                        && link
                        && self
                            .after_label(&tail[open + 1..pos], &tail[pos + 1..], false)
                            .is_some()
                    {
                        // An inner link takes precedence over an enclosing pair of brackets.
                        return Err(open);
                    }
                    pos += 1;
                }
                b'[' => {
                    first_nested.get_or_insert(pos);
                    openers.push(pos);
                    if openers.len() > 16 {
                        break;
                    }
                    pos += 1;
                }
                b'\n' => return Err(first_nested.unwrap_or(pos)),
                b'!' if skip_images && tail[pos..].starts_with("![") => {
                    pos += 2;
                    if let Ok(image) = self.destination(&tail[pos..], true) {
                        pos += image.len - 1;
                    } else {
                        // The next closing bracket belongs to the surrounding label.
                        skip_images = false;
                    }
                }
                b'`' => {
                    pos += 1;
                    if let Some(end) = code_end(&tail[pos..]) {
                        pos += end + 1
                    }
                }
                b'\\' if escaped_punctuation(&tail[pos..]).is_some() => pos += 2,
                _ => pos += 1,
            }
        }
        // Let inline parsing try openers inside a label that never closed.
        Err(first_nested.unwrap_or(tail.len()))
    }

    fn destination(&self, tail: &'a str, image: bool) -> Result<Destination<'a>, usize> {
        let n = self.label_end(tail, !image)?;
        let label = &tail[..n];
        self.after_label(label, &tail[n + 1..], image)
            .ok_or_else(|| label.find('[').unwrap_or(n))
    }

    fn after_label(&self, label: &'a str, suffix: &'a str, image: bool) -> Option<Destination<'a>> {
        let (target, title, after) = if let Some(input) = suffix.strip_prefix('(') {
            let parsed = self.destinations.parse(input, image)?;
            if !image && parsed.0.is_empty() {
                return None;
            }
            parsed
        } else {
            if self.references.is_empty() {
                return None;
            }
            let (key, after) = if let Some(after) = suffix.strip_prefix('[') {
                let end = after.find([']', '[', '\n'])?;
                if after.as_bytes()[end] != b']' {
                    return None;
                }
                let key = if end == 0 { label } else { &after[..end] };
                (key, &after[end + 1..])
            } else {
                (label, suffix)
            };
            let reference = self.references.get(&reference_key(key)?)?;
            (reference.target, reference.title, after)
        };
        Some(Destination {
            label,
            target,
            title,
            len: label.len() + 2 + (suffix.len() - after.len()),
        })
    }

    fn style_end(&self, tail: &'a str, delim: &str) -> Option<usize> {
        let mut pos = 0;
        let mut skip_brackets_until = [0; 2];
        while pos < tail.len() {
            let n = tail[pos..].find([delim.as_bytes()[0] as char, '`', '[', '!', '\\'])?;
            pos += n;
            if tail[pos..].starts_with(delim)
                && pos > 0
                && (delim == "~~" || !tail[..pos].ends_with(char::is_whitespace))
            {
                return Some(pos);
            }
            match tail.as_bytes()[pos] {
                b'`' => {
                    pos += 1;
                    if let Some(n) = code_end(&tail[pos..]) {
                        pos += n + 1
                    }
                }
                b'[' | b'!' if tail[pos..].starts_with('[') || tail[pos..].starts_with("![") => {
                    let image = tail[pos..].starts_with('!');
                    let skip = &mut skip_brackets_until[usize::from(image)];
                    pos += usize::from(image) + 1;
                    if pos >= *skip {
                        match self.destination(&tail[pos..], image) {
                            Ok(span) => pos += span.len - 1,
                            Err(end) => *skip = pos + end,
                        }
                    }
                }
                b'\\' if escaped_punctuation(&tail[pos..]).is_some() => pos += 2,
                _ => pos += 1,
            }
        }
        None
    }
}
fn inlines(
    s: &str,
    mut line: usize,
    depth: usize,
    references: &References<'_>,
    remaining: &mut usize,
) -> Result<Vec<Inline>, String> {
    if depth > 16 {
        return Err(format!("line {line}: inline nesting exceeds 16 levels"));
    }
    let spans = InlineSpans::new(s, references);
    let mut out = Vec::new();
    // Forward parsing skips complete code spans, links and images. After an unsuccessful
    // search the same suffix cannot supply a closer for a later opening marker.
    let mut exhausted_styles = [false; 3];
    let mut skip_brackets_until = [0; 2];
    let (mut plain, mut pos) = (0, 0);
    while let Some(off) = s[pos..].find(['`', '[', '!', '*', '~', '\\', '\n']) {
        let i = pos + off;
        line += s[pos..i].bytes().filter(|b| *b == b'\n').count();
        let rest = &s[i..];
        let mut matched = None;
        if let Some(tail) = rest.strip_prefix('`')
            && let Some(n) = code_end(tail)
        {
            matched = Some((n + 2, Inline::Code(tail[..n].into())))
        } else if rest.starts_with("\\\n") {
            matched = Some((2, Inline::HardBreak));
        } else if rest.starts_with('\n') && s[plain..i].ends_with("  ") {
            matched = Some((1, Inline::HardBreak));
        } else if rest.starts_with('\\')
            && let Some(ch) = escaped_punctuation(rest)
        {
            matched = Some((2, Inline::Text(String::from(char::from(ch)))));
        } else if rest.starts_with("![") || rest.starts_with('[') {
            let image = rest.starts_with('!');
            let open = i + usize::from(image) + 1;
            let skip = &mut skip_brackets_until[usize::from(image)];
            if open < *skip {
                pos = open;
                continue;
            }
            let span = match spans.destination(&s[open..], image) {
                Ok(span) => span,
                Err(end) => {
                    *skip = open + end;
                    pos = open;
                    continue;
                }
            };
            let Destination {
                label,
                target,
                title,
                len,
            } = span;
            charge_attributes(remaining, target, title, line)?;
            let node = if image {
                let Some(source) = ImageSource::parse(target) else {
                    return Err(format!(
                        "line {line}: invalid Markdown image source '{target}'"
                    ));
                };
                Inline::Image {
                    alt: plain_text(&inlines(label, line, depth + 1, references, remaining)?),
                    source,
                    title: title.map(|title| title_characters(title).collect()),
                    line,
                }
            } else {
                let Some(link_target) =
                    LinkTarget::parse(target).filter(|_| !label.trim().is_empty())
                else {
                    return Err(format!("line {line}: invalid Markdown link '{target}'"));
                };
                Inline::Link {
                    label: inlines(label, line, depth + 1, references, remaining)?,
                    target: link_target,
                    title: title.map(|title| title_characters(title).collect()),
                    line,
                }
            };
            matched = Some((len + usize::from(image), node));
        } else {
            for (index, d) in ["**", "~~", "*"].into_iter().enumerate() {
                if !exhausted_styles[index]
                    && let Some(tail) = rest.strip_prefix(d)
                    && (d == "~~" || !tail.starts_with(char::is_whitespace))
                {
                    let Some(n) = spans.style_end(tail, d) else {
                        exhausted_styles[index] = true;
                        continue;
                    };
                    let inner = inlines(&tail[..n], line, depth + 1, references, remaining)?;
                    matched = Some((
                        n + 2 * d.len(),
                        match d {
                            "**" => Inline::Strong(inner),
                            "~~" => Inline::Strike(inner),
                            _ => Inline::Emphasis(inner),
                        },
                    ));
                    break;
                }
            }
        }
        if let Some((len, node)) = matched {
            let mut text = &s[plain..i];
            if matches!(node, Inline::HardBreak) && rest.starts_with('\n') {
                text = text.trim_end_matches(' ');
            }
            if !text.is_empty() {
                out.push(Inline::Text(text.into()))
            }
            out.push(node);
            pos = i + len;
            plain = pos;
            line += s[i..pos].bytes().filter(|b| *b == b'\n').count()
        } else {
            pos = i + 1;
            line += usize::from(rest.starts_with('\n'));
        }
    }
    if plain < s.len() {
        out.push(Inline::Text(s[plain..].into()))
    }
    Ok(out)
}

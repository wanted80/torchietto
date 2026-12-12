//! Read blocks before parsing inline spans. Each iteration consumes at least
//! one original line. A fence takes precedence over all syntax in its body.
//! Rules precede headings, quotes, lists and definitions. A table can start
//! in a paragraph, so test for its header before appending each fallback line.
//! Keep `interrupt` in sync with the constructs that can end a paragraph.
//!
//! Nested lists and quotes retain source line numbers and share heading and
//! reference state. The first definition wins, including for earlier links.
//! The parent advances past a whole group before descending. Nesting is
//! capped at 16, independently of the inline limit.
use super::super::{advance_heading, fence, heading, rule};
use super::{
    Alignment, Block, Document, Inline, List, ListItem, Reference, References, Table, code_end,
    definition, inlines,
};
use crate::SourceError;
use alloc::{format, string::String, vec, vec::Vec};

#[derive(Clone, Copy)]
struct Line<'a> {
    text: &'a str,
    number: usize,
    column: usize,
    // Spaces left over when the enclosing list consumes part of a tab.
    padding: usize,
}

impl<'a> Line<'a> {
    fn with_text(self, text: &'a str) -> Self {
        Self { text, ..self }
    }

    fn blank(self) -> bool {
        self.text.trim_matches([' ', '\t']).is_empty()
    }

    fn unindented(self) -> Option<&'a str> {
        (self.padding == 0).then_some(self.text)
    }

    fn after_prefix(self, text: &'a str) -> Self {
        let consumed = self.text.len() - text.len();
        let column = self
            .text
            .bytes()
            .take(consumed)
            .fold(self.column, next_column);
        Self {
            text,
            column,
            padding: 0,
            ..self
        }
    }

    fn strip_indent(self, indent: usize) -> Option<Self> {
        let end = self.column - self.padding + indent;
        let mut column = self.column;
        let mut text = self.text;
        while column < end {
            let byte @ (b' ' | b'\t') = *text.as_bytes().first()? else {
                return None;
            };
            column = next_column(column, byte);
            text = &text[1..];
        }
        Some(Self {
            text,
            column,
            padding: column - end,
            ..self
        })
    }
}

fn next_column(column: usize, byte: u8) -> usize {
    if byte == b'\t' {
        column + (4 - column % 4)
    } else {
        column + 1
    }
}

fn join_lines(lines: &[Line<'_>]) -> String {
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index != 0 {
            out.push('\n');
        }
        out.extend(core::iter::repeat_n(' ', line.padding));
        out.push_str(line.text);
    }
    out
}

enum SourceBlock<'a> {
    Paragraph(Vec<Line<'a>>),
    Heading(u8, Line<'a>),
    Code(&'a str, String),
    Quote(Vec<Self>),
    List(Option<u32>, bool, Vec<SourceItem<'a>>),
    Table(Vec<Alignment>, Vec<Line<'a>>, Vec<Vec<Line<'a>>>),
    Break,
}

struct SourceItem<'a> {
    checked: Option<bool>,
    blocks: Vec<SourceBlock<'a>>,
}

#[derive(Default)]
struct ParseState<'a> {
    references: References<'a>,
    previous_heading: u8,
}

pub(super) fn parse(
    source: &str,
    header_lines: usize,
    remaining: &mut usize,
) -> Result<Document, SourceError> {
    let lines = source
        .split('\n')
        .enumerate()
        .map(|(index, text)| Line {
            text,
            number: header_lines + index + 1,
            column: 0,
            padding: 0,
        })
        .collect::<Vec<_>>();
    // Collect definitions while reading blocks so forward references work
    // and fenced code stays literal.
    let mut state = ParseState::default();
    let source = read_blocks(&lines, &mut state, 0)?;
    Ok(Document {
        blocks: finish(source, &state.references, remaining)?,
    })
}

fn finish(
    source: Vec<SourceBlock<'_>>,
    references: &References<'_>,
    remaining: &mut usize,
) -> Result<Vec<Block>, SourceError> {
    source
        .into_iter()
        .map(|block| {
            Ok(match block {
                SourceBlock::Paragraph(lines) => {
                    let text = join_lines(&lines);
                    Block::Paragraph(inlines(&text, lines[0].number, 0, references, remaining)?)
                }
                SourceBlock::Heading(level, line) => Block::Heading(
                    level,
                    inlines(line.text, line.number, 0, references, remaining)?,
                ),
                SourceBlock::Code(lang, text) => Block::Code(lang.into(), text),
                SourceBlock::Quote(children) => {
                    Block::Quote(finish(children, references, remaining)?)
                }
                SourceBlock::List(start, tight, items) => {
                    let items = items
                        .into_iter()
                        .map(|item| {
                            Ok(ListItem {
                                checked: item.checked,
                                blocks: finish(item.blocks, references, remaining)?,
                            })
                        })
                        .collect::<Result<_, SourceError>>()?;
                    Block::List(List {
                        start,
                        tight,
                        items,
                    })
                }
                SourceBlock::Table(alignments, header, rows) => {
                    let mut cells = |row: Vec<Line<'_>>| {
                        row.into_iter()
                            .map(|line| inlines(line.text, line.number, 0, references, remaining))
                            .collect::<Result<Vec<Vec<Inline>>, _>>()
                    };
                    Block::Table(Table {
                        alignments,
                        header: cells(header)?,
                        rows: rows.into_iter().map(cells).collect::<Result<_, _>>()?,
                    })
                }
                SourceBlock::Break => Block::Break,
            })
        })
        .collect()
}

fn quote(line: Line<'_>) -> Option<Line<'_>> {
    let text = line.unindented()?.strip_prefix('>')?;
    Some(line.after_prefix(text.trim_prefix([' ', '\t'])))
}

struct Marker<'a> {
    indent: usize,
    content_indent: usize,
    start: Option<u32>,
    body: Line<'a>,
}

fn marker(line: Line<'_>) -> Option<Marker<'_>> {
    let leading = line.after_prefix(line.text.trim_start_matches([' ', '\t']));
    let indent = leading.column - line.column + line.padding;
    let rest = leading.text;
    if indent > 3 || rule(rest) {
        return None;
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (start, tail) = if digits == 0 {
        (None, rest.strip_prefix(['-', '*', '+'])?)
    } else {
        (
            Some(rest[..digits].parse().unwrap_or(1)),
            rest[digits..].strip_prefix(['.', ')'])?,
        )
    };
    if !tail.is_empty() && !tail.starts_with([' ', '\t']) {
        return None;
    }
    let body = leading.after_prefix(tail.trim_start_matches([' ', '\t']));
    Some(Marker {
        indent,
        content_indent: (body.column - line.column + line.padding).max(indent + digits + 2),
        start,
        body,
    })
}

fn task(text: &str) -> (Option<bool>, &str) {
    if matches!(text.get(..3), Some("[ ]" | "[x]" | "[X]")) {
        let after = &text[3..];
        if after.is_empty() || after.starts_with([' ', '\t']) {
            return (
                Some(!text.starts_with("[ ]")),
                after.trim_start_matches([' ', '\t']),
            );
        }
    }
    (None, text)
}

fn interrupt(line: Line<'_>) -> bool {
    line.blank()
        || line
            .unindented()
            .is_some_and(|text| rule(text) || heading(text).is_some() || fence(text).is_some())
        || quote(line).is_some()
        || marker(line).is_some()
        || definition(line.text, line.padding).is_some()
}

fn read_blocks<'a>(
    lines: &[Line<'a>],
    state: &mut ParseState<'a>,
    depth: usize,
) -> Result<Vec<SourceBlock<'a>>, SourceError> {
    if depth > 16
        && let Some(line) = lines.first()
    {
        return Err(SourceError::at(
            line.number,
            "block nesting exceeds 16 levels",
        ));
    }
    let mut cursor = 0;
    let mut blocks = Vec::new();
    while let Some(&line) = lines.get(cursor) {
        if line.blank() {
            cursor += 1;
            continue;
        }
        let unindented = line.unindented();
        let block = if let Some(lang) = unindented.and_then(fence) {
            let end = lines[cursor + 1..]
                .iter()
                .position(|line| line.unindented().and_then(fence) == Some(""))
                .map(|offset| cursor + 1 + offset)
                .ok_or_else(|| SourceError::at(line.number, "unclosed code fence"))?;
            let code = join_lines(&lines[cursor + 1..end]);
            cursor = end + 1;
            SourceBlock::Code(lang, code)
        } else if unindented.is_some_and(rule) {
            cursor += 1;
            SourceBlock::Break
        } else if let Some((level, title)) = unindented.and_then(heading) {
            advance_heading(&mut state.previous_heading, level, line.number)?;
            cursor += 1;
            SourceBlock::Heading(level, line.with_text(title))
        } else if quote(line).is_some() {
            let mut quoted = Vec::new();
            while let Some(contents) = lines.get(cursor).copied().and_then(quote) {
                quoted.push(contents);
                cursor += 1;
            }
            SourceBlock::Quote(read_blocks(&quoted, state, depth + 1)?)
        } else if let Some(first) = marker(line) {
            read_list(lines, &mut cursor, first, state, depth)?
        } else if let Some((label, target)) = definition(line.text, line.padding) {
            let Reference { target: url, .. } = target;
            if !super::valid_target(url) {
                return Err(SourceError::at(
                    line.number,
                    format!("invalid Markdown reference target '{url}'"),
                ));
            }
            state.references.entry(label).or_insert(target);
            cursor += 1;
            continue;
        } else {
            let start = cursor;
            loop {
                let end = cursor;
                if let Some(table) = read_table(lines, &mut cursor)? {
                    if start < end {
                        blocks.push(SourceBlock::Paragraph(lines[start..end].to_vec()));
                    }
                    break table;
                }
                cursor += 1;
                if lines.get(cursor).is_none_or(|&next| interrupt(next)) {
                    break SourceBlock::Paragraph(lines[start..cursor].to_vec());
                }
            }
        };
        blocks.push(block);
    }
    Ok(blocks)
}

fn read_list<'a>(
    lines: &[Line<'a>],
    cursor: &mut usize,
    first: Marker<'a>,
    state: &mut ParseState<'a>,
    depth: usize,
) -> Result<SourceBlock<'a>, SourceError> {
    let sibling = |line: &Line<'a>| {
        marker(*line)
            .filter(|m| m.indent == first.indent && m.start.is_some() == first.start.is_some())
    };
    let mut items = Vec::new();
    let mut tight = true;
    while let Some(mark) = lines.get(*cursor).and_then(sibling) {
        let (checked, text) = task(mark.body.text);
        let mut item = vec![mark.body.after_prefix(text)];
        *cursor += 1;
        let mut blank = false;
        while let Some(&line) = lines.get(*cursor) {
            if line.blank() {
                item.push(line);
                blank = true;
            } else if let Some(contents) = line.strip_indent(mark.content_indent) {
                tight &= !blank;
                item.push(contents);
                blank = false;
            } else {
                break;
            }
            *cursor += 1;
        }
        tight &= !(blank && lines.get(*cursor).and_then(sibling).is_some());
        items.push(SourceItem {
            checked,
            blocks: read_blocks(&item, state, depth + 1)?,
        });
    }
    Ok(SourceBlock::List(first.start, tight, items))
}

struct TableRow<'a> {
    cells: Vec<Line<'a>>,
    has_pipe: bool,
}

fn table_row(line: Line<'_>) -> TableRow<'_> {
    let text = line.text.trim();
    let mut has_pipe = text.starts_with('|');
    let text = text.trim_prefix('|');
    let (mut start, mut cursor) = (0, 0);
    let mut cells = Vec::new();
    while let Some(offset) = text[cursor..].find(['|', '`', '\\']) {
        cursor += offset;
        match text.as_bytes()[cursor] {
            b'|' => {
                has_pipe = true;
                cells.push(line.with_text(text[start..cursor].trim()));
                start = cursor + 1;
            }
            b'`' => {
                if let Some(end) = code_end(&text[cursor + 1..]) {
                    cursor += end + 1;
                }
            }
            _ if text
                .as_bytes()
                .get(cursor + 1)
                .is_some_and(u8::is_ascii_punctuation) =>
            {
                cursor += 1;
            }
            _ => {}
        }
        cursor += 1;
    }
    if start < text.len() || cells.is_empty() {
        cells.push(line.with_text(text[start..].trim()));
    }
    TableRow { cells, has_pipe }
}

fn alignment(text: &str) -> Option<Alignment> {
    let left = text.starts_with(':');
    let right = text.ends_with(':');
    let marks = text.trim_matches(':');
    if marks.is_empty()
        || !marks.bytes().all(|b| b == b'-')
        || marks.len() + usize::from(left) + usize::from(right) != text.len()
    {
        return None;
    }
    Some(match (left, right) {
        (true, true) => Alignment::Center,
        (true, false) => Alignment::Left,
        (false, true) => Alignment::Right,
        (false, false) => Alignment::Default,
    })
}

fn read_table<'a>(
    lines: &[Line<'a>],
    cursor: &mut usize,
) -> Result<Option<SourceBlock<'a>>, SourceError> {
    let head = lines[*cursor];
    let Some(&separator) = lines.get(*cursor + 1) else {
        return Ok(None);
    };
    if !head.text.contains('|') || !separator.text.contains('-') {
        return Ok(None);
    }
    let head = table_row(head);
    if !head.has_pipe {
        return Ok(None);
    }
    let Some(alignments) = table_row(separator)
        .cells
        .iter()
        .map(|cell| alignment(cell.text))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    if head.cells.len() != alignments.len() {
        return Ok(None);
    }
    *cursor += 2;
    let mut rows = Vec::new();
    while let Some(&line) = lines
        .get(*cursor)
        .filter(|&&line| line.text.contains('|') && !interrupt(line))
    {
        let row = table_row(line);
        if !row.has_pipe {
            break;
        }
        if row.cells.len() > alignments.len() {
            return Err(SourceError::at(
                line.number,
                format!(
                    "table row has {} cells, expected at most {}",
                    row.cells.len(),
                    alignments.len()
                ),
            ));
        }
        rows.push(row.cells);
        *cursor += 1;
    }
    Ok(Some(SourceBlock::Table(alignments, head.cells, rows)))
}

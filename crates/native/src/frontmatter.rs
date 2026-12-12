//! Decode site settings and Markdown front matter from TOML with source positions.
type Result<T> = std::result::Result<T, String>;
use std::collections::BTreeMap;
use toml::de::{DeTable, DeValue};
use torchietto_model::ContentKind;

pub(crate) const MAX_HEADER: usize = 16_384;
pub(crate) struct Header<'a> {
    toml: &'a str,
    pub(crate) body: &'a str,
    pub(crate) lines: usize,
}

pub(crate) fn split(source: &str) -> Result<Option<Header<'_>>> {
    let mut lines = source.split_inclusive('\n');
    let delimiter = |line: &str| line.trim_end_matches(['\n', '\r', ' ', '\t']) == "+++";
    let Some(open) = lines.next().filter(|line| delimiter(line)) else {
        return Ok(None);
    };
    let mut offset = open.len();
    for (index, line) in lines.enumerate() {
        if offset > MAX_HEADER {
            return Err("line 1: TOML front matter exceeds 16 KiB".into());
        }
        if delimiter(line) {
            return Ok(Some(Header {
                toml: &source[open.len()..offset],
                body: &source[offset + line.len()..],
                lines: index + 2,
            }));
        }
        offset += line.len();
    }
    Err("line 1: expected closing +++ for TOML front matter".into())
}

#[derive(Default)]
pub(crate) struct FieldLines {
    fields: BTreeMap<String, usize>,
    newlines: Vec<usize>,
}

impl FieldLines {
    pub(crate) fn at(&self, byte: usize, detail: impl std::fmt::Display) -> String {
        let line = 1 + self.newlines.partition_point(|&offset| offset < byte);
        format!("line {line}: {detail}")
    }
    pub(crate) fn error(&self, field: &str, detail: String) -> String {
        match self.fields.get(field) {
            Some(line) => format!("line {line}: {detail}"),
            None => detail,
        }
    }
}

fn source_line(input: &str, byte: usize, first: usize) -> usize {
    first
        + input.as_bytes()[..byte]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
}

fn parse_table(input: &str, first: usize) -> Result<DeTable<'_>> {
    DeTable::parse(input)
        .map(|table| table.into_inner())
        .map_err(|e| {
            let line = source_line(input, e.span().map_or(0, |s| s.start), first);
            format!("line {line}: {}", e.message())
        })
}

pub(crate) fn site_config(input: &str) -> Result<(DeTable<'_>, FieldLines)> {
    let table = parse_table(input, 1)?;
    let mut lines = FieldLines {
        newlines: input.match_indices('\n').map(|(i, _)| i).collect(),
        ..FieldLines::default()
    };
    for key in table.keys() {
        let line = source_line(input, key.span().start, 1);
        let name = key.get_ref().as_ref();
        if !crate::catalog::CONFIG_KEYS.contains(&name) {
            return Err(format!("line {line}: unknown field '{name}'"));
        }
        lines.fields.insert(name.to_owned(), line);
    }
    Ok((table, lines))
}

#[derive(Default)]
pub(crate) struct ContentFields {
    pub(crate) title: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) date: Option<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) cover: bool,
    pub(crate) alt: Option<String>,
    pub(crate) layout: Option<String>,
    pub(crate) menu_order: Option<usize>,
}

impl Header<'_> {
    pub(crate) fn fields(
        &self,
        kind: ContentKind,
        lines: &mut FieldLines,
    ) -> Result<ContentFields> {
        let line = |byte| source_line(self.toml, byte, 2);
        let table = parse_table(self.toml, 2)?;
        let mut fields = ContentFields::default();
        for (key, value) in table {
            let at = line(key.span().start);
            let name = key.into_inner();
            let value = value.into_inner();
            let string = || {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("line {at}: expected a string for '{name}'"))
            };
            let invalid_type = || format!("line {at}: invalid type for '{name}'");
            match (kind, name.as_ref()) {
                (_, "title") => fields.title = Some(string()?),
                (_, "description") => fields.description = Some(string()?),
                (_, "layout") => fields.layout = Some(string()?),
                (ContentKind::Article, "alt") => fields.alt = Some(string()?),
                (ContentKind::Article, "date") => {
                    fields.date = Some(match value {
                        DeValue::Datetime(d) if d.time.is_none() => d.to_string(),
                        _ => string()?,
                    });
                }
                (ContentKind::Article, "cover") => {
                    fields.cover = value.as_bool().ok_or_else(invalid_type)?
                }
                (ContentKind::Page, "menu_order") => {
                    let n = value.as_integer().ok_or_else(invalid_type)?;
                    fields.menu_order =
                        Some(usize::from_str_radix(n.as_str(), n.radix()).map_err(|_| {
                            format!("line {at}: menu_order must be a positive integer")
                        })?);
                }
                (ContentKind::Article, "tags") => {
                    let items = value.as_array().ok_or_else(invalid_type)?;
                    if items.len() > crate::catalog::limits::TAGS {
                        return Err(format!("line {at}: at most eight tags per article"));
                    }
                    for item in items {
                        let tag = item.get_ref().as_str().ok_or_else(|| {
                            format!(
                                "line {}: expected a string in tags",
                                line(item.span().start)
                            )
                        })?;
                        fields.tags.push(tag.to_owned());
                    }
                }
                _ => return Err(format!("line {at}: unknown field '{name}'")),
            }
            lines.fields.insert(name.into_owned(), at);
        }
        Ok(fields)
    }
}

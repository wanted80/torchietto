//! Assemble the site catalog, enforcing limits and cross-document invariants.
mod config;
mod discovery;
mod links;
mod metadata;
use crate::{assets::Blob, diagnostic::Diagnostic, frontmatter, fsutil::*};
pub(crate) use config::{CONFIG_KEYS, Config, PROFILE_ICONS};
pub(super) use discovery::{ArticleDate, SourceKind, check_article_slug};
pub(crate) use links::link;
use metadata::Metadata;
pub(crate) use metadata::{ARTICLE_KEYS, Item, PAGE_KEYS};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use torchietto_model::{ContentKind, Route, Slug, Tag, markdown::extended::Document};

/// Shared by discovery, metadata validation, draft defaults and inspection.
pub(crate) mod limits {
    pub(crate) const ARTICLES: usize = 1000;
    pub(crate) const PAGES: usize = 50;
    pub(crate) const MENU_PAGES: usize = 4;
    pub(crate) const TAGS: usize = 8;
    pub(crate) const TITLE: usize = 120;
    pub(crate) const DESCRIPTION: usize = 320;
    pub(crate) const ATTACHMENTS: usize = 128;
    pub(crate) const MARKDOWN_BYTES: usize = 262_144;
}

pub(crate) struct Catalog {
    pub(crate) articles: Vec<Item>,
    pub(crate) pages: Vec<Item>,
    pub(crate) tags: Vec<(Tag, usize)>,
    pub(crate) attachments: BTreeMap<String, Blob>,
}
struct MarkdownBudget {
    bytes: usize,
    nodes: usize,
    attribute_bytes_left: usize,
}
impl Default for MarkdownBudget {
    fn default() -> Self {
        Self {
            bytes: 0,
            nodes: 0,
            attribute_bytes_left: 32 * 1024 * 1024,
        }
    }
}
impl MarkdownBudget {
    fn parse(&mut self, source: &str, data: &str, header_lines: usize) -> Result<Document> {
        if data.len() > limits::MARKDOWN_BYTES {
            return Err(Diagnostic::at(source, "Markdown exceeds 256 KiB"));
        }
        self.bytes += data.len();
        if self.bytes > 33_554_432 {
            return Err(Diagnostic::at(source, "exceeds catalog Markdown budget"));
        }
        let doc = Document::parse_with_attribute_budget(
            data,
            header_lines,
            &mut self.attribute_bytes_left,
        )
        .map_err(|e| Diagnostic::at(source, e))?;
        let count = doc.node_count();
        self.nodes += count;
        if count > 10_000 || self.nodes > 200_000 {
            return Err(Diagnostic::at(source, "exceeds Markdown node budget"));
        }
        Ok(doc)
    }
}
impl Catalog {
    pub(crate) fn load(root: &Path) -> Result<Self> {
        let mut c = Self {
            articles: vec![],
            pages: vec![],
            tags: vec![],
            attachments: BTreeMap::new(),
        };
        let dirs = discovery::discover(root)?;
        let mut budget = MarkdownBudget::default();
        let mut routes = BTreeSet::new();
        let mut orders = BTreeSet::new();
        let mut tags = BTreeMap::<String, (Tag, usize)>::new();
        for discovery::Directory { rel, slug, kind } in dirs {
            let p = path(root, &rel)?;
            let slug = Slug::parse(&slug).map_err(|e| Diagnostic::at(&rel, e))?;
            let content_kind = kind.content_kind();
            let route = Route::item(&slug, content_kind);
            if !routes.insert(route.clone()) {
                return Err(Diagnostic::at(
                    &rel,
                    format_args!("duplicate route {}", route.as_str()),
                ));
            }
            let source_name = kind.filename();
            let files = walk(&p)?;
            if let Some(alias) = files
                .iter()
                .find(|f| f.eq_ignore_ascii_case(source_name) && *f != source_name)
            {
                return Err(Diagnostic::at(
                    format_args!("{rel}/{alias}"),
                    format_args!("use the exact filename '{source_name}'"),
                ));
            }
            if !files.iter().any(|f| f == source_name) {
                return Err(Diagnostic::at(
                    format_args!("{rel}/{source_name}"),
                    "missing required file",
                ));
            }
            let source = format!("{rel}/{source_name}");
            let data = text(
                &path(root, &source)?,
                limits::MARKDOWN_BYTES + frontmatter::MAX_HEADER,
            )?;
            let markdown = data.trim_prefix('\u{feff}');
            let header = frontmatter::split(markdown).map_err(|e| Diagnostic::at(&source, e))?;
            let (body, lines) = header.as_ref().map_or((markdown, 0), |h| (h.body, h.lines));
            let mut doc = budget.parse(&source, body, lines)?;
            let mut field_lines = frontmatter::FieldLines::default();
            let fields = match header {
                Some(h) => h
                    .fields(content_kind, &mut field_lines)
                    .map_err(|e| Diagnostic::at(&source, e))?,
                None => frontmatter::ContentFields::default(),
            };
            let metadata = Metadata::parse(fields, &mut doc, &kind, &p, &files, &field_lines)
                .map_err(|e| Diagnostic::at(&source, e))?;
            if let Some(order) = metadata.order
                && (!orders.insert(order) || orders.len() > limits::MENU_PAGES)
            {
                return Err(Diagnostic::at(
                    &source,
                    field_lines.error(
                        "menu_order",
                        "duplicate menu_order or more than four menu pages".into(),
                    ),
                ));
            }
            for tag in &metadata.tags {
                let key = tag.slug().to_owned();
                let (first, count) = tags.entry(key).or_insert_with(|| (tag.clone(), 0));
                if first != tag {
                    let (first, label) = (first.label(), tag.label());
                    return Err(Diagnostic::at(
                        &source,
                        field_lines.error(
                            "tags",
                            format!("inconsistent tag labels '{first}' and '{label}'"),
                        ),
                    ));
                }
                *count += 1;
            }
            let item = Item {
                slug,
                route,
                title: metadata.title,
                description: metadata.description,
                kind,
                tags: metadata.tags,
                cover: metadata.cover,
                order: metadata.order,
                layout: metadata.layout,
                doc,
                source,
            };
            if files.len() - 1 > limits::ATTACHMENTS {
                return Err(Diagnostic::at(&rel, "too many attachments"));
            }
            for f in files {
                if f == source_name {
                    continue;
                }
                if f.split('/')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("index.html"))
                {
                    return Err(Diagnostic::at(
                        format_args!("{rel}/{f}"),
                        "reserved output name",
                    ));
                }
                let out = format!("{}{f}", item.route.as_str().trim_start_matches('/'));
                c.attachments.insert(out, Blob::file(p.join(f))?);
            }
            match content_kind {
                ContentKind::Article => c.articles.push(item),
                ContentKind::Page => c.pages.push(item),
            }
        }
        c.articles
            .sort_by(|a, b| b.kind.date().cmp(&a.kind.date()).then(a.slug.cmp(&b.slug)));
        c.pages
            .sort_by(|a, b| a.title.cmp(&b.title).then(a.slug.cmp(&b.slug)));
        c.tags = tags.into_values().collect();
        c.tags.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| natural(a.0.label(), b.0.label()))
        });
        Ok(c)
    }
}
#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    let (mut a, mut b) = (a.as_str(), b.as_str());
    while !a.is_empty() && !b.is_empty() {
        if a.as_bytes()[0].is_ascii_digit() && b.as_bytes()[0].is_ascii_digit() {
            let x = a.len() - a.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let y = b.len() - b.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let (l, r) = (
                a[..x].trim_start_matches('0'),
                b[..y].trim_start_matches('0'),
            );
            let cmp = l.len().cmp(&r.len()).then(l.cmp(r));
            if !cmp.is_eq() {
                return cmp;
            }
            a = &a[x..];
            b = &b[y..]
        } else {
            let (l, r) = (a.chars().next(), b.chars().next());
            let cmp = l.cmp(&r);
            if !cmp.is_eq() {
                return cmp;
            }
            a = &a[l.map_or(0, char::len_utf8)..];
            b = &b[r.map_or(0, char::len_utf8)..];
        }
    }
    a.len().cmp(&b.len())
}

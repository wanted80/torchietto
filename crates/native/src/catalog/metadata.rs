//! Resolve metadata from front matter, document text and the source directory.
use super::discovery::{ArticleDate, ContentKind};
use super::limits;
use crate::{frontmatter, fsutil::Result, image::cover_size};
use std::{collections::BTreeSet, path::Path};
use torchietto_model::{Route, Slug, Tag, markdown::extended::Document, required_text, safe_file};

pub(crate) struct TemplatePath(String);
impl TemplatePath {
    fn parse(path: &str) -> std::result::Result<Self, String> {
        if !safe_file(path) || !path.starts_with("templates/") || !path.ends_with(".html") {
            return Err("layout must name an HTML file under templates/".into());
        }
        Ok(Self(path.into()))
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(crate) const ARTICLE_KEYS: &[&str] = &[
    "title",
    "description",
    "date",
    "tags",
    "cover",
    "alt",
    "layout",
];
pub(crate) const PAGE_KEYS: &[&str] = &["title", "description", "menu_order", "layout"];
pub(crate) struct Cover {
    pub(crate) file: String,
    pub(crate) alt: String,
    pub(crate) width: usize,
    pub(crate) height: usize,
}
pub(crate) struct Item {
    pub(crate) slug: Slug,
    pub(crate) route: Route,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) kind: ContentKind,
    pub(crate) tags: Vec<Tag>,
    pub(crate) cover: Option<Cover>,
    pub(crate) order: Option<usize>,
    pub(crate) layout: TemplatePath,
    pub(crate) doc: Document,
    pub(crate) source: String,
}
pub(super) struct Metadata {
    pub(super) title: String,
    pub(super) description: String,
    pub(super) layout: TemplatePath,
    pub(super) tags: Vec<Tag>,
    pub(super) cover: Option<Cover>,
    pub(super) order: Option<usize>,
}
impl Metadata {
    pub(super) fn parse(
        fields: frontmatter::ContentFields,
        doc: &mut Document,
        date: Option<&ArticleDate>,
        dir: &Path,
        files: &[String],
        lines: &frontmatter::FieldLines,
    ) -> Result<Self> {
        let article = date.is_some();
        let title = fields
            .title
            .or_else(|| doc.take_title())
            .ok_or("supply a title in front matter or start with a # heading")?;
        required_text(&title, "title", limits::TITLE).map_err(|e| lines.error("title", e))?;
        let description = match fields.description {
            Some(text) => text,
            None => document_description(doc)?,
        };
        required_text(&description, "description", limits::DESCRIPTION)
            .map_err(|e| lines.error("description", e))?;
        let layout = fields.layout.as_deref().unwrap_or(if article {
            "templates/article.html"
        } else {
            "templates/page.html"
        });
        let layout = TemplatePath::parse(layout).map_err(|e| lines.error("layout", e))?;
        let mut metadata = Self {
            title,
            description,
            layout,
            tags: Vec::new(),
            cover: None,
            order: None,
        };
        if let Some(date) = date {
            let date = date.as_str();
            if fields.date.as_deref().is_some_and(|d| d != date) {
                return Err(lines
                    .error("date", format!("date must match directory date {date}"))
                    .into());
            }
            let mut unique = BTreeSet::new();
            for label in &fields.tags {
                if label.trim() != label || label.chars().count() > 48 {
                    return Err(lines.error("tags", "invalid tag label".into()).into());
                }
                let tag = Tag::parse(label).map_err(|e| lines.error("tags", e))?;
                if !unique.insert(tag.slug().to_owned()) {
                    return Err(lines
                        .error("tags", format!("duplicate tag '{label}'"))
                        .into());
                }
                metadata.tags.push(tag);
            }
            metadata.cover = Self::cover(fields.cover, fields.alt.as_deref(), dir, files, lines)?;
        } else if let Some(n) = fields.menu_order {
            if n == 0 {
                return Err(lines
                    .error("menu_order", "menu_order must be positive".into())
                    .into());
            }
            metadata.order = Some(n)
        }
        Ok(metadata)
    }
    fn cover(
        enabled: bool,
        alt: Option<&str>,
        dir: &Path,
        files: &[String],
        lines: &frontmatter::FieldLines,
    ) -> Result<Option<Cover>> {
        if !enabled {
            if alt.is_some() {
                return Err(lines.error("alt", "alt requires cover=true".into()).into());
            }
            return Ok(None);
        }
        let candidates: Vec<_> = ["cover.jpg", "cover.png", "cover.webp"]
            .into_iter()
            .filter(|name| files.iter().any(|f| f == name))
            .collect();
        let [file] = candidates[..] else {
            return Err(lines
                .error(
                    "cover",
                    "cover=true requires exactly one cover.jpg, cover.png or cover.webp".into(),
                )
                .into());
        };
        let (width, height) = cover_size(&dir.join(file))?;
        let alt = if let Some(text) = alt {
            required_text(text, "alt", 320).map_err(|e| lines.error("alt", e))?
        } else {
            ""
        };
        Ok(Some(Cover {
            file: file.into(),
            alt: alt.into(),
            width,
            height,
        }))
    }
}
fn document_description(doc: &Document) -> Result<String> {
    let mut summary = doc
        .first_paragraph()
        .ok_or("supply a description in front matter or write an opening paragraph")?;
    if let Some((end, _)) = summary.char_indices().nth(limits::DESCRIPTION - 1)
        && summary[end..].chars().nth(1).is_some()
    {
        summary.truncate(end);
        summary.truncate(summary.trim_end().len());
        summary.push('…');
    }
    Ok(summary)
}

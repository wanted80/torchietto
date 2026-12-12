//! Identify source directories independently of parsing individual documents.
use crate::{
    diagnostic::Diagnostic,
    fsutil::{Result, at, entries, path},
};
use std::path::Path;
use torchietto_model::{ContentKind, valid_date};

#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct ArticleDate(String);
impl ArticleDate {
    pub(crate) fn parse(date: String) -> Option<Self> {
        valid_date(&date).then_some(Self(date))
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Debug)]
pub(crate) enum SourceKind {
    Article(ArticleDate),
    Page,
}
impl SourceKind {
    pub(crate) fn content_kind(&self) -> ContentKind {
        match self {
            Self::Article(_) => ContentKind::Article,
            Self::Page => ContentKind::Page,
        }
    }

    pub(crate) fn filename(&self) -> &'static str {
        match self {
            Self::Article(_) => "article.md",
            Self::Page => "page.md",
        }
    }

    pub(crate) fn date(&self) -> Option<&ArticleDate> {
        match self {
            Self::Article(date) => Some(date),
            Self::Page => None,
        }
    }
}

pub(super) struct Directory {
    pub(super) rel: String,
    pub(super) slug: String,
    pub(super) kind: SourceKind,
}

fn subdirectories(root: &Path, rel: &str) -> Result<Vec<String>> {
    let dir = path(root, rel)?;
    // Empty collections disappear on a fresh checkout. Errors below an
    // existing collection still matter, including concurrent removals.
    if matches!(rel, "content" | "content/pages" | "content/articles")
        && !at(&dir, dir.try_exists())?
    {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for (name, directory) in entries(&dir)? {
        if directory {
            names.push(name);
        } else if name.to_ascii_lowercase().ends_with(".md")
            && !name.eq_ignore_ascii_case("README.md")
        {
            return Err(Diagnostic::at(
                format!("{rel}/{name}"),
                "misplaced Markdown source. Use content/pages/<slug>/page.md or content/articles/YYYY/MM/DD/<slug>/article.md",
            ));
        }
    }
    Ok(names)
}

fn articles(root: &Path) -> Result<Vec<Directory>> {
    let mut dirs = Vec::new();
    for y in subdirectories(root, "content/articles")? {
        let year = format!("content/articles/{y}");
        if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Diagnostic::at(year, "invalid year"));
        }
        for m in subdirectories(root, &year)? {
            let month = format!("{year}/{m}");
            if !valid_date(&format!("{y}-{m}-01")) {
                return Err(Diagnostic::at(month, "invalid month"));
            }
            for d in subdirectories(root, &month)? {
                let day = format!("{month}/{d}");
                let Some(date) = ArticleDate::parse(format!("{y}-{m}-{d}")) else {
                    return Err(Diagnostic::at(
                        day,
                        format!("invalid article directory date {y}-{m}-{d}"),
                    ));
                };
                for slug in subdirectories(root, &day)? {
                    dirs.push(Directory {
                        rel: format!("{day}/{slug}"),
                        slug,
                        kind: SourceKind::Article(date.clone()),
                    });
                }
            }
        }
    }
    Ok(dirs)
}

pub(crate) fn check_article_slug(root: &Path, slug: &str) -> Result<()> {
    if let Some(existing) = articles(root)?.into_iter().find(|dir| dir.slug == slug) {
        return Err(Diagnostic::at(
            existing.rel,
            format!("duplicate route /articles/{slug}/"),
        ));
    }
    Ok(())
}

pub(super) fn discover(root: &Path) -> Result<Vec<Directory>> {
    subdirectories(root, "content")?;
    let mut dirs: Vec<_> = subdirectories(root, "content/pages")?
        .into_iter()
        .map(|slug| Directory {
            rel: format!("content/pages/{slug}"),
            slug,
            kind: SourceKind::Page,
        })
        .collect();
    let articles = articles(root)?;
    if dirs.len() > super::limits::PAGES || articles.len() > super::limits::ARTICLES {
        return Err("catalog exceeds page or article limit".into());
    }
    dirs.extend(articles);
    Ok(dirs)
}

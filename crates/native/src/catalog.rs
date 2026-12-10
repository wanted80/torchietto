use crate::{assets::Blob, diagnostic::Diagnostic, frontmatter, fsutil::*, image::cover_size};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use toml::de::{DeTable, DeValue};
use torchietto_model::{
    Route, Slug, Tag, checked_url, markdown::extended::Document, required_text, safe_file,
    valid_date,
};
use torchietto_theme::{Value, record};

pub(crate) const CONFIG_KEYS: &[&str] = &[
    "title",
    "sitename",
    "author",
    "description",
    "url",
    "language",
    "home",
    "profiles",
    "csp",
    "heading_menu",
];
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
pub(crate) struct Config {
    pub(crate) site: Value,
    pub(crate) title: String,
    pub(crate) sitename: String,
    pub(crate) author: String,
    pub(crate) description: String,
    pub(crate) url: String,
    pub(crate) base: String,
    pub(crate) csp: Option<String>,
    pub(crate) profiles: Value,
    pub(crate) heading_menu: Option<&'static str>,
    pub(crate) home_articles: usize,
    pub(crate) home_tags: usize,
}
fn setting<'a, 'i>(table: &'a DeTable<'i>, key: &str) -> Result<&'a DeValue<'i>> {
    table
        .get(key)
        .map(|v| v.get_ref())
        .ok_or_else(|| format!("missing field '{key}'").into())
}

fn string_setting<'a>(table: &'a DeTable<'_>, key: &str) -> Result<&'a str> {
    setting(table, key)?
        .as_str()
        .ok_or_else(|| format!("expected a string for '{key}'").into())
}

fn settings_table<'a, 'i>(value: &'a DeValue<'i>, keys: &[&str]) -> Result<&'a DeTable<'i>> {
    let table = value.as_table().ok_or("expected a table")?;
    for key in table.keys() {
        let name = key.get_ref().as_ref();
        if !keys.contains(&name) {
            return Err(format!("unknown field '{name}'").into());
        }
    }
    Ok(table)
}

impl Config {
    pub(crate) fn load(root: &Path) -> Result<Self> {
        let p = path(root, "site/config.toml")?;
        let source = text(&p, 16_384)?;
        let (values, lines) =
            frontmatter::site_config(&source).map_err(|e| Diagnostic::at(p.display(), e))?;
        Self::parse(&values, &lines).map_err(|e| Diagnostic::at(p.display(), e))
    }
    fn parse(v: &DeTable<'_>, lines: &frontmatter::FieldLines) -> Result<Self> {
        let get = |k| -> Result<String> {
            string_setting(v, k)
                .and_then(|s| required_text(s, k, 4096).map_err(Into::into))
                .map(str::to_owned)
                .map_err(|e| lines.error(k, e.into_message()).into())
        };
        let title = get("title")?;
        let sitename = get("sitename")?;
        let description = get("description")?;
        let author = get("author")?;
        let language = get("language")?;
        let url = get("url")?;
        let base = checked_url(&url)
            .map_err(|e| lines.error("url", e))?
            .1
            .to_owned();
        let mut parts = language.split('-');
        let first = parts.next().unwrap_or("");
        if !(2..=3).contains(&first.len())
            || !first.bytes().all(|b| b.is_ascii_alphabetic())
            || parts.any(|p| {
                !(2..=8).contains(&p.len()) || !p.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            return Err(lines
                .error("language", "invalid language tag".into())
                .into());
        }
        let (home_articles, home_tags) =
            Self::home(v).map_err(|e| lines.error("home", e.into_message()))?;
        let heading_menu = match v.get("heading_menu").map(|v| v.get_ref()) {
            None => None,
            Some(value) => match value.as_str() {
                Some("off") => None,
                Some("left") => Some("left"),
                Some("right") => Some("right"),
                _ => {
                    return Err(lines
                        .error(
                            "heading_menu",
                            "expected 'off', 'left' or 'right' for 'heading_menu'".into(),
                        )
                        .into());
                }
            },
        };
        let profiles = Self::profiles(v).map_err(|e| lines.error("profiles", e.into_message()))?;
        let csp = Self::policy(v).map_err(|e| lines.error("csp", e.into_message()))?;
        let site = record([
            ("title", title.as_str().into()),
            ("sitename", sitename.as_str().into()),
            ("author", author.as_str().into()),
            ("description", description.as_str().into()),
            ("language", language.into()),
            ("url", url.as_str().into()),
        ]);
        Ok(Self {
            site,
            title,
            sitename,
            author,
            description,
            url,
            base,
            csp,
            profiles: profiles.into(),
            heading_menu,
            home_articles,
            home_tags,
        })
    }
    fn home(v: &DeTable<'_>) -> Result<(usize, usize)> {
        let home = settings_table(setting(v, "home")?, &["articles", "tags"])?;
        let count = |key| -> Result<usize> {
            setting(home, key)?
                .as_integer()
                .and_then(|n| usize::from_str_radix(n.as_str(), n.radix()).ok())
                .ok_or_else(|| format!("expected a nonnegative integer for 'home.{key}'").into())
        };
        let home_articles = count("articles")?;
        let home_tags = count("tags")?;
        if home_articles == 0 || home_tags == 0 {
            return Err("home.articles and home.tags must be positive".into());
        }
        Ok((home_articles, home_tags))
    }
    fn profiles(v: &DeTable<'_>) -> Result<Vec<Value>> {
        let mut profiles = Vec::new();
        if let Some(ps) = v.get("profiles") {
            let ps = ps
                .get_ref()
                .as_array()
                .ok_or("expected an array of profiles")?;
            if ps.len() > 32 {
                return Err("too many profile links".into());
            }
            for p in ps {
                let p = settings_table(p.get_ref(), &["label", "url", "icon"])?;
                let url = string_setting(p, "url")?;
                let basic = url
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/');
                checked_url(basic)?;
                if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
                    return Err("invalid profile URL".into());
                }
                let icon = p
                    .get("icon")
                    .map(|v| v.get_ref().as_str().ok_or("expected a string for 'icon'"))
                    .transpose()?;
                if icon.is_some_and(|s| {
                    ![
                        "github",
                        "mastodon",
                        "bluesky",
                        "linkedin",
                        "instagram",
                        "youtube",
                        "x",
                        "/dev/null",
                        "generic",
                    ]
                    .contains(&s)
                }) {
                    return Err("unknown profile icon".into());
                }
                let label = if p.contains_key("label") {
                    Some(required_text(string_setting(p, "label")?, "label", 320)?)
                } else if icon.is_some() {
                    None
                } else {
                    return Err("profile requires label or icon".into());
                };
                profiles.push(link(label, url, "", icon.unwrap_or("")))
            }
        }
        Ok(profiles)
    }
    fn policy(v: &DeTable<'_>) -> Result<Option<String>> {
        let policy = v.get("csp").map(|v| v.get_ref());
        if matches!(policy, Some(DeValue::Boolean(false))) {
            Ok(None)
        } else {
            let dirs = [
                "script-src",
                "style-src",
                "img-src",
                "font-src",
                "connect-src",
            ];
            let policy = policy.map(|p| settings_table(p, &dirs)).transpose()?;
            let mut s = String::from("default-src 'none'; base-uri 'none'; form-action 'none'");
            for d in dirs {
                s.push_str(&format!("; {d} 'self'"));
                if let Some(list) = policy.and_then(|p| p.get(d)) {
                    let l = list
                        .get_ref()
                        .as_array()
                        .ok_or("expected an array of origins")?;
                    if l.len() > 32 {
                        return Err(format!("too many origins for {d}").into());
                    }
                    for origin in l {
                        let value = origin
                            .get_ref()
                            .as_str()
                            .ok_or("expected a string for an origin")?;
                        if !checked_url(value)?.1.is_empty() {
                            return Err(format!("expected HTTPS origin for {d}").into());
                        }
                        s.push(' ');
                        s.push_str(value)
                    }
                }
            }
            Ok(Some(s))
        }
    }
}
pub(crate) fn link(label: Option<&str>, url: &str, active: &str, icon: &str) -> Value {
    let drawing = match icon {
        "github" => {
            "M12 2a10 10 0 0 0-3.2 19.5v-2.8c-2.5.5-3-1.1-3-1.1-.4-1-1-1.3-1-1.3-.8-.6.1-.6.1-.6.9.1 1.4.9 1.4.9.8 1.4 2.1 1 2.6.8.1-.6.3-1 .6-1.2-2-.3-4.2-1-4.2-4.5 0-1 .4-1.8 1-2.5-.1-.3-.4-1.2.1-2.4 0 0 .8-.3 2.5.9a8 8 0 0 1 4.6 0c1.7-1.2 2.5-.9 2.5-.9.5 1.2.2 2.1.1 2.4.6.7 1 1.5 1 2.5 0 3.5-2.2 4.2-4.2 4.5.4.3.6.9.6 1.7v3.6A10 10 0 0 0 12 2Z"
        }
        "mastodon" => {
            "M4 4c3-3 13-3 16 0 2 3 1 10-1 11-3 2-8 2-12 1 0 3 4 3 8 2v3c-6 2-11 0-12-5C2 12 2 7 4 4Zm3 3v7h2v-4c0-2 2-2 2 0v3h2v-3c0-2 2-2 2 0v4h2V7c-2-2-4-1-5 0-1-1-3-2-5 0Z"
        }
        "bluesky" => {
            "M12 10C8 4 2 1 2 5c0 5 1 8 5 8-6 1-3 7 1 6 2-1 3-3 4-5 1 2 2 4 4 5 4 1 7-5 1-6 4 0 5-3 5-8 0-4-6-1-10 5Z"
        }
        "linkedin" => {
            "M3 8h4v13H3Zm2-6a2 2 0 1 0 0 4 2 2 0 0 0 0-4Zm5 6h4v2c2-4 8-3 8 3v8h-4v-7c0-4-4-3-4 0v7h-4Z"
        }
        "instagram" => {
            "M7 2h10a5 5 0 0 1 5 5v10a5 5 0 0 1-5 5H7a5 5 0 0 1-5-5V7a5 5 0 0 1 5-5Zm0 2a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V7a3 3 0 0 0-3-3Zm5 3a5 5 0 1 1 0 10 5 5 0 0 1 0-10Zm0 2a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm6-4a1 1 0 1 0 0 2 1 1 0 0 0 0-2Z"
        }
        "youtube" => "M4 5h16c3 0 3 14 0 14H4C1 19 1 5 4 5Zm6 3v8l7-4Z",
        "x" => "M3 3h5l5 7 6-7h2l-7 8 8 10h-5l-6-8-7 8H2l8-9Zm3 2 12 14h2L8 5Z",
        "/dev/null" => {
            "M2 42h10L26 6H16Z M17.81 43.5h13.22L46.19 4.5H32.97ZM22.19 40.5l12.84-33h6.78l-12.84 33Z"
        }
        "generic" => "M10 4h10v10h-2V7l-9 9-1-1 9-9h-7ZM4 8h4v2H6v10h10v-2h2v4H4Z",
        _ => "",
    };
    record([
        ("label", label.unwrap_or(url).into()),
        ("visible_label", label.unwrap_or_default().into()),
        ("url", url.into()),
        ("active", active.into()),
        ("icon", icon.into()),
        ("icon_path", drawing.into()),
        (
            "icon_view_box",
            if icon == "/dev/null" {
                "1.6 1.5 45 45"
            } else {
                "0 0 24 24"
            }
            .into(),
        ),
    ])
}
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
    pub(crate) date: String,
    pub(crate) tags: Vec<Tag>,
    pub(crate) cover: Option<Cover>,
    pub(crate) order: Option<usize>,
    pub(crate) layout: String,
    pub(crate) doc: Document,
    pub(crate) source: String,
}
struct Metadata {
    title: String,
    description: String,
    layout: String,
    tags: Vec<Tag>,
    cover: Option<Cover>,
    order: Option<usize>,
}
impl Metadata {
    fn parse(
        fields: frontmatter::ContentFields,
        doc: &mut Document,
        date: &str,
        dir: &Path,
        files: &[String],
        lines: &frontmatter::FieldLines,
    ) -> Result<Self> {
        let article = !date.is_empty();
        let title = fields
            .title
            .or_else(|| doc.take_title())
            .ok_or("supply a title in front matter or start with a # heading")?;
        required_text(&title, "title", 120).map_err(|e| lines.error("title", e))?;
        let description = match fields.description {
            Some(text) => text,
            None => document_description(doc)?,
        };
        required_text(&description, "description", 320)
            .map_err(|e| lines.error("description", e))?;
        let layout = fields.layout.as_deref().unwrap_or(if article {
            "templates/article.html"
        } else {
            "templates/page.html"
        });
        if !safe_file(layout) || !layout.starts_with("templates/") || !layout.ends_with(".html") {
            return Err(lines
                .error(
                    "layout",
                    "layout must name an HTML file under templates/".into(),
                )
                .into());
        }
        let mut metadata = Self {
            title,
            description,
            layout: layout.into(),
            tags: Vec::new(),
            cover: None,
            order: None,
        };
        if article {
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
    if let Some((end, _)) = summary.char_indices().nth(319)
        && summary[end..].chars().nth(1).is_some()
    {
        summary.truncate(end);
        summary.truncate(summary.trim_end().len());
        summary.push('…');
    }
    Ok(summary)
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
        if data.len() > 262_144 {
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
        let mut dirs = Vec::new();
        for (n, dir) in entries(&path(root, "content/pages")?)? {
            if dir {
                dirs.push((format!("content/pages/{n}"), n, String::new()))
            }
        }
        let articles = path(root, "content/articles")?;
        for (y, isdir) in entries(&articles)? {
            if !isdir {
                continue;
            }
            if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Diagnostic::at(
                    format_args!("content/articles/{y}"),
                    "invalid year",
                ));
            }
            for (m, isdir) in entries(&articles.join(&y))? {
                if !isdir {
                    continue;
                }
                if !valid_date(&format!("{y}-{m}-01")) {
                    return Err(Diagnostic::at(
                        format_args!("content/articles/{y}/{m}"),
                        "invalid month",
                    ));
                }
                for (d, isdir) in entries(&articles.join(&y).join(&m))? {
                    if !isdir {
                        continue;
                    }
                    let date = format!("{y}-{m}-{d}");
                    if !valid_date(&date) {
                        return Err(format!("invalid article directory date {date}").into());
                    }
                    for (n, isdir) in entries(&articles.join(&y).join(&m).join(&d))? {
                        if isdir {
                            dirs.push((
                                format!("content/articles/{y}/{m}/{d}/{n}"),
                                n,
                                date.clone(),
                            ))
                        }
                    }
                }
            }
        }
        if dirs.iter().filter(|(_, _, d)| d.is_empty()).count() > 50
            || dirs.iter().filter(|(_, _, d)| !d.is_empty()).count() > 1000
        {
            return Err("catalog exceeds page or article limit".into());
        }
        let mut budget = MarkdownBudget::default();
        let mut routes = BTreeSet::new();
        let mut orders = BTreeSet::new();
        let mut tags = BTreeMap::<String, (Tag, usize)>::new();
        for (rel, slug, date) in dirs {
            let p = path(root, &rel)?;
            let slug = Slug::parse(&slug).map_err(|e| Diagnostic::at(&rel, e))?;
            let article = !date.is_empty();
            let route = Route::item(&slug, article);
            if !routes.insert(route.clone()) {
                return Err(Diagnostic::at(
                    &rel,
                    format_args!("duplicate route {}", route.as_str()),
                ));
            }
            let source_name = if article { "article.md" } else { "page.md" };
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
            let data = text(&path(root, &source)?, 262_144 + frontmatter::MAX_HEADER)?;
            let markdown = data.trim_prefix('\u{feff}');
            let header = frontmatter::split(markdown).map_err(|e| Diagnostic::at(&source, e))?;
            let (body, lines) = header.as_ref().map_or((markdown, 0), |h| (h.body, h.lines));
            let mut doc = budget.parse(&source, body, lines)?;
            let mut field_lines = frontmatter::FieldLines::default();
            let fields = match header {
                Some(h) => h
                    .fields(article, &mut field_lines)
                    .map_err(|e| Diagnostic::at(&source, e))?,
                None => frontmatter::ContentFields::default(),
            };
            let metadata = Metadata::parse(fields, &mut doc, &date, &p, &files, &field_lines)
                .map_err(|e| Diagnostic::at(&source, e))?;
            if let Some(order) = metadata.order
                && (!orders.insert(order) || orders.len() > 4)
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
                date,
                tags: metadata.tags,
                cover: metadata.cover,
                order: metadata.order,
                layout: metadata.layout,
                doc,
                source,
            };
            if files.len() - 1 > 128 {
                return Err(Diagnostic::at(&rel, "too many attachments"));
            }
            for f in files {
                if f == source_name {
                    continue;
                }
                if f.split('/').any(|part| {
                    part.starts_with('.')
                        || part.ends_with('~')
                        || part.to_ascii_lowercase().ends_with(".bak")
                        || (part.starts_with('#') && part.ends_with('#'))
                }) {
                    return Err(Diagnostic::at(
                        format_args!("{rel}/{f}"),
                        "hidden files and editor backups cannot be published as attachments",
                    ));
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
            if article {
                c.articles.push(item)
            } else {
                c.pages.push(item)
            }
        }
        c.articles
            .sort_by(|a, b| b.date.cmp(&a.date).then(a.slug.cmp(&b.slug)));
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

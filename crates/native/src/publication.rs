use crate::{
    assets::{Assets, Blob},
    catalog::{Catalog, Config, Item, link},
    diagnostic::Diagnostic,
    fsutil::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    mem::DropGuard,
    path::{Path, PathBuf},
};
use torchietto_model::{
    Tag, decode, encoded_path,
    json::{Json, object},
    normalized_path, safe_file,
};
use torchietto_theme::{Head, Value, extended_markdown, indexed_markdown, record};

/// A checked snapshot. Only `validate` constructs publications.
/// ```compile_fail
/// use torchietto_native::publish;
/// publish(std::path::Path::new("site/config.toml"));
/// ```
pub struct Publication {
    root: PathBuf,
    files: BTreeMap<String, Blob>,
    counts: Json,
    pub(crate) base: String,
}
impl Publication {
    /// Return the validated article, page, tag and asset counts.
    pub fn counts(&self) -> &Json {
        &self.counts
    }
    pub(super) fn into_preview_files(self) -> (String, BTreeMap<String, Blob>) {
        (self.base, self.files)
    }
    /// Count all files that will be written during publication.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}
fn tag_view(tag: &Tag, count: usize, base: &str) -> Value {
    let label = tag.label();
    let unit = if count == 1 { "article" } else { "articles" };
    record([
        ("slug", tag.slug().into()),
        ("label", label.into()),
        (
            "accessible_label",
            format!("{label}, {count} {unit}").into(),
        ),
        ("count", count.into()),
        ("url", format!("{base}{}", tag.route().as_str()).into()),
    ])
}
fn date_label(date: &str) -> String {
    let Some((year, rest)) = date.split_once('-') else {
        return String::new();
    };
    let Some((month, day)) = rest.split_once('-') else {
        return String::new();
    };
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| months.get(n))
        .copied()
        .unwrap_or("");
    format!("{month} {}, {year}", day.trim_start_matches('0'))
}
enum ItemLayout<'a> {
    Detail(Option<&'a str>),
    Featured,
}

fn item_view(
    i: &Item,
    base: &str,
    counts: &BTreeMap<&str, usize>,
    layout: ItemLayout<'_>,
) -> Value {
    let url = format!("{base}{}", i.route.as_str());
    let (document, headings, heading_menu) = match layout {
        ItemLayout::Detail(menu) => {
            let kind = if i.kind.date().is_none() {
                "page"
            } else {
                "article"
            };
            let prefix = format!("{kind}-{}", i.slug.as_str());
            let (document, headings) = indexed_markdown(&i.doc, base, i.route.as_str(), 1, &prefix);
            (
                document,
                if menu.is_some() { headings } else { Vec::new() },
                menu,
            )
        }
        ItemLayout::Featured => (
            extended_markdown(&i.doc, base, i.route.as_str(), 2),
            Vec::new(),
            None,
        ),
    };
    let headings = headings
        .into_iter()
        .map(|h| {
            record([
                ("id", h.id.into()),
                ("label", h.label.into()),
                ("level", usize::from(h.level).into()),
            ])
        })
        .collect::<Vec<_>>();
    let cover = i
        .cover
        .as_ref()
        .map(|c| {
            record([
                ("url", format!("{url}{}", c.file).into()),
                ("alt", c.alt.as_str().into()),
                ("width", c.width.into()),
                ("height", c.height.into()),
            ])
        })
        .unwrap_or_default();
    let tags = i
        .tags
        .iter()
        .map(|s| tag_view(s, counts.get(s.slug()).copied().unwrap_or(0), base))
        .collect::<Vec<_>>();
    record([
        ("title", i.title.as_str().into()),
        ("description", i.description.as_str().into()),
        ("date", i.kind.date().map_or("", |d| d.as_str()).into()),
        (
            "date_label",
            i.kind
                .date()
                .map(|d| date_label(d.as_str()))
                .unwrap_or_default()
                .into(),
        ),
        ("slug", i.slug.as_str().into()),
        ("url", url.into()),
        ("cover", cover),
        ("tags", tags.into()),
        ("document", document.into()),
        ("headings", headings.into()),
        ("heading_menu_side", heading_menu.unwrap_or_default().into()),
    ])
}
struct Page<'a> {
    route: &'a str,
    title: &'a str,
    tag_label: &'a str,
    description: &'a str,
    template: &'a str,
    item: Option<(&'a Item, &'a Value)>,
    articles: Value,
}
struct Site<'a> {
    config: &'a Config,
    assets: &'a Assets,
    pages: Value,
    featured: Value,
    tags: Value,
    archive: Value,
    archive_remaining: usize,
    home_tags: Value,
    home_tags_remaining: usize,
    home_grid_class: &'static str,
    menu: Vec<(&'a str, &'a str)>,
}
impl Site<'_> {
    fn render(&self, p: &Page<'_>) -> Result<Blob> {
        let c = self.config;
        let title = if p.route == "/" {
            c.title.clone()
        } else {
            format!("{} — {}", p.title, c.title)
        };
        let nav = self
            .menu
            .iter()
            .map(|&(label, route)| {
                link(
                    Some(label),
                    &format!("{}{route}", c.url.base()),
                    if route == p.route
                        || (matches!(route, "/articles/" | "/tags/") && p.route.starts_with(route))
                    {
                        "page"
                    } else {
                        ""
                    },
                    "",
                )
            })
            .collect::<Vec<_>>();
        let mut data = record([
            ("site", c.site.clone()),
            ("title", p.title.into()),
            ("tag_label", p.tag_label.into()),
            ("description", p.description.into()),
            ("base_path", c.url.base().into()),
            ("item", p.item.map(|(_, v)| v.clone()).unwrap_or_default()),
            ("featured", self.featured.clone()),
            ("articles", p.articles.clone()),
            ("pages", self.pages.clone()),
            ("archive", self.archive.clone()),
            ("archive_remaining", self.archive_remaining.into()),
            ("tags", self.tags.clone()),
            ("home_tags", self.home_tags.clone()),
            ("home_tags_remaining", self.home_tags_remaining.into()),
            ("home_grid_class", self.home_grid_class.into()),
            ("navigation", nav.into()),
            ("profiles", c.profiles.clone()),
        ]);
        let body = self
            .assets
            .theme
            .render(p.template, &data, &self.assets.urls)?;
        let image = p.item.and_then(|(i, _)| {
            i.cover.as_ref().map(|cv| {
                (
                    format!("{}{}{}", c.url.as_str(), i.route.as_str(), cv.file),
                    cv,
                )
            })
        });
        let canonical = format!("{}{}", c.url.as_str(), p.route);
        let head = Head {
            bundled_theme_script: self.assets.bundled_theme_script,
            title: &title,
            social_title: if p.item.is_some() { p.title } else { &title },
            description: p.description,
            author: &c.author,
            sitename: &c.sitename,
            canonical: &canonical,
            csp: c.csp.as_deref(),
            article: p.item.is_some_and(|(i, _)| i.kind.date().is_some()),
            noindex: p.route == "/404.html",
            image: image.as_ref().map(|(url, cv)| {
                (
                    url.as_str(),
                    cv.alt.as_str(),
                    cv.width,
                    cv.height,
                    match cv.file.as_str() {
                        "cover.png" => "image/png",
                        "cover.webp" => "image/webp",
                        _ => "image/jpeg",
                    },
                )
            }),
        }
        .render(&self.assets.urls);
        let fields = data.fields_mut().ok_or("expected page context object")?;
        fields.insert("body".into(), body.into());
        fields.insert("head".into(), head.into());
        Ok(Blob::Bytes(
            self.assets
                .theme
                .render("layout.html", &data, &self.assets.urls)?
                .as_str()
                .as_bytes()
                .to_vec(),
        ))
    }
}
#[derive(Default)]
struct Outputs {
    files: BTreeMap<String, Blob>,
    bytes: u64,
}
impl Outputs {
    fn insert(&mut self, name: String, data: Blob) -> Result<()> {
        if !safe_file(&name) {
            return Err(format!("nonportable output path: {name}").into());
        }
        let bytes = self.bytes.saturating_add(data.len());
        if bytes > 1_073_741_824 {
            return Err("publication exceeds 1 GiB".into());
        }
        match self.files.entry(name) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                Err(format!("output collision at {}", entry.key()).into())
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                self.bytes = bytes;
                entry.insert(data);
                Ok(())
            }
        }
    }
}
/// Read and validate a site, preparing its publication without writing output.
pub fn validate(root: &Path) -> std::result::Result<Publication, String> {
    validate_site(root).map_err(Diagnostic::into_message)
}

pub(crate) fn validate_site(root: &Path) -> Result<Publication> {
    let root = at(root, root.canonicalize())?;
    let config = Config::load(&root)?;
    let mut catalog = Catalog::load(&root)?;
    let assets = Assets::load(Some(&root), config.url.base())?;
    let asset_count = catalog.attachments.len() + assets.files.len();
    let mut outputs = Outputs::default();
    for (name, data) in std::mem::take(&mut catalog.attachments) {
        outputs.insert(name, data)?;
    }
    let counts = object([
        ("articles", catalog.articles.len().into()),
        ("pages", catalog.pages.len().into()),
        ("tags", catalog.tags.len().into()),
        ("assets", asset_count.into()),
    ]);
    let counts_by_tag = catalog.tags.iter().map(|(s, n)| (s.slug(), *n)).collect();
    let view = |i: &Item| {
        item_view(
            i,
            config.url.base(),
            &counts_by_tag,
            ItemLayout::Detail(config.heading_menu.side()),
        )
    };
    let articles = catalog.articles.iter().map(view).collect::<Vec<_>>();
    let pages = catalog.pages.iter().map(view).collect::<Vec<_>>();
    let tags = catalog
        .tags
        .iter()
        .map(|(s, n)| tag_view(s, *n, config.url.base()))
        .collect::<Vec<_>>();
    let mut menu = vec![
        ("Articles", "/articles/"),
        ("Tags", "/tags/"),
        ("Pages", "/pages/"),
    ];
    let mut extras: Vec<_> = catalog
        .pages
        .iter()
        .filter_map(|p| p.order.map(|o| (o, p)))
        .collect();
    extras.sort_by_key(|(o, _)| *o);
    menu.extend(
        extras
            .into_iter()
            .map(|(_, i)| (i.title.as_str(), i.route.as_str())),
    );
    let mut older_articles = articles.iter().skip(1);
    let archive: Vec<_> = older_articles
        .by_ref()
        .take(config.home_articles)
        .cloned()
        .collect();
    let home_tag_count = tags.len().min(config.home_tags);
    let site = Site {
        config: &config,
        assets: &assets,
        pages: pages.clone().into(),
        featured: catalog
            .articles
            .first()
            .map(|i| item_view(i, config.url.base(), &counts_by_tag, ItemLayout::Featured))
            .unwrap_or_default(),
        home_grid_class: if archive.is_empty() && home_tag_count == 0 {
            "home-grid home-grid-empty"
        } else {
            "home-grid"
        },
        archive: archive.into(),
        archive_remaining: older_articles.len(),
        home_tags: tags[..home_tag_count].to_vec().into(),
        home_tags_remaining: tags.len() - home_tag_count,
        tags: tags.into(),
        menu,
    };
    let all: Value = articles.clone().into();
    let mut add = |p: Page<'_>| -> Result<()> {
        let name = output_name(p.route)?;
        let html = site.render(&p).map_err(|e| {
            Diagnostic::at(p.item.map(|(i, _)| i.source.as_str()).unwrap_or(p.route), e)
        })?;
        outputs.insert(name, html)
    };
    for (route, title, description, template) in [
        (
            "/",
            config.title.as_str(),
            config.description.clone(),
            "templates/home.html",
        ),
        (
            "/404.html",
            "Page not found",
            "The requested page does not exist or may have moved.".into(),
            "templates/404.html",
        ),
        (
            "/articles/",
            "Articles",
            format!("All articles on {}.", config.title),
            "templates/articles.html",
        ),
        (
            "/pages/",
            "Pages",
            format!("All pages on {}.", config.title),
            "templates/pages.html",
        ),
        (
            "/tags/",
            "Tags",
            format!("All tags on {}.", config.title),
            "templates/tags.html",
        ),
    ] {
        add(Page {
            route,
            title,
            tag_label: "",
            description: &description,
            template,
            item: None,
            articles: all.clone(),
        })?
    }
    for (i, v) in catalog
        .articles
        .iter()
        .zip(&articles)
        .chain(catalog.pages.iter().zip(&pages))
    {
        add(Page {
            route: i.route.as_str(),
            title: &i.title,
            tag_label: "",
            description: &i.description,
            template: i.layout.as_str(),
            item: Some((i, v)),
            articles: all.clone(),
        })?
    }
    for (tag, _) in &catalog.tags {
        let label = tag.label();
        let route = tag.route();
        let selected = catalog
            .articles
            .iter()
            .zip(&articles)
            .filter(|(i, _)| i.tags.contains(tag))
            .map(|(_, v)| v.clone())
            .collect::<Vec<_>>();
        add(Page {
            route: route.as_str(),
            title: &format!("Tag: {label}"),
            tag_label: label,
            description: &format!("Articles tagged {label}."),
            template: "templates/tag.html",
            item: None,
            articles: selected.into(),
        })?
    }
    for (name, data) in assets.files {
        outputs.insert(name, data)?;
    }
    outputs.insert(
        "llms.txt".into(),
        Blob::Bytes(llms(&config, &catalog).into_bytes()),
    )?;
    let files = outputs.files;
    let mut targets = BTreeSet::new();
    let mut portable = BTreeMap::new();
    for name in files.keys() {
        for end in name
            .match_indices('/')
            .map(|(i, _)| i)
            .chain(std::iter::once(name.len()))
        {
            let component_path = &name[..end];
            let is_file = end == name.len();
            if let Some((previous, was_file)) = portable.insert(
                crate::unicode_path::comparison_key(component_path),
                (component_path, is_file),
            ) && (previous != component_path || was_file != is_file)
            {
                return Err(format!(
                    "output path collision at '{previous}' and '{component_path}' (from '{name}')"
                )
                .into());
            }
        }
        let url = format!("/{}", encoded_path(name));
        if let Some(dir) = url.strip_suffix("/index.html") {
            targets.insert(format!("{dir}/"));
        }
        targets.insert(url);
    }
    for i in catalog.articles.iter().chain(&catalog.pages) {
        for (kind, references) in [("link", i.doc.links()), ("image", i.doc.images())] {
            for (target, line) in references {
                validate_reference(target, i.route.as_str(), &config, &targets, kind)
                    .map_err(|e| Diagnostic::at_line(&i.source, line, e))?;
            }
        }
    }
    Ok(Publication {
        root,
        files,
        counts,
        base: config.url.base().to_owned(),
    })
}
fn output_name(route: &str) -> Result<String> {
    let mut name = route
        .trim_start_matches('/')
        .split('/')
        .map(decode)
        .collect::<std::result::Result<Vec<_>, _>>()?
        .join("/");
    if route.ends_with('/') {
        name.push_str("index.html")
    }
    Ok(name)
}
fn validate_reference(
    target: &str,
    route: &str,
    c: &Config,
    targets: &BTreeSet<String>,
    kind: &str,
) -> Result<()> {
    let t = target.split(['?', '#']).next().unwrap_or("");
    if t.is_empty() {
        return Ok(());
    }
    let logical = if let Some((scheme, rest)) = torchietto_model::http_url_parts(t) {
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let origin = c.url.origin();
        let site = torchietto_model::authority(origin.trim_start_matches("https://"), 443);
        let host = host.rsplit('@').next().unwrap_or(host);
        let target = torchietto_model::authority(host, 443);
        if !scheme.eq_ignore_ascii_case("https")
            || !site
                .zip(target)
                .is_some_and(|((a, ap), (b, bp))| a.eq_ignore_ascii_case(b) && ap == bp)
        {
            return Ok(());
        }
        let path = if path.is_empty() { "/" } else { path };
        let base = normalized_path(c.url.base())?;
        let base = base.trim_end_matches('/');
        let origin_path = normalized_path(path)?;
        if let Some(raw) = path
            .strip_prefix(c.url.base())
            .filter(|s| s.starts_with('/'))
        {
            normalized_path(raw)?;
        }
        let Some(trimmed) = origin_path
            .strip_prefix(base)
            .filter(|s| s.is_empty() || s.starts_with('/'))
        else {
            return Ok(());
        };
        trimmed.to_owned()
    } else if t.starts_with('/') {
        t.into()
    } else {
        format!("{route}{t}")
    };
    let norm = normalized_path(&logical)?;
    if !targets.contains(&norm)
        || (kind == "image"
            && (norm.ends_with('/')
                || Path::new(&norm)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))))
    {
        return Err(format!("unresolved internal {kind} '{target}' ({norm})").into());
    }
    Ok(())
}
fn llms(c: &Config, cat: &Catalog) -> String {
    fn clean(s: &str) -> String {
        let mut o = String::new();
        for ch in s.split_whitespace().collect::<Vec<_>>().join(" ").chars() {
            if "\\`*_{}[]<>()!|~".contains(ch) {
                o.push('\\')
            }
            o.push(ch)
        }
        o
    }
    let mut out = format!(
        "# {}\n\n> {}\n\nAuthor: {}\n",
        clean(&c.title),
        clean(&c.description),
        clean(&c.author)
    );
    for (k, items) in [("Articles", &cat.articles), ("Pages", &cat.pages)] {
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {k}\n"));
        for i in items {
            out.push_str(&format!(
                "\n- [{}]({}{}): {}",
                clean(&i.title),
                c.url.as_str(),
                i.route.as_str(),
                clean(&i.description)
            ));
            if let Some(date) = i.kind.date() {
                out.push_str(&format!(" (Published: {})", date.as_str()))
            }
        }
        out.push('\n')
    }
    out
}
fn publication_lock(root: &Path) -> Result<File> {
    let lock = path(root, ".torchietto-publish.lock")?;
    let file = at(
        &lock,
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock),
    )?;
    at(&lock, file.lock())?;
    Ok(file)
}
// Callers hold the publication lock through recovery, validation and activation.
fn recover(root: &Path) -> Result<()> {
    let backup = path(root, ".torchietto-previous")?;
    let output = path(root, "public")?;
    if backup.is_dir() && !output.exists() {
        at(&backup, fs::rename(&backup, &output))?
    }
    Ok(())
}
pub(crate) fn build(root: &Path) -> Result<(Publication, Option<String>)> {
    let _lock = publication_lock(root)?;
    recover(root)?;
    let publication = validate_site(root)?;
    let warning = publish_locked(&publication)?;
    Ok((publication, warning))
}
/// Stage a complete validated site, preserving the previous publication on failure.
/// Reject a snapshot whose output differs from the current site.
pub fn publish(p: &Publication) -> std::result::Result<(), String> {
    let _lock = publication_lock(&p.root)?;
    recover(&p.root)?;
    let current = validate_site(&p.root)?;
    if p.files.len() != current.files.len()
        || p.files.iter().any(|(name, blob)| {
            current
                .files
                .get(name)
                .is_none_or(|now| blob.len() != now.len() || blob.digest() != now.digest())
        })
    {
        return Err("site changed since validation".into());
    }
    if let Some(warning) = publish_locked(&current)? {
        eprintln!("{}", warning.escape_debug());
    }
    Ok(())
}
fn publish_locked(p: &Publication) -> Result<Option<String>> {
    stage_publication(p, |stage, output, backup| {
        activate(stage, output, backup, &|a, b| fs::rename(a, b), &|p| {
            fs::remove_dir_all(p)
        })
    })
}
fn stage_publication(
    p: &Publication,
    replace: fn(&Path, &Path, &Path) -> Result<Option<String>>,
) -> Result<Option<String>> {
    let output = path(&p.root, "public")?;
    let backup = path(&p.root, ".torchietto-previous")?;
    let stage = path(&p.root, ".torchietto-stage")?;
    for dir in [&output, &backup, &stage] {
        if dir.exists() && !dir.is_dir() {
            return Err(Diagnostic::at(
                dir.display(),
                "expected publication directory",
            ));
        }
    }
    if backup.exists() {
        // recover restored an orphaned backup while holding the same lock.
        at(&backup, fs::remove_dir_all(&backup))?
    }
    if stage.exists() {
        at(&stage, fs::remove_dir_all(&stage))?
    }
    at(&stage, fs::create_dir(&stage))?;
    let guard = DropGuard::new(&stage, |s| {
        let _ = fs::remove_dir_all(s);
    });
    for (name, source) in &p.files {
        let dst = stage.join(name);
        let dir = dst.parent().ok_or("missing output parent")?;
        at(dir, fs::create_dir_all(dir))?;
        let mut f = at(&dst, File::create_new(&dst))?;
        source.copy(&mut f)?;
    }
    let warning = replace(&stage, &output, &backup)?;
    DropGuard::dismiss(guard);
    Ok(warning)
}
fn activate(
    stage: &Path,
    output: &Path,
    backup: &Path,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    remove_backup: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Option<String>> {
    let previous = output.exists();
    if previous {
        at(output, rename(output, backup))?
    }
    if let Err(e) = rename(stage, output) {
        if previous {
            at(backup, rename(backup, output))?
        }
        return at(stage, Err(e));
    }
    if previous && let Err(e) = remove_backup(backup) {
        return Ok(Some(format!(
            "Published successfully. Could not remove {}: {e}",
            backup.display()
        )));
    }
    Ok(None)
}

#[cfg(test)]
#[path = "tests/publication_snapshot_tests.rs"]
mod snapshot_tests;
#[cfg(test)]
#[path = "tests/publication.rs"]
mod tests;

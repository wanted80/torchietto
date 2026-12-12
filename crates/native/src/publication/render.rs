//! Render the document shell, detail pages and archives into the pending publication.
use super::{
    Outputs,
    views::{ItemLayout, item_view, tag_view},
};
use crate::{
    assets::{Assets, Blob, theme_diagnostic},
    catalog::{Catalog, Config, Item, link},
    fsutil::Result,
};
use torchietto_model::{ContentKind, decode};
use torchietto_theme::{Head, Value, record};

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
            .render_detailed(p.template, &data, &self.assets.urls)
            .map_err(theme_diagnostic)?;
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
            article: p
                .item
                .map_or(ContentKind::Page, |(i, _)| i.kind.content_kind()),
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
                .render_detailed("layout.html", &data, &self.assets.urls)
                .map_err(theme_diagnostic)?
                .as_str()
                .as_bytes()
                .to_vec(),
        ))
    }
}

pub(super) fn pages(
    config: &Config,
    catalog: &Catalog,
    assets: &Assets,
    outputs: &mut Outputs,
) -> Result<()> {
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
        config,
        assets,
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
        let html = site
            .render(&p)
            .map_err(|e| e.with_path(p.item.map(|(i, _)| i.source.as_str()).unwrap_or(p.route)))?;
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
    Ok(())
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
pub(super) fn llms(c: &Config, cat: &Catalog) -> String {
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

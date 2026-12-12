//! Machine-readable contracts for installed authoring tools.
use crate::{
    assets::Assets,
    catalog::{ARTICLE_KEYS, CONFIG_KEYS, Config, PAGE_KEYS, limits},
    fsutil::Result,
};
use std::path::Path;
use toml::de::DeValue;
use torchietto_model::Slug;
use torchietto_model::json::{Json, object, strings};
pub(crate) const SUBJECTS: [&str; 5] = ["capabilities", "config", "content", "theme", "assets"];
pub(crate) fn inspect(
    root: &Path,
    subject: &str,
    effective: bool,
    filter: Option<&str>,
) -> Result<Json> {
    match subject {
        "theme" => Assets::load(effective.then_some(root), "")?.inspect(filter),
        "assets" => {
            let base = if effective {
                Config::load(root)?.url.base().to_owned()
            } else {
                String::new()
            };
            let assets = Assets::load(effective.then_some(root), &base)?;
            Ok(object([
                ("directory", "site/src/".into()),
                ("entries", strings(["main.css", "main.mjs"])),
                (
                    "urls",
                    Json::Object(
                        assets
                            .urls
                            .into_iter()
                            .map(|(key, url)| (key, url.into()))
                            .collect(),
                    ),
                ),
            ]))
        }
        "config" => config(),
        "content" => Ok(content()),
        "capabilities" => Ok(capabilities()),
        _ => Err(format!("unknown inspect subject '{subject}'").into()),
    }
}
fn field(ty: &str, rule: &str) -> Json {
    object([("type", ty.into()), ("constraint", rule.into())])
}

fn setting_output(value: DeValue<'_>) -> Result<Json> {
    match value {
        DeValue::String(text) => Ok(text.into_owned().into()),
        DeValue::Boolean(flag) => Ok(flag.into()),
        DeValue::Integer(n) => usize::from_str_radix(n.as_str(), n.radix())
            .map(Json::from)
            .map_err(|_| "expected a nonnegative site setting".into()),
        DeValue::Array(items) => items
            .into_iter()
            .map(|v| setting_output(v.into_inner()))
            .collect::<Result<Vec<_>>>()
            .map(Json::from),
        DeValue::Table(entries) => entries
            .into_iter()
            .map(|(key, value)| {
                Ok((
                    key.into_inner().into_owned(),
                    setting_output(value.into_inner())?,
                ))
            })
            .collect::<Result<_>>()
            .map(Json::Object),
        _ => Err("unsupported site setting type".into()),
    }
}

fn config() -> Result<Json> {
    let starter = include_str!("../resources/starter/site/config.toml");
    Ok(object([
        ("file", "site/config.toml".into()),
        (
            "profile_icons",
            strings(crate::catalog::PROFILE_ICONS.iter().copied()),
        ),
        ("syntax", "TOML, UTF-8".into()),
        ("required", strings(CONFIG_KEYS[..7].iter().copied())),
        (
            "fields",
            object([
                (
                    "title",
                    field("string", "Homepage title; trimmed and nonempty."),
                ),
                ("sitename", field("string", "Shared site name.")),
                ("description", field("string", "Site description.")),
                ("author", field("string", "Author name.")),
                (
                    "language",
                    field(
                        "string",
                        "Two or three ASCII letters, optionally followed by hyphenated subtags.",
                    ),
                ),
                (
                    "url",
                    field(
                        "string",
                        "Absolute HTTPS URL, optional deployment path, no trailing slash, credentials, query or fragment.",
                    ),
                ),
                (
                    "home",
                    object([
                        ("type", "object".into()),
                        ("required", strings(["articles", "tags"])),
                    ]),
                ),
                (
                    "home.articles",
                    field("integer", "Positive number of secondary homepage articles."),
                ),
                (
                    "home.tags",
                    field("integer", "Positive number of homepage tags."),
                ),
                (
                    "heading_menu",
                    field(
                        "string",
                        "Page and article heading navigation: off (default), left or right. The side applies on wide screens.",
                    ),
                ),
                (
                    "profiles",
                    field(
                        "list<object>",
                        "Up to 32 ordered HTTPS links with a url and a label, an icon, or both.",
                    ),
                ),
                (
                    "csp",
                    field(
                        "object|false",
                        "Omit for restrictive defaults. Add up to 32 HTTPS origins per script-src, style-src, img-src, font-src or connect-src. Use false for a host-managed policy.",
                    ),
                ),
            ]),
        ),
        (
            "starter_values",
            setting_output(DeValue::Table(crate::frontmatter::site_config(starter)?.0))?,
        ),
    ]))
}
fn content() -> Json {
    fn item(kind: &str, directory: &str, route: &str, keys: &[&str], create: &str) -> Json {
        object([
            ("source", format!("{kind}.md").into()),
            ("metadata", "TOML front matter".into()),
            ("directory", directory.into()),
            ("route", route.into()),
            ("required", strings([])),
            ("optional", strings(keys.iter().copied())),
            ("create", create.into()),
        ])
    }
    let article = item(
        "article",
        "content/articles/YYYY/MM/DD/<slug>/",
        "/articles/<slug>/",
        ARTICLE_KEYS,
        "new article <slug> [--date=YYYY-MM-DD] [--json]",
    );
    let page = item(
        "page",
        "content/pages/<slug>/",
        "/<slug>/",
        PAGE_KEYS,
        "new page <slug> [--json]",
    );
    let slug = object([
        ("pattern", "^[a-z0-9]+(?:-[a-z0-9]+)*$".into()),
        ("max_length", Slug::MAX_LENGTH.into()),
        ("reserved", strings(Slug::reserved())),
    ]);
    let limits = object([
        ("articles", limits::ARTICLES.into()),
        ("pages", limits::PAGES.into()),
        ("menu_pages", limits::MENU_PAGES.into()),
        ("tags_per_article", limits::TAGS.into()),
        ("title_characters", limits::TITLE.into()),
        ("description_characters", limits::DESCRIPTION.into()),
        ("front_matter_bytes", crate::frontmatter::MAX_HEADER.into()),
        ("attachments_per_item", limits::ATTACHMENTS.into()),
        ("markdown_bytes_per_item", limits::MARKDOWN_BYTES.into()),
    ]);
    let assets = "Keep attachments next to the source file and link to their relative paths. Hidden files, editor backups (*~, *.bak, #*#) and special files cannot be published.";
    let creation = "Article slugs are unique across all dates. Complete the new item's Markdown and metadata before validating.";
    let syntax = "Optional UTF-8 TOML between +++ lines at the start of the Markdown file.";
    object([
        ("syntax", syntax.into()),
        ("types", object([("article", article), ("page", page)])),
        ("metadata", metadata()),
        ("slug", slug),
        ("markdown", markdown()),
        ("limits", limits),
        ("assets", assets.into()),
        ("creation", creation.into()),
    ])
}

fn metadata() -> Json {
    let description = "Defaults to the first top-level paragraph with text, or the first paragraph with text in a quote or list. Shortened to 320 characters.";
    let date = "Defaults to the article directory date. An explicit TOML local date or YYYY-MM-DD string must match it.";
    let tags = "Defaults to an empty list. Up to eight unique Unicode labels of up to 48 characters each, in author order.";
    let cover = "When true, supply exactly one root cover.jpg, cover.png or cover.webp with matching format and dimensions up to 32768.";
    object([
        (
            "title",
            field(
                "string",
                "Defaults to plain text from the leading # heading. Trimmed nonempty text, up to 120 characters.",
            ),
        ),
        ("description", field("string", description)),
        ("date", field("string", date)),
        ("tags", field("list<string>", tags)),
        ("cover", field("boolean", cover)),
        (
            "alt",
            field(
                "string",
                "Optional nonempty cover description. Requires cover=true.",
            ),
        ),
        (
            "menu_order",
            field("integer", "Positive unique order for up to four pages."),
        ),
        (
            "layout",
            field(
                "string",
                "A template path such as templates/essay.html, relative to site/theme/.",
            ),
        ),
    ])
}

fn markdown() -> Json {
    let supported = strings([
        "paragraphs",
        "ATX headings # through ###",
        "unordered and ordered lists",
        "nested lists",
        "task lists",
        "fenced and inline code",
        "emphasis",
        "strong",
        "nested emphasis",
        "strikethrough",
        "links",
        "images",
        "reference-style links and images",
        "blockquotes",
        "hard line breaks",
        "tables",
        "thematic breaks",
    ]);
    let links = "Verify internal links against generated routes and attachments after resolving dot segments and URI encoding.";
    let images = "Use ![Description](image.svg) or add a quoted title after the path. Internal image sources must resolve to published files. Allow HTTPS image origins in csp.img-src.";
    object([
        ("supported", supported),
        ("unsupported", strings(["raw HTML", "footnotes"])),
        (
            "headings",
            "Start at level one and increase by at most one level.".into(),
        ),
        ("links", links.into()),
        ("images", images.into()),
    ])
}

fn capabilities() -> Json {
    let mut commands = std::collections::BTreeMap::new();
    for (k, syntax) in [
        ("--version", "--version"),
        ("init", "init"),
        (
            "new",
            "new page <slug> | new article <slug> [--date=YYYY-MM-DD]",
        ),
        (
            "inspect",
            "inspect <capabilities|config|content|theme|assets> --json",
        ),
        ("theme", "theme export <path>"),
        ("validate", "validate"),
        ("build", "build"),
        ("preview", "preview [--host=<host>] [--port=<port>]"),
    ] {
        commands.insert(
            k.into(),
            object([("syntax", syntax.into()), ("json", (k != "preview").into())]),
        );
    }
    object([
        ("commands", Json::Object(commands)),
        ("inspection_subjects", strings(SUBJECTS)),
        (
            "json",
            object([
                ("option", "--json".into()),
                (
                    "error",
                    object([
                        ("required", strings(["code", "message"])),
                        ("optional", strings(["path", "line", "detail"])),
                    ]),
                ),
                (
                    "placement",
                    "Once, after the command and required arguments.".into(),
                ),
                (
                    "exit_statuses",
                    object([
                        ("success", 0usize.into()),
                        ("failure", 1usize.into()),
                        ("invalid_usage", 2usize.into()),
                    ]),
                ),
            ]),
        ),
        (
            "customization",
            object([
                ("configuration", "site/config.toml".into()),
                ("stylesheet", "site/site.css".into()),
                ("javascript", "site/site.js".into()),
                ("favicon", "site/favicon.svg".into()),
                ("favicon_ico", "site/favicon.ico".into()),
                ("assets", "site/assets/".into()),
                ("asset_sources", "site/src/".into()),
                ("templates", "site/theme/".into()),
            ]),
        ),
        (
            "workflow",
            "Inspect, initialize, create and edit source, validate, preview, then build public/."
                .into(),
        ),
    ])
}

#[test]
fn inspection_preserves_nested_setting_types_in_tool_output() -> Result<()> {
    let output = |input: &str| {
        let (table, _) = crate::frontmatter::site_config(input)?;
        setting_output(DeValue::Table(table))
    };
    let result = output("csp = false\n[[profiles]]\nurl = 'https://example.org'")?;
    assert_eq!(result.get("csp")?, &Json::Bool(false));
    assert_eq!(
        result.get("profiles")?.list()?[0].get("url")?.text()?,
        "https://example.org"
    );
    for unsupported in ["home.articles = -1", "home.articles = 1.5"] {
        assert!(output(unsupported).is_err());
    }
    Ok(())
}

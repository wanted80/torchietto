//! Decode and validate the site settings before building any render data.
use crate::frontmatter::FieldLines;
use crate::{
    diagnostic::Diagnostic,
    frontmatter,
    fsutil::{Result, path, text},
};
use std::path::Path;
use toml::Spanned;
use toml::de::{DeTable, DeValue};
use torchietto_model::{checked_url, required_text};
use torchietto_theme::{Value, record};

pub(crate) const PROFILE_ICONS: &[&str] = &[
    "github",
    "mastodon",
    "bluesky",
    "linkedin",
    "instagram",
    "youtube",
    "x",
    "/dev/null",
    "generic",
];

pub(crate) struct DeploymentUrl {
    url: String,
    origin_len: usize,
}
impl DeploymentUrl {
    fn parse(url: String) -> std::result::Result<Self, String> {
        let origin_len = checked_url(&url)?.0.len();
        Ok(Self { url, origin_len })
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.url
    }
    pub(crate) fn origin(&self) -> &str {
        &self.url[..self.origin_len]
    }
    pub(crate) fn base(&self) -> &str {
        &self.url[self.origin_len..]
    }
}

#[derive(Clone, Copy)]
pub(crate) enum HeadingMenu {
    Off,
    Left,
    Right,
}
impl HeadingMenu {
    pub(crate) fn side(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Left => Some("left"),
            Self::Right => Some("right"),
        }
    }
}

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
pub(crate) struct Config {
    pub(crate) site: Value,
    pub(crate) title: String,
    pub(crate) sitename: String,
    pub(crate) author: String,
    pub(crate) description: String,
    pub(crate) url: DeploymentUrl,
    pub(crate) csp: Option<String>,
    pub(crate) profiles: Value,
    pub(crate) heading_menu: HeadingMenu,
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

fn settings_table<'a, 'i>(
    value: &'a Spanned<DeValue<'i>>,
    keys: &[&str],
    lines: &FieldLines,
) -> Result<&'a DeTable<'i>> {
    let table = value
        .get_ref()
        .as_table()
        .ok_or_else(|| lines.at(value.span().start, "expected a table"))?;
    for key in table.keys() {
        let name = key.get_ref().as_ref();
        if !keys.contains(&name) {
            return Err(lines
                .at(key.span().start, format!("unknown field '{name}'"))
                .into());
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
        let url = DeploymentUrl::parse(get("url")?).map_err(|e| lines.error("url", e))?;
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
        let (home_articles, home_tags) = Self::home(v, lines)?;
        let heading_menu = match v.get("heading_menu").map(|v| v.get_ref()) {
            None => HeadingMenu::Off,
            Some(value) => match value.as_str() {
                Some("off") => HeadingMenu::Off,
                Some("left") => HeadingMenu::Left,
                Some("right") => HeadingMenu::Right,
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
        let profiles = Self::profiles(v, lines)?;
        let csp = Self::policy(v, lines)?;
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
            csp,
            profiles: profiles.into(),
            heading_menu,
            home_articles,
            home_tags,
        })
    }
    fn home(v: &DeTable<'_>, lines: &FieldLines) -> Result<(usize, usize)> {
        let value = v.get("home").ok_or("missing field 'home'")?;
        let home = settings_table(value, &["articles", "tags"], lines)?;
        let count = |key: &str| -> Result<usize> {
            let field = home
                .get(key)
                .ok_or_else(|| lines.at(value.span().start, format!("missing field '{key}'")))?;
            let n = field
                .get_ref()
                .as_integer()
                .and_then(|n| usize::from_str_radix(n.as_str(), n.radix()).ok())
                .ok_or_else(|| {
                    lines.at(
                        field.span().start,
                        format!("expected a nonnegative integer for 'home.{key}'"),
                    )
                })?;
            if n == 0 {
                return Err(lines
                    .at(field.span().start, format!("home.{key} must be positive"))
                    .into());
            }
            Ok(n)
        };
        Ok((count("articles")?, count("tags")?))
    }
    fn profiles(v: &DeTable<'_>, lines: &FieldLines) -> Result<Vec<Value>> {
        let Some(value) = v.get("profiles") else {
            return Ok(Vec::new());
        };
        let ps = value
            .get_ref()
            .as_array()
            .ok_or_else(|| lines.at(value.span().start, "expected an array of profiles"))?;
        if ps.len() > 32 {
            return Err(lines
                .at(value.span().start, "too many profile links")
                .into());
        }
        let mut profiles = Vec::new();
        for entry in ps {
            let p = settings_table(entry, &["label", "url", "icon"], lines)?;
            let error = |field: &str, detail: &str| {
                let pos = p.get(field).unwrap_or(entry).span().start;
                lines.at(pos, detail)
            };
            let string = |key: &str| string_setting(p, key).map_err(|e| error(key, e.message()));
            let url = string("url")?;
            let basic = url
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            checked_url(basic).map_err(|e| error("url", &e))?;
            if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(error("url", "invalid profile URL").into());
            }
            let icon = p.get("icon").map(|_| string("icon")).transpose()?;
            if icon.is_some_and(|s| !PROFILE_ICONS.contains(&s)) {
                return Err(error("icon", "unknown profile icon").into());
            }
            let label = if p.contains_key("label") {
                Some(
                    required_text(string("label")?, "label", 320)
                        .map_err(|e| error("label", &e))?,
                )
            } else if icon.is_some() {
                None
            } else {
                return Err(lines
                    .at(entry.span().start, "profile requires label or icon")
                    .into());
            };
            profiles.push(super::link(label, url, "", icon.unwrap_or("")));
        }
        Ok(profiles)
    }
    fn policy(v: &DeTable<'_>, lines: &FieldLines) -> Result<Option<String>> {
        let policy = v.get("csp");
        if policy.is_some_and(|p| matches!(p.get_ref(), DeValue::Boolean(false))) {
            return Ok(None);
        }
        let dirs = [
            "script-src",
            "style-src",
            "img-src",
            "font-src",
            "connect-src",
        ];
        let policy = policy
            .map(|p| settings_table(p, &dirs, lines))
            .transpose()?;
        let mut s = String::from("default-src 'none'; base-uri 'none'; form-action 'none'");
        for d in dirs {
            s.push_str(&format!("; {d} 'self'"));
            let Some(list) = policy.and_then(|p| p.get(d)) else {
                continue;
            };
            let origins = list
                .get_ref()
                .as_array()
                .ok_or_else(|| lines.at(list.span().start, "expected an array of origins"))?;
            if origins.len() > 32 {
                return Err(lines
                    .at(list.span().start, format!("too many origins for {d}"))
                    .into());
            }
            for origin in origins {
                let pos = origin.span().start;
                let value = origin
                    .get_ref()
                    .as_str()
                    .ok_or_else(|| lines.at(pos, "expected a string for an origin"))?;
                if !checked_url(value)
                    .map_err(|e| lines.at(pos, e))?
                    .1
                    .is_empty()
                {
                    return Err(lines
                        .at(pos, format!("expected HTTPS origin for {d}"))
                        .into());
                }
                s.push(' ');
                s.push_str(value)
            }
        }
        Ok(Some(s))
    }
}

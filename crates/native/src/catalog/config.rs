//! Decode and validate the site settings before building any render data.
use crate::{
    diagnostic::Diagnostic,
    frontmatter,
    fsutil::{Result, path, text},
};
use std::path::Path;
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
        let (home_articles, home_tags) =
            Self::home(v).map_err(|e| lines.error("home", e.into_message()))?;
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
                if icon.is_some_and(|s| !PROFILE_ICONS.contains(&s)) {
                    return Err("unknown profile icon".into());
                }
                let label = if p.contains_key("label") {
                    Some(required_text(string_setting(p, "label")?, "label", 320)?)
                } else if icon.is_some() {
                    None
                } else {
                    return Err("profile requires label or icon".into());
                };
                profiles.push(super::link(label, url, "", icon.unwrap_or("")))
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

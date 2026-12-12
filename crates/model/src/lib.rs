//! Portable content and URL rules.
#![no_std]
extern crate alloc;
pub mod json;
pub mod markdown;
mod source_error;
pub use source_error::SourceError;

use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

const DEVICE_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A validated article or page slug suitable for its directory and URL.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slug(String);
impl Slug {
    /// Maximum byte length of a portable ASCII slug.
    pub const MAX_LENGTH: usize = 255;

    /// Built-in routes and device names unavailable for content.
    pub fn reserved() -> impl Iterator<Item = &'static str> {
        ["articles", "assets", "pages", "tags"]
            .into_iter()
            .chain(DEVICE_NAMES.iter().copied())
    }
    /// Accept lowercase ASCII letters and digits in hyphen-separated groups, excluding reserved routes.
    pub fn parse(s: &str) -> Result<Self, String> {
        if s.len() > Self::MAX_LENGTH {
            return Err(format!(
                "content slug exceeds {} characters",
                Self::MAX_LENGTH
            ));
        }
        if Self::reserved().any(|name| name == s)
            || !s.split('-').all(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
        {
            return Err(format!("invalid or reserved content slug '{s}'"));
        }
        Ok(Self(s.into()))
    }
    /// Borrow the validated slug.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
/// The two kinds of authored content, independent of where the source is stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentKind {
    /// An entry in the dated article collection.
    Article,
    /// A standalone page at the site root.
    Page,
}

// Keep the original route and metadata APIs usable by existing Rust clients.
impl From<bool> for ContentKind {
    fn from(article: bool) -> Self {
        if article { Self::Article } else { Self::Page }
    }
}

/// A root-relative publication URL ending in a slash.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Route(String);
impl Route {
    /// Build the page route or article archive route for a content slug.
    pub fn item(slug: &Slug, kind: impl Into<ContentKind>) -> Self {
        match kind.into() {
            ContentKind::Article => Self(format!("/articles/{}/", slug.0)),
            ContentKind::Page => Self(format!("/{}/", slug.0)),
        }
    }
    /// Build the archive route for a tag label, percent-encoding its Unicode slug.
    pub fn tag(label: &str) -> Result<Self, String> {
        Ok(Tag::parse(label)?.route())
    }
    /// Borrow the encoded route including its leading and trailing slashes.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
/// An author tag with its validated archive slug.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    label: String,
    slug: String,
}
impl Tag {
    /// Parse a label and compute its canonical slug.
    pub fn parse(label: &str) -> Result<Self, String> {
        Ok(Self {
            slug: tag_slug(label)?,
            label: label.into(),
        })
    }
    /// The original label displayed on pages.
    pub fn label(&self) -> &str {
        &self.label
    }
    /// The normalized slug before URL encoding.
    pub fn slug(&self) -> &str {
        &self.slug
    }
    /// The archive route for this tag.
    pub fn route(&self) -> Route {
        Route(format!("/tags/{}/", encode(&self.slug)))
    }
}
mod marks;
/// Lowercase a tag and join runs of letters, numbers and combining marks with hyphens.
pub fn tag_slug(s: &str) -> Result<String, String> {
    let mut slug = String::new();
    let mut gap = false;
    for c in s.to_lowercase().chars() {
        if c.is_alphanumeric() || marks::is_mark(c) {
            if gap && !slug.is_empty() {
                slug.push('-')
            }
            slug.push(c);
            gap = false
        } else {
            gap = true
        }
    }
    if slug.is_empty() {
        Err(format!("empty tag slug for '{s}'"))
    } else {
        Ok(slug)
    }
}
/// Percent-encode a single path segment using its UTF-8 bytes.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char)
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
/// Decode a UTF-8 path segment, rejecting separators, control bytes and malformed escapes.
pub fn decode(s: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut it = s.bytes();
    while let Some(b) = it.next() {
        let n = if b == b'%' {
            let hi = it.next().and_then(|c| (c as char).to_digit(16));
            let lo = it.next().and_then(|c| (c as char).to_digit(16));
            match (hi, lo) {
                (Some(a), Some(b)) => (a * 16 + b) as u8,
                _ => return Err("malformed percent escape".into()),
            }
        } else {
            b
        };
        if n == b'/' || n == b'\\' || n < 32 || n == 127 {
            return Err("invalid path segment".into());
        }
        bytes.push(n)
    }
    String::from_utf8(bytes).map_err(|_| "path must be UTF-8".into())
}
/// Resolve an absolute path on the deployment's origin. Return a site-relative
/// path for local references and `None` for other applications on the host.
/// The base is the path returned by [`checked_url`].
pub fn path_in_deployment(path: &str, base: &str) -> Result<Option<String>, String> {
    // Compare whole segments before collapsing dot segments. An encoded
    // spelling of the base has exactly the same traversal boundary.
    fn under<'a>(mut path: &'a str, base: &str) -> Result<Option<&'a str>, String> {
        for expected in base.split('/').skip(1) {
            let Some(rest) = path.strip_prefix('/') else {
                return Ok(None);
            };
            let (part, suffix) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            if part != expected && decode(part)? != decode(expected)? {
                return Ok(None);
            }
            path = suffix;
        }
        Ok(Some(path))
    }

    // A reference starting inside the site must stay inside it. Resolve its
    // suffix independently so a parent segment cannot escape the base.
    if let Some(local) = under(path, base)? {
        return normalized_path(local).map(Some);
    }
    // Dot segments and alternate percent encodings can also lead into the
    // site. Preserve empty segments until the deployment boundary is known.
    let origin_path = resolve_path(path)?;
    let Some(local) = under(&origin_path, base)? else {
        return Ok(None);
    };
    check_segments(path)?;
    Ok(Some(if local.is_empty() {
        "/".into()
    } else {
        local.into()
    }))
}

fn check_segments(path: &str) -> Result<(), String> {
    if path.contains("//") {
        return Err("empty internal path segment".into());
    }
    Ok(())
}

/// Resolve percent escapes and dot segments into a root-relative path, rejecting traversal above the root.
pub fn normalized_path(path: &str) -> Result<String, String> {
    check_segments(path)?;
    resolve_path(path)
}

fn resolve_path(path: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    for raw in path.strip_prefix('/').unwrap_or(path).split_terminator('/') {
        match decode(raw)?.as_str() {
            "." => {}
            ".." => {
                parts.pop().ok_or("path traverses above root")?;
            }
            s => parts.push(encode(s)),
        }
    }
    let mut result = format!("/{}", parts.join("/"));
    let last = decode(path.rsplit('/').next().unwrap_or(""))?;
    if !parts.is_empty() && matches!(last.as_str(), "" | ".." | ".") {
        result.push('/')
    }
    Ok(result)
}
/// Check a four-digit Gregorian date in `YYYY-MM-DD` form, including leap days.
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return false;
    }
    let year = s[..4].parse::<u32>().unwrap_or(0);
    let month = &s[5..7];
    let day = s[8..].parse::<u32>().unwrap_or(0);
    let last = match month {
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        "04" | "06" | "09" | "11" => 30,
        "02" if year.is_multiple_of(4)
            && (!year.is_multiple_of(100) || year.is_multiple_of(400)) =>
        {
            29
        }
        "02" => 28,
        _ => 0,
    };
    year > 0 && (1..=last).contains(&day)
}
/// Validate a nonempty, trimmed text field bounded by a character count.
pub fn required_text<'a>(s: &'a str, k: &str, max: usize) -> Result<&'a str, String> {
    if s.trim() != s || s.is_empty() || s.chars().count() > max {
        return Err(format!(
            "'{k}' must be trimmed, nonempty and at most {max} characters"
        ));
    }
    Ok(s)
}
/// Check whether all components form a portable relative file path.
pub fn safe_file(s: &str) -> bool {
    !s.is_empty()
        && s.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.ends_with(['.', ' '])
                && !p
                    .chars()
                    .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
                && !DEVICE_NAMES.contains(
                    &p.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                )
        })
}
/// Percent-encode each path segment while preserving slash separators.
pub fn encoded_path(s: &str) -> String {
    s.split('/').map(encode).collect::<Vec<_>>().join("/")
}
/// Split an absolute HTTP(S) URL at its scheme delimiter.
pub fn http_url_parts(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        .then_some((scheme, rest))
}
/// Parse an HTTP authority without credentials. A missing port takes the caller's default.
pub fn authority(value: &str, default_port: u16) -> Option<(&str, u16)> {
    let (host, tail) = if let Some(v) = value.strip_prefix('[') {
        let (ip, tail) = v.split_once(']')?;
        ip.parse::<core::net::Ipv6Addr>().ok()?;
        (&value[..ip.len() + 2], tail)
    } else {
        let i = value.find(':').unwrap_or(value.len());
        let h = &value[..i];
        if h.is_empty()
            || h.len() > 253
            || !h.trim_suffix('.').split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
        (h, &value[i..])
    };
    let port = if tail.is_empty() {
        default_port
    } else {
        let digits = tail.strip_prefix(':')?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()?
    };
    Some((host, port))
}
/// Split an absolute HTTPS deployment URL into its origin and validated base path.
pub fn checked_url(s: &str) -> Result<(&str, &str), String> {
    let rest = s.strip_prefix("https://").ok_or("expected an HTTPS URL")?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    if authority(host, 443).is_none()
        || s.contains('\'')
        || s.contains(['?', '#', '\\', '"', '<', '>'])
        || s.chars().any(|c| c.is_control() || c.is_whitespace())
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:-[]".contains(&b))
    {
        return Err("invalid HTTPS URL".to_string());
    }
    for seg in path.split('/').skip(1) {
        if seg.is_empty() || matches!(decode(seg)?.as_str(), "." | "..") {
            return Err("invalid deployment path".into());
        }
    }
    Ok((&s[..s.len() - path.len()], path))
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/parsing.rs"]
mod parsing;

use crate::{THEME, diagnostic::Diagnostic, fingerprint, fsutil::*};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use torchietto_model::{
    encoded_path,
    json::{Json, object, strings},
    safe_file,
};
use torchietto_theme::{CLASS_HOOKS, Theme};

pub(crate) enum Blob {
    Bundled(&'static [u8]),
    Bytes(Vec<u8>),
    File {
        path: PathBuf,
        digest: u64,
        size: u64,
    },
}
// FNV-1a is independent of platform and read boundaries. The versioned asset
// directory uses XXH3 over the sorted paths, lengths and these file digests.
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
fn digest(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}
fn stream(p: &Path, out: &mut impl Write) -> Result<(u64, u64)> {
    let src = at(p, File::open(p))?;
    stream_bounded(p, src, out, 26_214_400)
}
fn stream_bounded(
    p: &Path,
    mut src: impl Read,
    out: &mut impl Write,
    limit: u64,
) -> Result<(u64, u64)> {
    let mut hash = FNV_OFFSET;
    let mut size = 0;
    let mut buf = [0; 32768];
    loop {
        let n = at(p, src.read(&mut buf))?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > limit {
            return Err(Diagnostic::at(p.display(), "asset exceeds 25 MiB"));
        }
        hash = digest(hash, &buf[..n]);
        at(p, out.write_all(&buf[..n]))?
    }
    Ok((hash, size))
}
impl Blob {
    pub(crate) fn file(path: PathBuf) -> Result<Self> {
        let (digest, size) = stream(&path, &mut io::sink())?;
        Ok(Self::File { path, digest, size })
    }
    pub(crate) fn bytes(&self, limit: usize) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::Bundled(b) => Ok(Cow::Borrowed(b)),
            Self::Bytes(b) => Ok(Cow::Borrowed(b)),
            Self::File {
                path,
                digest: expected,
                size,
            } => {
                let bytes = read(path, limit)?;
                if bytes.len() as u64 != *size || digest(FNV_OFFSET, &bytes) != *expected {
                    return Err(format!("{} changed during validation", path.display()).into());
                }
                Ok(Cow::Owned(bytes))
            }
        }
    }
    pub(crate) fn copy(&self, out: &mut File) -> Result<()> {
        match self {
            Self::File { path, digest, size } => {
                if stream(path, out)? != (*digest, *size) {
                    return Err(format!("{} changed during publication", path.display()).into());
                }
                Ok(())
            }
            v => out
                .write_all(&v.bytes(usize::MAX)?)
                .map_err(|e| e.to_string().into()),
        }
    }
    pub(crate) fn digest(&self) -> u64 {
        match self {
            Self::File { digest, .. } => *digest,
            Self::Bundled(bytes) => digest(FNV_OFFSET, bytes),
            Self::Bytes(bytes) => digest(FNV_OFFSET, bytes),
        }
    }
    pub(crate) fn len(&self) -> u64 {
        match self {
            Self::File { size, .. } => *size,
            Self::Bundled(b) => b.len() as u64,
            Self::Bytes(b) => b.len() as u64,
        }
    }
}
pub(crate) struct Assets {
    pub(crate) theme: Theme,
    pub(crate) bundled_theme_script: bool,
    pub(crate) urls: BTreeMap<String, String>,
    pub(crate) files: BTreeMap<String, Blob>,
    origins: BTreeMap<String, &'static str>,
}
impl Assets {
    pub(crate) fn load(root: Option<&Path>, base: &str) -> Result<Self> {
        let mut inventory: BTreeMap<String, Blob> = THEME
            .iter()
            .map(|(k, v)| (String::from(*k), Blob::Bundled(v)))
            .collect();
        let mut origins: BTreeMap<_, _> =
            inventory.keys().map(|k| (k.clone(), "bundled")).collect();
        if let Some(root) = root {
            for (dir, prefix, source) in [
                ("site/theme", "", "override"),
                ("site/assets", "assets/", "site"),
            ] {
                let dir = path(root, dir)?;
                if at(&dir, dir.try_exists())? {
                    for p in walk(&dir)? {
                        let key = format!("{prefix}{p}");
                        if !is_template(&key)
                            && !key.starts_with("assets/")
                            && !matches!(
                                key.as_str(),
                                "theme.css" | "theme.js" | "favicon.svg" | "favicon.ico"
                            )
                        {
                            return Err(Diagnostic::at(
                                dir.join(&p).display(),
                                "expected a template, entry asset, or assets/ file",
                            ));
                        }
                        origins.insert(key.clone(), source);
                        inventory.insert(key, Blob::file(dir.join(p))?);
                    }
                }
            }
            for k in ["site.css", "site.js", "favicon.svg", "favicon.ico"] {
                let p = path(root, &format!("site/{k}"))?;
                if at(&p, p.try_exists())? {
                    inventory.insert(k.into(), Blob::file(p)?);
                    origins.insert(k.into(), "site");
                }
            }
        }
        let mut sources = BTreeMap::new();
        let mut urls = BTreeMap::new();
        let mut files = BTreeMap::new();
        let mut template_bytes = 0;
        let mut bundled_theme_script = false;
        for (k, v) in inventory {
            if is_template(&k) {
                let b = v.bytes(131072)?;
                template_bytes += b.len();
                if template_bytes > 1_048_576 {
                    return Err("theme templates exceed 1 MiB".into());
                }
                sources.insert(
                    k.clone(),
                    std::str::from_utf8(&b)
                        .map_err(|e| Diagnostic::at(&k, e))?
                        .into(),
                );
                continue;
            }
            let (rel, blob) = if let Some(asset) = k.strip_prefix("assets/") {
                (format!("assets/site/{asset}"), v)
            } else if matches!(k.as_str(), "favicon.svg" | "favicon.ico") {
                (k.clone(), v)
            } else {
                let b = v.bytes(4_194_304)?;
                let s = std::str::from_utf8(&b).map_err(|e| Diagnostic::at(&k, e))?;
                if k == "theme.js" {
                    bundled_theme_script = THEME
                        .iter()
                        .any(|(name, data)| *name == k && *data == b.as_ref());
                }
                let bytes = if k.ends_with(".css") {
                    minify(s).into_bytes()
                } else {
                    b.into_owned()
                };
                let (name, ext) = k.rsplit_once('.').ok_or("missing asset extension")?;
                (
                    format!("assets/{name}.{:016x}.{ext}", fingerprint::hash(&bytes)),
                    Blob::Bytes(bytes),
                )
            };
            urls.insert(k, format!("{base}/{}", encoded_path(&rel)));
            files.insert(rel, blob);
        }
        if let Some(root) = root {
            for (name, rel, blob) in crate::asset_build::compile(root)? {
                urls.insert(name.clone(), format!("{base}/{}", encoded_path(&rel)));
                origins.insert(name, "site");
                files.insert(rel, blob);
            }
        }
        let theme = Theme::compile(sources, &urls.keys().cloned().collect::<BTreeSet<_>>())
            .map_err(theme_diagnostic)?;
        Ok(Self {
            theme,
            bundled_theme_script,
            urls,
            files,
            origins,
        })
    }
    pub(crate) fn inspect(&self, filter: Option<&str>) -> Result<Json> {
        if let Some(k) = filter
            && !self.origins.contains_key(k)
        {
            return Err(format!("unknown theme file '{k}'").into());
        }
        let mut files = BTreeMap::new();
        for (p, origin) in &self.origins {
            if filter.is_some_and(|k| k != p) {
                continue;
            }
            let mut meta = self.theme.describe_fields(p).unwrap_or_default();
            meta.insert("origin".into(), (*origin).into());
            files.insert(p.clone(), Json::Object(meta));
        }
        let bundled_css = THEME
            .iter()
            .find(|(k, _)| *k == "theme.css")
            .and_then(|(_, v)| std::str::from_utf8(v).ok())
            .unwrap_or("");
        let tokens = bundled_css
            .split_once("@layer tokens {")
            .and_then(|(_, s)| s.split_once(":root {"))
            .and_then(|(_, s)| s.split_once('}'))
            .map(|(s, _)| s)
            .unwrap_or("");
        let defaults: BTreeMap<String, Json> = tokens
            .split(';')
            .filter_map(|s| s.trim().split_once(':'))
            .map(|(k, v)| (k.trim().into(), v.trim().into()))
            .collect();
        let mut grouped = BTreeMap::new();
        for (group, names) in [
            (
                "colors",
                &[
                    "--color-background",
                    "--color-surface",
                    "--color-interactive",
                    "--color-text",
                    "--color-muted",
                    "--color-accent",
                    "--color-border",
                    "--color-header-background",
                    "--color-navigation-background",
                    "--color-header-button-background",
                    "--color-navigation-item-background",
                    "--color-on-accent",
                ][..],
            ),
            (
                "fonts",
                &[
                    "--font-reading",
                    "--font-interface",
                    "--font-wordmark",
                    "--font-code",
                ][..],
            ),
            (
                "sizing",
                &[
                    "--measure-prose",
                    "--measure-shell",
                    "--space-1",
                    "--space-2",
                    "--space-3",
                    "--space-4",
                    "--space-5",
                    "--space-6",
                    "--space-section",
                    "--radius-control",
                    "--radius-panel",
                ][..],
            ),
            (
                "effects",
                &[
                    "--opacity-header-background",
                    "--opacity-navigation-background",
                    "--shadow-header",
                    "--shadow-menu",
                    "--shadow-content",
                    "--opacity-header-button-background",
                    "--opacity-navigation-item-background",
                ][..],
            ),
        ] {
            let mut values = BTreeMap::new();
            for &name in names {
                values.insert(name.into(), token(&defaults, name)?);
            }
            grouped.insert(group.into(), Json::Object(values));
        }
        Ok(object([
            (
                "templates",
                strings(
                    files
                        .keys()
                        .filter(|s| is_template(s) && !s.starts_with("partials/"))
                        .map(String::as_str),
                ),
            ),
            (
                "partials",
                strings(
                    files
                        .keys()
                        .filter(|s| s.starts_with("partials/"))
                        .map(String::as_str),
                ),
            ),
            ("files", Json::Object(files)),
            ("fields", torchietto_theme::fields()),
            ("class_hooks", strings(CLASS_HOOKS.iter().copied())),
            ("engine_defaults", Json::Object(grouped)),
            ("stylesheet", "site/site.css".into()),
            (
                "layers",
                strings([
                    "reset",
                    "tokens",
                    "base",
                    "layout",
                    "components",
                    "overrides",
                ]),
            ),
            (
                "examples",
                strings([
                    "{{title}}",
                    "{{#if date}}{{date}}{{/if}}",
                    "{{#each articles}}{{> partials/article-card.html}}{{/each}}",
                    "{{asset \"favicon.svg\"}}",
                ]),
            ),
        ]))
    }
}
fn theme_diagnostic(message: String) -> Diagnostic {
    // Theme::compile returns text using validated relative paths, which cannot
    // contain colons. Attach the source here while that constraint is known.
    if let Some((path, tail)) = message.split_once(':')
        && safe_file(path)
        && path.ends_with(".html")
    {
        let path = format!("site/theme/{path}");
        if let Some(detail) = tail.strip_prefix(' ') {
            return Diagnostic::at(path, detail);
        }
        if let Some((line, detail)) = tail.split_once(": ")
            && let Ok(line) = line.parse()
        {
            return Diagnostic::at_line(&path, line, detail);
        }
    }
    format!("site/theme/{message}").into()
}

fn token(defaults: &BTreeMap<String, Json>, name: &str) -> Result<Json> {
    defaults
        .get(name)
        .cloned()
        .ok_or_else(|| format!("missing bundled CSS token {name}").into())
}
#[cfg(test)]
#[path = "tests/assets.rs"]
mod tests;
fn is_template(k: &str) -> bool {
    k == "layout.html"
        || ((k.starts_with("templates/") || k.starts_with("partials/")) && k.ends_with(".html"))
}
pub(crate) fn minify(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let (mut whitespace, mut previous_separator) = (false, false);
    let mut stack = Vec::new();
    while let Some(c) = chars.next() {
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
            whitespace = true;
            continue;
        }
        let sep = "{};,".contains(c);
        if whitespace && !previous_separator && !sep {
            out.push(' ')
        }
        whitespace = false;
        previous_separator = sep;
        out.push(c);
        match c {
            '"' | '\'' => loop {
                let Some(v) = chars.next() else {
                    return s.into();
                };
                out.push(v);
                if v == c {
                    break;
                }
                if v == '\\' {
                    let Some(e) = chars.next() else {
                        return s.into();
                    };
                    out.push(e)
                } else if matches!(v, '\r' | '\n' | '\x0c') {
                    return s.into();
                }
            },
            '/' if chars.peek() == Some(&'*') => {
                out.push('*');
                chars.next();
                loop {
                    let Some(v) = chars.next() else {
                        return s.into();
                    };
                    out.push(v);
                    if v == '*' && chars.peek() == Some(&'/') {
                        out.push('/');
                        chars.next();
                        break;
                    }
                }
            }
            '\\' => {
                let Some(v) = chars.next() else {
                    return s.into();
                };
                out.push(v);
                if v.is_ascii_hexdigit() {
                    for _ in 1..6 {
                        if let Some(d) = chars.next_if(char::is_ascii_hexdigit) {
                            out.push(d)
                        } else {
                            break;
                        }
                    }
                    if let Some(end) = chars.next_if(|v| v.is_ascii_whitespace()) {
                        out.push(end)
                    }
                }
            }
            '{' | '[' | '(' => stack.push(c),
            '}' | ']' | ')' => {
                let expected = match c {
                    '}' => '{',
                    ']' => '[',
                    _ => '(',
                };
                if stack.pop() != Some(expected) {
                    return s.into();
                }
            }
            _ => {}
        }
    }
    if stack.is_empty() { out } else { s.into() }
}

//! Inline local CSS imports and rebase their resource URLs. If an import needs
//! the browser's cascade or namespace rules, retain the original module tree.
use crate::{assets::Blob, diagnostic::Diagnostic, fsutil::Result};
use std::collections::BTreeMap;
use torchietto_model::{decode, encoded_path};

const LIMIT: usize = 4 * 1024 * 1024;

pub(crate) fn bundle(files: &BTreeMap<String, Blob>) -> Result<String> {
    let mut build = Bundle {
        files,
        stack: Vec::new(),
        output: String::new(),
        keep_imports: false,
        sheets: 0,
    };
    build.sheet("main.css")?;
    Ok(build.output)
}

struct Bundle<'a> {
    files: &'a BTreeMap<String, Blob>,
    stack: Vec<String>,
    output: String,
    keep_imports: bool,
    sheets: usize,
}

impl Bundle<'_> {
    fn append(&mut self, value: &str) -> Result<()> {
        if self.output.len().saturating_add(value.len()) > LIMIT {
            return Err("CSS import expansion exceeds 4 MiB".into());
        }
        self.output.push_str(value);
        Ok(())
    }

    fn sheet(&mut self, name: &str) -> Result<()> {
        if self.stack.iter().any(|entry| entry == name) {
            return Err(format!("CSS import cycle: {} -> {name}", self.stack.join(" -> ")).into());
        }
        self.sheets += 1;
        if self.sheets > 4096 {
            return Err("CSS import expansion exceeds 4096 stylesheets".into());
        }
        if self.stack.len() >= 32 {
            return Err("CSS imports exceed 32 levels".into());
        }
        let blob = self
            .files
            .get(name)
            .ok_or_else(|| format!("missing asset '{name}'"))?;
        let bytes = blob.bytes(LIMIT)?;
        let source = std::str::from_utf8(&bytes)
            .map_err(|e| Diagnostic::at(format_args!("site/src/{name}"), e))?;
        self.stack.push(name.to_owned());
        self.scan(name, source.trim_prefix('\u{feff}'))?;
        self.stack.pop();
        if self.stack.is_empty() && self.keep_imports {
            self.output.clear();
            self.output.push_str(source);
        }
        Ok(())
    }

    fn resource<'a>(&self, name: &str, reference: &'a str) -> Result<Option<(String, &'a str)>> {
        let resource = resolve(name, reference)?;
        if let Some((path, _)) = &resource
            && !self.files.contains_key(path)
        {
            return Err(format!("missing asset '{path}'").into());
        }
        Ok(resource)
    }

    fn scan(&mut self, name: &str, source: &str) -> Result<()> {
        let mut i = 0;
        let mut copied = 0;
        let mut rules_started = false;
        let mut string_urls = Vec::new();
        let path = format!("site/src/{name}");
        while i < source.len() {
            let at = i;
            let error = |e: Diagnostic| {
                e.with_context_at_line(
                    &path,
                    1 + source[..at].bytes().filter(|&b| b == b'\n').count(),
                )
            };
            let rest = &source[i..];
            if rest.starts_with("/*") {
                i = comment_end(source, i).map_err(error)?;
            } else if rest.starts_with(['"', '\'']) {
                i = quoted_end(source, at).map_err(error)?;
                if string_urls.last() == Some(&true) {
                    let reference = unescape_string(&source[at + 1..i - 1]);
                    self.resource(name, &reference).map_err(error)?;
                }
                rules_started = true;
            } else if rest.starts_with('\\') {
                self.keep_imports = true;
                i = escape_end(source, i);
            } else if keyword(rest, "@import") {
                let import = import_rule(source, i + 7).map_err(error)?;
                self.append(&source[copied..i])?;
                let resource = resolve(name, import.url).map_err(error)?;
                if let Some((path, suffix)) = resource {
                    self.keep_imports |= rules_started || import.qualified || !suffix.is_empty();
                    self.append("\n")?;
                    self.sheet(&path).map_err(error)?;
                    self.append("\n")?;
                } else {
                    self.keep_imports = true;
                }
                i = import.end;
                copied = i;
            } else if keyword(rest, "@charset") || keyword(rest, "@namespace") {
                self.keep_imports = true;
                i += 1;
            } else if is_ident(rest.as_bytes()[0]) {
                let length = rest.bytes().take_while(|&b| is_ident(b)).count();
                i += length;
                rules_started = true;
                let ident = &rest[..length];
                if !source[i..].starts_with('(') {
                    continue;
                }
                if ident.eq_ignore_ascii_case("url") {
                    let (url, end) = url_function(source, i + 1).map_err(error)?;
                    self.keep_imports |= url.starts_with('?');
                    if let Some((path, suffix)) = self.resource(name, url).map_err(error)? {
                        self.append(&source[copied..at])?;
                        self.append("url(\"")?;
                        self.append(&encoded_path(&path))?;
                        self.append(&suffix.replace('\"', "\\\""))?;
                        self.append("\")")?;
                        copied = end;
                    }
                    i = end;
                } else {
                    let accepts_url = ["image-set", "-webkit-image-set", "image", "src"]
                        .iter()
                        .any(|name| ident.eq_ignore_ascii_case(name));
                    self.keep_imports |= accepts_url;
                    string_urls.push(accepts_url);
                    i += 1;
                }
            } else {
                match rest.as_bytes()[0] {
                    b'(' => string_urls.push(false),
                    b')' => {
                        string_urls.pop();
                    }
                    _ => {}
                }
                rules_started |= !rest.as_bytes()[0].is_ascii_whitespace();
                i += 1;
            }
        }
        self.append(&source[copied..])
    }
}

// CSS string escapes are decoded before resolving quoted image candidates.
fn unescape_string(value: &str) -> std::borrow::Cow<'_, str> {
    if !value.contains('\\') {
        return value.into();
    }
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        if chars.peek().is_some_and(char::is_ascii_hexdigit) {
            let mut n = 0;
            for _ in 0..6 {
                let Some(d) = chars.next_if(char::is_ascii_hexdigit) else {
                    break;
                };
                n = n * 16 + d.to_digit(16).unwrap_or_default();
            }
            if chars.next_if(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c')) == Some('\r') {
                chars.next_if_eq(&'\n');
            }
            out.push(
                char::from_u32(n)
                    .filter(|&c| c != '\0')
                    .unwrap_or(char::REPLACEMENT_CHARACTER),
            );
        } else {
            match chars.next() {
                Some('\r') => {
                    chars.next_if_eq(&'\n');
                }
                Some('\n' | '\x0c') | None => {}
                Some(c) => out.push(c),
            }
        }
    }
    out.into()
}

fn is_ident(b: u8) -> bool {
    b >= 128 || b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}
fn keyword(source: &str, prefix: &str) -> bool {
    source
        .get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        && !source
            .as_bytes()
            .get(prefix.len())
            .is_some_and(|&b| is_ident(b))
}
fn comment_end(source: &str, i: usize) -> Result<usize> {
    source[i + 2..]
        .find("*/")
        .map(|n| i + 4 + n)
        .ok_or_else(|| "unterminated CSS comment".into())
}
fn escape_end(source: &str, i: usize) -> usize {
    let tail = &source[i + 1..];
    let digits = tail
        .bytes()
        .take(6)
        .take_while(u8::is_ascii_hexdigit)
        .count();
    let after = &tail[digits..];
    let extra = if after.starts_with("\r\n") {
        2
    } else if digits == 0 {
        after.chars().next().map_or(0, char::len_utf8)
    } else {
        usize::from(after.starts_with([' ', '\t', '\n', '\r', '\x0c']))
    };
    i + 1 + digits + extra
}
#[cfg(test)]
#[path = "tests/css.rs"]
mod tests;
fn quoted_end(source: &str, i: usize) -> Result<usize> {
    let quote = source.as_bytes()[i];
    let mut j = i + 1;
    while j < source.len() {
        match source.as_bytes()[j] {
            b if b == quote => return Ok(j + 1),
            b'\\' => j = escape_end(source, j),
            b'\r' | b'\n' | 0x0c => break,
            _ => j += 1,
        }
    }
    Err("unterminated CSS string".into())
}
fn skip_trivia(source: &str, mut i: usize) -> Result<usize> {
    loop {
        i += source[i..]
            .bytes()
            .take_while(u8::is_ascii_whitespace)
            .count();
        if !source[i..].starts_with("/*") {
            return Ok(i);
        }
        i = comment_end(source, i)?;
    }
}
fn url_function(source: &str, start: usize) -> Result<(&str, usize)> {
    let i = skip_trivia(source, start)?;
    if source[i..].starts_with(['"', '\'']) {
        let end = quoted_end(source, i)?;
        let close = skip_trivia(source, end)?;
        if !source[close..].starts_with(')') {
            return Err("expected ')' after CSS URL".into());
        }
        return Ok((&source[i + 1..end - 1], close + 1));
    }
    let mut j = i;
    while j < source.len() {
        match source.as_bytes()[j] {
            b')' => return Ok((source[i..j].trim_end(), j + 1)),
            b'\\' => j = escape_end(source, j),
            _ => j += 1,
        }
    }
    Err("unterminated CSS url()".into())
}

struct Import<'a> {
    url: &'a str,
    qualified: bool,
    end: usize,
}
fn import_rule(source: &str, start: usize) -> Result<Import<'_>> {
    let i = skip_trivia(source, start)?;
    let (url, after) = if source[i..].starts_with(['"', '\'']) {
        let end = quoted_end(source, i)?;
        (&source[i + 1..end - 1], end)
    } else if keyword(&source[i..], "url") && source[i + 3..].starts_with('(') {
        url_function(source, i + 4)?
    } else {
        return Err("expected a quoted path or url() after @import".into());
    };
    let tail = skip_trivia(source, after)?;
    let mut i = tail;
    let mut depth = 0usize;
    while i < source.len() {
        match source.as_bytes()[i] {
            b';' if depth == 0 => {
                return Ok(Import {
                    url,
                    qualified: i != tail,
                    end: i + 1,
                });
            }
            b'"' | b'\'' => i = quoted_end(source, i)?,
            b'/' if source.as_bytes().get(i + 1) == Some(&b'*') => i = comment_end(source, i)?,
            b'\\' => i = escape_end(source, i),
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' if depth > 0 => {
                depth -= 1;
                i += 1;
            }
            b'{' | b'}' if depth == 0 => break,
            _ => i += 1,
        }
    }
    Err("expected ';' after @import".into())
}

fn resolve<'a>(owner: &str, reference: &'a str) -> Result<Option<(String, &'a str)>> {
    if reference.is_empty()
        || reference.starts_with(['/', '#', '?'])
        || reference
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|part| part.contains(':'))
    {
        return Ok(None);
    }
    if reference.contains('\\') {
        return Err("use percent-encoding for special characters in local asset URLs".into());
    }
    let end = reference.find(['?', '#']).unwrap_or(reference.len());
    let mut parts: Vec<_> = owner.split('/').collect();
    parts.pop();
    let mut path = parts.join("/");
    for raw in reference[..end].split('/') {
        match decode(raw)?.as_str() {
            "" | "." => {}
            ".." if !path.is_empty() => path.truncate(path.rfind('/').unwrap_or(0)),
            ".." => return Err(format!("'{reference}' escapes site/src/").into()),
            part => {
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(part);
            }
        }
    }
    Ok(Some((path, &reference[end..])))
}

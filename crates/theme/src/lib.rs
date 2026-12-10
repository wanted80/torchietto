//! Portable template compiler, type contracts and escaping renderer.
#![no_std]
extern crate alloc;
mod html;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    rc::Rc,
    string::{String, ToString},
    vec::Vec,
};
pub use html::{Heading, TrustedHtml, escape, extended_markdown, indexed_markdown, markdown};
use torchietto_model::{
    json::{Json, strings},
    safe_file,
};

/// A typed value available to a theme template.
#[derive(Debug, Clone, Default)]
pub enum Value {
    /// An absent field or empty template value.
    #[default]
    Empty,
    /// Author text escaped on interpolation.
    Text(Rc<str>),
    /// A nonnegative count or dimension.
    Number(usize),
    /// Markup produced by the renderer.
    Html(Rc<TrustedHtml>),
    /// Values available to an iteration block.
    List(Rc<[Value]>),
    /// Named fields for dotted lookups.
    Object(Rc<BTreeMap<String, Value>>),
}
impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::Text(s.into())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::Text(s.into())
    }
}
impl From<usize> for Value {
    fn from(n: usize) -> Self {
        Self::Number(n)
    }
}
impl From<TrustedHtml> for Value {
    fn from(h: TrustedHtml) -> Self {
        Self::Html(Rc::new(h))
    }
}
impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Self::List(v.into())
    }
}
/// Construct a template object from named values.
pub fn record<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Object(Rc::new(
        pairs.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    ))
}
impl Value {
    /// Mutate the fields of an object, preserving other owners' views.
    pub fn fields_mut(&mut self) -> Option<&mut BTreeMap<String, Value>> {
        match self {
            Self::Object(fields) => Some(Rc::make_mut(fields)),
            _ => None,
        }
    }
    /// Look up a dotted field path, returning the empty value for a missing field.
    pub fn field(&self, key: &str) -> &Self {
        let mut val = self;
        for k in key.split('.') {
            val = match val {
                Self::Object(o) => o.get(k).unwrap_or(&Value::Empty),
                _ => &Value::Empty,
            }
        }
        val
    }
    fn truth(&self) -> bool {
        match self {
            Self::Empty => false,
            Self::Text(s) => !s.is_empty(),
            Self::List(v) => !v.is_empty(),
            Self::Number(n) => *n != 0,
            _ => true,
        }
    }
}

const ROOT: &[(&str, &str)] = &[
    ("site", "site"),
    ("title", "text"),
    ("tag_label", "text"),
    ("description", "text"),
    ("item", "item"),
    ("featured", "item"),
    ("articles", "item[]"),
    ("pages", "item[]"),
    ("archive", "item[]"),
    ("archive_remaining", "number"),
    ("tags", "tag[]"),
    ("home_tags", "tag[]"),
    ("home_tags_remaining", "number"),
    ("home_grid_class", "text"),
    ("navigation", "link[]"),
    ("profiles", "link[]"),
    ("base_path", "text"),
    ("body", "html"),
    ("head", "html"),
];
const ITEM: &[(&str, &str)] = &[
    ("title", "text"),
    ("description", "text"),
    ("date", "text"),
    ("date_label", "text"),
    ("slug", "text"),
    ("url", "text"),
    ("tags", "tag[]"),
    ("cover", "cover"),
    ("document", "html"),
    ("headings", "heading[]"),
    ("heading_menu_side", "text"),
];
const SCOPES: &[(&str, &[(&str, &str)])] = &[
    ("root", ROOT),
    ("item", ITEM),
    (
        "heading",
        &[("id", "text"), ("level", "number"), ("label", "text")],
    ),
    (
        "site",
        &[
            ("title", "text"),
            ("sitename", "text"),
            ("author", "text"),
            ("language", "text"),
            ("url", "text"),
            ("description", "text"),
        ],
    ),
    (
        "tag",
        &[
            ("label", "text"),
            ("accessible_label", "text"),
            ("slug", "text"),
            ("url", "text"),
            ("count", "number"),
        ],
    ),
    (
        "cover",
        &[
            ("url", "text"),
            ("alt", "text"),
            ("width", "number"),
            ("height", "number"),
        ],
    ),
    (
        "link",
        &[
            ("label", "text"),
            ("visible_label", "text"),
            ("url", "text"),
            ("active", "text"),
            ("icon", "text"),
            ("icon_path", "text"),
            ("icon_view_box", "text"),
        ],
    ),
];
/// Bundled theme selectors exposed through theme inspection.
pub const CLASS_HOOKS: &[&str] = &[
    ".site-header",
    ".site-brand",
    ".site-wordmark",
    ".site-navigation",
    ".site-main",
    ".article-list",
    ".article-figure",
    ".content-header",
    ".heading-menu",
    ".prose",
    ".tag-list",
    ".site-footer",
];
/// Describe the field names and types available in each template scope.
pub fn fields() -> Json {
    Json::Object(
        SCOPES
            .iter()
            .map(|(n, fields)| {
                (
                    (*n).into(),
                    Json::Object(
                        fields
                            .iter()
                            .map(|(k, t)| ((*k).into(), (*t).into()))
                            .collect(),
                    ),
                )
            })
            .collect(),
    )
}
fn field_type(scope: &str, path: &str) -> Option<&'static str> {
    let mut current = scope;
    let mut result = None;
    for k in path.split('.') {
        let (_, fields) = SCOPES.iter().find(|(s, _)| *s == current)?;
        let (_, ty) = fields.iter().find(|(n, _)| *n == k)?;
        current = ty;
        result = Some(*ty)
    }
    result
}
#[derive(Debug)]
enum Expr {
    Literal(String),
    Field(String),
    Asset(String),
    Include(String),
    If(String, Vec<Node>, Vec<Node>),
    Each(String, Vec<Node>),
    With(String, Vec<Node>),
}
#[derive(Debug)]
struct Node {
    line: usize,
    expr: Expr,
}
struct Template {
    scope: String,
    nodes: Vec<Node>,
    source: String,
}
/// A set of compiled templates with validated fields, partials and asset references.
pub struct Theme {
    files: BTreeMap<String, Template>,
}
#[derive(Clone, Copy)]
struct Token<'a> {
    s: &'a str,
    line: usize,
    tag: bool,
}
fn tokens(source: &str) -> Result<Vec<Token<'_>>, String> {
    let mut out = Vec::new();
    let mut tail = source;
    let mut line = 1;
    while let Some((before, after)) = tail.split_once("{{") {
        out.push(Token {
            s: before,
            line,
            tag: false,
        });
        line += before.bytes().filter(|b| *b == b'\n').count();
        let (tag, end) = after
            .split_once("}}")
            .ok_or_else(|| format!("line {line}: unterminated placeholder"))?;
        out.push(Token {
            s: tag.trim(),
            line,
            tag: true,
        });
        line += tag.bytes().filter(|b| *b == b'\n').count();
        tail = end
    }
    out.push(Token {
        s: tail,
        line,
        tag: false,
    });
    Ok(out)
}
fn nodes<'a>(
    input: &mut core::slice::Iter<'_, Token<'a>>,
    depth: usize,
) -> Result<(Vec<Node>, &'a str), String> {
    if depth > 32 {
        return Err("template nesting exceeds 32".into());
    }
    let mut list = Vec::new();
    while let Some(t) = input.next() {
        let s = t.s;
        let expr = if !t.tag {
            Expr::Literal(s.into())
        } else if s.starts_with('!') {
            continue;
        } else if s.starts_with('/') || s == "else" {
            return Ok((list, s));
        } else if let Some(block) = s.strip_prefix('#') {
            let (kind, path) = block
                .split_once(' ')
                .ok_or_else(|| format!("line {}: expected a block field", t.line))?;
            let (body, mut end) = nodes(input, depth + 1)?;
            let mut other = Vec::new();
            if kind == "if" && end == "else" {
                (other, end) = nodes(input, depth + 1)?
            }
            if end.strip_prefix('/') != Some(kind) {
                return Err(format!("line {}: expected {{{{/{kind}}}}}", t.line));
            }
            match kind {
                "each" => Expr::Each(path.trim().into(), body),
                "if" => Expr::If(path.trim().into(), body, other),
                "with" => Expr::With(path.trim().into(), body),
                _ => return Err(format!("line {}: unknown block {kind}", t.line)),
            }
        } else if let Some(p) = s.strip_prefix('>') {
            Expr::Include(p.trim().into())
        } else if let Some(p) = s.strip_prefix("asset ") {
            Expr::Asset(p.trim_matches('"').into())
        } else {
            Expr::Field(s.into())
        };
        list.push(Node { line: t.line, expr })
    }
    Ok((list, ""))
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellInput {
    Template,
    RenderedPrefix,
}
/// Check the placeholder in the template and its actual insertion point after expansion.
fn shell(source: &str, input: ShellInput) -> bool {
    let source = source.trim_prefix('\u{feff}');
    let s = source.to_ascii_lowercase();
    let mut pos = 0;
    let mut inside = false;
    let mut seen_head = false;
    let mut seen_body = false;
    let mut in_noscript = false;
    let mut hits = 0;
    while pos < s.len() {
        let tail = &s[pos..];
        if tail.starts_with("<!--") {
            let Some(n) = tail.find("-->") else {
                return false;
            };
            pos += n + 3;
            continue;
        }
        if tail.starts_with('<') {
            let Some(end) = tag_end(tail) else {
                return false;
            };
            let tag = tail[1..end].split_ascii_whitespace().next().unwrap_or("");
            if in_noscript
                && !matches!(
                    tag,
                    "meta" | "meta/" | "link" | "link/" | "style" | "/noscript"
                )
            {
                return false;
            }
            if input == ShellInput::RenderedPrefix
                && !seen_head
                && !matches!(tag, "!doctype" | "html" | "head")
            {
                return false;
            }
            if tag == "head" {
                if seen_head || seen_body {
                    return false;
                }
                seen_head = true;
                inside = true
            } else if matches!(tag, "/head" | "body" | "/html") {
                seen_body |= tag == "body";
                inside = false
            } else if input == ShellInput::RenderedPrefix && matches!(tag, "noscript" | "/noscript")
            {
                // With scripting disabled, the browser parses head metadata inside noscript.
                in_noscript = tag == "noscript";
                pos += end + 1;
                continue;
            } else if matches!(tag, "title" | "style" | "script" | "template" | "noscript") {
                let closing = format!("</{tag}>");
                let Some(n) = tail[end + 1..].find(&closing) else {
                    return false;
                };
                pos += end + 1 + n + closing.len();
                continue;
            }
            if inside
                && !matches!(
                    tag,
                    "head" | "meta" | "link" | "base" | "meta/" | "link/" | "base/"
                )
            {
                return false;
            }
            pos += end + 1;
        } else {
            let n = tail.find('<').unwrap_or(tail.len());
            if input == ShellInput::RenderedPrefix {
                if !tail[..n].bytes().all(|b| b.is_ascii_whitespace()) {
                    return false;
                }
            } else if inside {
                hits += tokens(&source[pos..pos + n])
                    .map_or(0, |ts| ts.iter().filter(|t| t.tag && t.s == "head").count())
            }
            pos += n
        }
    }
    match input {
        ShellInput::Template => hits == 1 && !inside,
        ShellInput::RenderedPrefix => inside && !in_noscript,
    }
}
fn tag_end(tail: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in tail.bytes().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None
            }
        } else if b == b'\'' || b == b'"' {
            quote = Some(b)
        } else if b == b'>' {
            return Some(i);
        }
    }
    None
}
impl Theme {
    /// Compile the named template sources against the available asset keys.
    pub fn compile(
        sources: BTreeMap<String, String>,
        assets: &BTreeSet<String>,
    ) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        for (path, source) in sources {
            let parsed = tokens(&source)
                .and_then(|ts| {
                    let scope = ts
                        .iter()
                        .find(|t| t.tag || !t.s.trim().is_empty())
                        .and_then(|t| t.s.strip_prefix("! scope "))
                        .unwrap_or("root")
                        .trim()
                        .to_string();
                    let (body, end) = nodes(&mut ts.iter(), 0)?;
                    if !end.is_empty() {
                        return Err(format!("unexpected {end}"));
                    }
                    Ok((scope, body))
                })
                .map_err(|e| format!("{path}: {e}"))?;
            files.insert(
                path,
                Template {
                    scope: parsed.0,
                    nodes: parsed.1,
                    source,
                },
            );
        }
        let theme = Self { files };
        for (path, t) in &theme.files {
            if !SCOPES.iter().any(|(s, _)| *s == t.scope)
                || (!path.starts_with("partials/") && t.scope != "root")
            {
                return Err(format!("{path}: invalid template scope '{}'", t.scope));
            }
            if path == "layout.html"
                && (!shell(&t.source, ShellInput::Template)
                    || t.nodes
                        .iter()
                        .filter(|n| matches!(&n.expr,Expr::Field(s) if s=="head"))
                        .count()
                        != 1)
            {
                return Err(format!(
                    "{path}: place exactly one unconditional {{{{head}}}} inside <head>"
                ));
            }
            theme.validate_nodes(path, &t.nodes, &t.scope, assets, 0)?;
        }
        let mut done = BTreeSet::new();
        for path in theme.files.keys() {
            theme.cycles(path, &mut Vec::new(), &mut done)?
        }
        Ok(theme)
    }
    fn cycles<'a>(
        &'a self,
        path: &'a str,
        stack: &mut Vec<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Result<(), String> {
        if done.contains(path) {
            return Ok(());
        }
        if stack.contains(&path) || stack.len() >= 32 {
            return Err(format!(
                "{path}: recursive or over-deep partial chain {}",
                stack.join(" -> ")
            ));
        }
        stack.push(path);
        fn refs<'a>(ns: &'a [Node], out: &mut Vec<(&'a str, usize)>) {
            for n in ns {
                match &n.expr {
                    Expr::Include(p) => out.push((p, n.line)),
                    Expr::If(_, a, b) => {
                        refs(a, out);
                        refs(b, out)
                    }
                    Expr::Each(_, v) | Expr::With(_, v) => refs(v, out),
                    _ => {}
                }
            }
        }
        let mut edges = Vec::new();
        refs(&self.files[path].nodes, &mut edges);
        for (p, line) in edges {
            self.cycles(p, stack, done)
                .map_err(|e| format!("{path}:{line}: {e}"))?
        }
        stack.pop();
        done.insert(path);
        Ok(())
    }
    fn validate_nodes(
        &self,
        path: &str,
        ns: &[Node],
        scope: &str,
        assets: &BTreeSet<String>,
        depth: usize,
    ) -> Result<(), String> {
        for n in ns {
            let err = |s: &str| format!("{path}:{}: {s}", n.line);
            match &n.expr {
                Expr::Literal(_) => {}
                Expr::Include(p) => {
                    let t = self
                        .files
                        .get(p)
                        .filter(|_| p.starts_with("partials/"))
                        .ok_or_else(|| err(&format!("unknown partial '{p}'")))?;
                    if t.scope != scope {
                        return Err(err(&format!(
                            "'{p}' expects {} scope, found {scope}",
                            t.scope
                        )));
                    }
                }
                Expr::Asset(p) => {
                    if !safe_file(p) || !assets.contains(p) {
                        return Err(err(&format!("unknown asset '{p}'")));
                    }
                }
                Expr::Field(p) | Expr::Each(p, _) | Expr::With(p, _) | Expr::If(p, _, _) => {
                    let ty = field_type(scope, p)
                        .ok_or_else(|| err(&format!("unknown {scope} field '{p}'")))?;
                    if p == "head"
                        && (path != "layout.html"
                            || depth != 0
                            || !matches!(n.expr, Expr::Field(_)))
                    {
                        return Err(err("head belongs directly inside layout.html <head>"));
                    }
                    match &n.expr {
                        Expr::Field(_) if !["text", "number", "html"].contains(&ty) => {
                            return Err(err("use each or with for structured fields"));
                        }
                        Expr::Each(_, body) => self.validate_nodes(
                            path,
                            body,
                            ty.strip_suffix("[]")
                                .ok_or_else(|| err("each needs a list"))?,
                            assets,
                            depth + 1,
                        )?,
                        Expr::With(_, body) => {
                            if !SCOPES.iter().any(|(s, _)| *s == ty) {
                                return Err(err("with needs an object"));
                            }
                            self.validate_nodes(path, body, ty, assets, depth + 1)?
                        }
                        Expr::If(_, a, b) => {
                            self.validate_nodes(path, a, scope, assets, depth + 1)?;
                            self.validate_nodes(path, b, scope, assets, depth + 1)?
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
    /// Return the source, scope and required placeholders of a named template.
    pub fn describe(&self, path: &str) -> Option<Json> {
        self.describe_fields(path).map(Json::Object)
    }
    /// Return the fields of a template description for use in a larger report.
    pub fn describe_fields(&self, path: &str) -> Option<BTreeMap<String, Json>> {
        let t = self.files.get(path)?;
        Some(BTreeMap::from([
            ("scope".into(), t.scope.as_str().into()),
            ("source".into(), t.source.as_str().into()),
            (
                "required_placeholders".into(),
                if path == "layout.html" {
                    strings(["{{head}} inside <head>"])
                } else {
                    strings([])
                },
            ),
        ]))
    }
    /// Render a named template using the supplied data and resolved asset URLs.
    pub fn render(
        &self,
        path: &str,
        data: &Value,
        assets: &BTreeMap<String, String>,
    ) -> Result<TrustedHtml, String> {
        let t = self
            .files
            .get(path)
            .ok_or_else(|| format!("unknown template '{path}'"))?;
        let mut out = String::new();
        self.output(&t.nodes, data, assets, &mut out)?;
        Ok(TrustedHtml(out))
    }
    fn output(
        &self,
        ns: &[Node],
        data: &Value,
        assets: &BTreeMap<String, String>,
        out: &mut String,
    ) -> Result<(), String> {
        for n in ns {
            match &n.expr {
                Expr::Literal(s) => out.push_str(s),
                Expr::Field(p) if p == "head" && !shell(out, ShellInput::RenderedPrefix) => {
                    return Err(format!(
                        "layout.html:{}: place {{{{head}}}} inside <head> before body content",
                        n.line
                    ));
                }
                Expr::Field(p) => match data.field(p) {
                    Value::Text(s) => out.push_str(&escape(s)),
                    Value::Number(n) => out.push_str(&n.to_string()),
                    Value::Html(h) => out.push_str(h.as_str()),
                    _ => {}
                },
                Expr::Include(p) => self.output(&self.files[p].nodes, data, assets, out)?,
                Expr::Asset(p) => out.push_str(&escape(
                    assets
                        .get(p)
                        .ok_or_else(|| format!("missing asset '{p}'"))?,
                )),
                Expr::If(p, a, b) => {
                    self.output(if data.field(p).truth() { a } else { b }, data, assets, out)?
                }
                Expr::With(p, v) => {
                    let item = data.field(p);
                    if item.truth() {
                        self.output(v, item, assets, out)?
                    }
                }
                Expr::Each(p, v) => {
                    if let Value::List(items) = data.field(p) {
                        for item in items.iter() {
                            self.output(v, item, assets, out)?
                        }
                    }
                }
            }
            if out.len() > 5_242_880 {
                return Err("rendered page exceeds 5 MiB".into());
            }
        }
        Ok(())
    }
}
/// Generate metadata with escaped attribute values from a validated page.
pub struct Head<'a> {
    /// Whether the bundled theme script should run before the first paint.
    pub bundled_theme_script: bool,
    /// Title displayed in the browser tab.
    pub title: &'a str,
    /// Title for link previews.
    pub social_title: &'a str,
    /// Page summary used in search and social metadata.
    pub description: &'a str,
    /// Author name for this page.
    pub author: &'a str,
    /// Site name used in Open Graph metadata.
    pub sitename: &'a str,
    /// Absolute canonical URL of the published page.
    pub canonical: &'a str,
    /// Content Security Policy to embed when provided.
    pub csp: Option<&'a str>,
    /// Whether the Open Graph resource type is an article.
    pub article: bool,
    /// Whether to include a robots directive excluding this page from indexing.
    pub noindex: bool,
    /// Optional social image URL, alternative text, pixel width, pixel height and MIME type.
    pub image: Option<(&'a str, &'a str, usize, usize, &'a str)>,
}
impl Head<'_> {
    /// Generate the document head metadata and links to the resolved assets.
    pub fn render(&self, assets: &BTreeMap<String, String>) -> TrustedHtml {
        let mut s = String::from("<meta charset=\"utf-8\">\n");
        if let Some(csp) = self.csp {
            s.push_str(&format!(
                "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\n",
                escape(csp)
            ))
        }
        s.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\n");
        s.push_str(&format!(
            "<title>{}</title>\n<link rel=\"canonical\" href=\"{}\">\n",
            escape(self.title),
            escape(self.canonical)
        ));
        for (attr, key, val) in [
            ("name", "description", self.description),
            ("name", "author", self.author),
            (
                "name",
                "generator",
                concat!("Torchietto ", env!("CARGO_PKG_VERSION")),
            ),
            (
                "property",
                "og:type",
                if self.article { "article" } else { "website" },
            ),
            ("property", "og:title", self.social_title),
            ("property", "og:url", self.canonical),
            ("property", "og:site_name", self.sitename),
            ("property", "og:description", self.description),
            (
                "name",
                "twitter:card",
                if self.image.is_some() {
                    "summary_large_image"
                } else {
                    "summary"
                },
            ),
            ("name", "twitter:title", self.social_title),
            ("name", "twitter:description", self.description),
        ] {
            s.push_str(&format!(
                "<meta {attr}=\"{key}\" content=\"{}\">\n",
                escape(val)
            ))
        }
        if self.noindex {
            s.push_str("<meta name=\"robots\" content=\"noindex\">\n")
        }
        if let Some((url, alt, w, h, mime)) = self.image {
            for (key, v) in [
                ("og:image", url.into()),
                ("og:image:type", mime.into()),
                ("og:image:alt", alt.into()),
                ("og:image:width", w.to_string()),
                ("og:image:height", h.to_string()),
                ("twitter:image", url.into()),
                ("twitter:image:alt", alt.into()),
            ] {
                let attr = if key.starts_with("og:") {
                    "property"
                } else {
                    "name"
                };
                s.push_str(&format!(
                    "<meta {attr}=\"{key}\" content=\"{}\">\n",
                    escape(&v)
                ))
            }
        }
        for (key, preload) in [
            ("assets/fonts/torchietto-logo/torchietto-logo.woff2", true),
            (
                "assets/fonts/atkinson-hyperlegible-next/atkinson-hyperlegible-next-variable.woff2",
                assets.contains_key("site.css"),
            ),
        ] {
            if preload && let Some(url) = assets.get(key) {
                s.push_str(&format!(
                    r#"<link rel="preload" href="{}" as="font" type="font/woff2" crossorigin>"#,
                    escape(url)
                ));
                s.push('\n');
            }
        }
        for (key, mime) in [
            ("favicon.ico", "image/x-icon"),
            ("favicon.svg", "image/svg+xml"),
        ] {
            if let Some(url) = assets.get(key) {
                s.push_str(&format!(
                    "<link rel=\"icon\" href=\"{}\" type=\"{mime}\">\n",
                    escape(url)
                ));
            }
        }
        for key in [
            "theme.css",
            "site.css",
            "src/main.css",
            "theme.js",
            "site.js",
            "src/main.mjs",
        ] {
            if let Some(url) = assets.get(key) {
                let u = escape(url);
                let tag = if key.ends_with(".mjs") {
                    format!("<script type=\"module\" src=\"{u}\"></script>")
                } else if key == "theme.js" && self.bundled_theme_script {
                    // A parser-blocking script waits for the preceding stylesheets
                    // before choosing the initial theme. Author scripts run after parsing.
                    format!("<script src=\"{u}\"></script>")
                } else if key.ends_with(".js") {
                    format!("<script defer src=\"{u}\"></script>")
                } else {
                    format!("<link rel=\"stylesheet\" href=\"{u}\">")
                };
                s.push_str(&tag);
                s.push('\n')
            }
        }
        TrustedHtml(s)
    }
}

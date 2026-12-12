use crate::{
    Expr, Node, Theme, check_depth, parser,
    schema::{SCOPES, field_type},
    shell::{ShellInput, shell},
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt;
use torchietto_model::safe_file;

/// A template problem with its original source location.
#[derive(Debug)]
pub struct TemplateError {
    /// Source path relative to the theme directory.
    pub path: String,
    /// One-based line when the error belongs to a specific expression.
    pub line: Option<usize>,
    /// Explanation without the location prefix.
    pub detail: String,
}
impl TemplateError {
    pub(super) fn new(path: &str, line: Option<usize>, detail: String) -> Self {
        Self {
            path: path.into(),
            line,
            detail,
        }
    }
}
impl fmt::Display for TemplateError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.path)?;
        if let Some(line) = self.line {
            write!(out, ":{line}")?;
        }
        write!(out, ": {}", self.detail)
    }
}
impl core::error::Error for TemplateError {}

impl Theme {
    /// Compile the named template sources against the available asset keys.
    pub fn compile(
        sources: BTreeMap<String, String>,
        assets: &BTreeSet<String>,
    ) -> Result<Self, String> {
        Self::compile_detailed(sources, assets).map_err(|error| error.to_string())
    }

    /// Compile templates while retaining the path and position of any error.
    pub fn compile_detailed(
        sources: BTreeMap<String, String>,
        assets: &BTreeSet<String>,
    ) -> Result<Self, TemplateError> {
        let mut files = BTreeMap::new();
        for (path, source) in sources {
            let template = parser::parse(&path, source)?;
            files.insert(path, template);
        }
        let theme = Self { files };
        for (path, t) in &theme.files {
            if !SCOPES.iter().any(|(s, _)| *s == t.scope)
                || (!path.starts_with("partials/") && t.scope != "root")
            {
                return Err(TemplateError::new(
                    path,
                    None,
                    format!("invalid template scope '{}'", t.scope),
                ));
            }
            if path == "layout.html"
                && (!shell(&t.source, ShellInput::Template)
                    || t.nodes
                        .iter()
                        .filter(|n| matches!(&n.expr,Expr::Field(s) if s=="head"))
                        .count()
                        != 1)
            {
                return Err(TemplateError::new(
                    path,
                    None,
                    "place exactly one unconditional {{head}} inside <head>".into(),
                ));
            }
            theme.validate_nodes(path, &t.nodes, &t.scope, assets, 0)?;
        }
        let mut heights = BTreeMap::new();
        for path in theme.files.keys() {
            theme.include_height(path, &mut Vec::new(), &mut heights)?;
        }
        Ok(theme)
    }
    fn include_height<'a>(
        &'a self,
        path: &'a str,
        stack: &mut Vec<&'a str>,
        heights: &mut BTreeMap<&'a str, usize>,
    ) -> Result<usize, TemplateError> {
        // A shared subtree may be reached again through a longer chain.
        let cached = heights.get(path).copied();
        if stack.contains(&path) || check_depth(stack.len() + cached.unwrap_or(1)).is_err() {
            return Err(TemplateError::new(
                path,
                None,
                format!(
                    "recursive or over-deep partial chain {}",
                    stack.join(" -> ")
                ),
            ));
        }
        if let Some(height) = cached {
            return Ok(height);
        }
        let mut height = 1;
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
            let child = self.include_height(p, stack, heights).map_err(|error| {
                if error.line.is_some() {
                    error
                } else {
                    TemplateError::new(path, Some(line), error.to_string())
                }
            })?;
            height = height.max(1 + child);
        }
        stack.pop();
        heights.insert(path, height);
        Ok(height)
    }
    fn validate_nodes(
        &self,
        path: &str,
        ns: &[Node],
        scope: &str,
        assets: &BTreeSet<String>,
        depth: usize,
    ) -> Result<(), TemplateError> {
        for n in ns {
            let err = |s: &str| TemplateError::new(path, Some(n.line), s.into());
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
}

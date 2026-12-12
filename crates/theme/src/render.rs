use crate::{
    Expr, Node, TemplateError, Theme, TrustedHtml, Value, check_depth, escape,
    shell::{ShellInput, shell},
};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
};

impl Theme {
    /// Render a named template using the supplied data and resolved asset URLs.
    pub fn render(
        &self,
        path: &str,
        data: &Value,
        assets: &BTreeMap<String, String>,
    ) -> Result<TrustedHtml, String> {
        self.render_detailed(path, data, assets)
            .map_err(|error| error.to_string())
    }

    /// Render a template and identify the innermost source of a rendering failure.
    pub fn render_detailed(
        &self,
        path: &str,
        data: &Value,
        assets: &BTreeMap<String, String>,
    ) -> Result<TrustedHtml, TemplateError> {
        let t = self
            .files
            .get(path)
            .ok_or_else(|| TemplateError::new(path, None, format!("unknown template '{path}'")))?;
        let mut out = String::new();
        self.output(path, &t.nodes, data, assets, &mut out, 1)?;
        Ok(TrustedHtml(out))
    }
    fn output(
        &self,
        path: &str,
        ns: &[Node],
        data: &Value,
        assets: &BTreeMap<String, String>,
        out: &mut String,
        depth: usize,
    ) -> Result<(), TemplateError> {
        check_depth(depth).map_err(|message| TemplateError::new(path, None, message.into()))?;
        for n in ns {
            match &n.expr {
                Expr::Literal(s) => out.push_str(s),
                Expr::Field(p) if p == "head" && !shell(out, ShellInput::RenderedPrefix) => {
                    return Err(TemplateError::new(
                        path,
                        Some(n.line),
                        "place {{head}} inside <head> before body content".into(),
                    ));
                }
                Expr::Field(p) => match data.field(p) {
                    Value::Text(s) => out.push_str(&escape(s)),
                    Value::Number(n) => out.push_str(&n.to_string()),
                    Value::Html(h) => out.push_str(h.as_str()),
                    _ => {}
                },
                Expr::Include(p) => {
                    self.output(p, &self.files[p].nodes, data, assets, out, depth + 1)?
                }
                Expr::Asset(p) => out.push_str(&escape(assets.get(p).ok_or_else(|| {
                    TemplateError::new(path, Some(n.line), format!("missing asset '{p}'"))
                })?)),
                Expr::If(p, a, b) => self.output(
                    path,
                    if data.field(p).truth() { a } else { b },
                    data,
                    assets,
                    out,
                    depth,
                )?,
                Expr::With(p, v) => {
                    let item = data.field(p);
                    if item.truth() {
                        self.output(path, v, item, assets, out, depth)?
                    }
                }
                Expr::Each(p, v) => {
                    if let Value::List(items) = data.field(p) {
                        for item in items.iter() {
                            self.output(path, v, item, assets, out, depth)?
                        }
                    }
                }
            }
            if out.len() > 5_242_880 {
                return Err(TemplateError::new(
                    path,
                    Some(n.line),
                    "rendered page exceeds 5 MiB".into(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;

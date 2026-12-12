use crate::{
    Expr, MAX_TEMPLATES, Node, Theme, TrustedHtml, Value, escape,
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
        let t = self
            .files
            .get(path)
            .ok_or_else(|| format!("unknown template '{path}'"))?;
        let mut out = String::new();
        self.output(&t.nodes, data, assets, &mut out, 1)?;
        Ok(TrustedHtml(out))
    }
    fn output(
        &self,
        ns: &[Node],
        data: &Value,
        assets: &BTreeMap<String, String>,
        out: &mut String,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_TEMPLATES {
            return Err("partial chain exceeds 32 templates".into());
        }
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
                Expr::Include(p) => {
                    self.output(&self.files[p].nodes, data, assets, out, depth + 1)?
                }
                Expr::Asset(p) => out.push_str(&escape(
                    assets
                        .get(p)
                        .ok_or_else(|| format!("missing asset '{p}'"))?,
                )),
                Expr::If(p, a, b) => self.output(
                    if data.field(p).truth() { a } else { b },
                    data,
                    assets,
                    out,
                    depth,
                )?,
                Expr::With(p, v) => {
                    let item = data.field(p);
                    if item.truth() {
                        self.output(v, item, assets, out, depth)?
                    }
                }
                Expr::Each(p, v) => {
                    if let Value::List(items) = data.field(p) {
                        for item in items.iter() {
                            self.output(v, item, assets, out, depth)?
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

#[cfg(test)]
#[test]
fn rejects_excessive_depth_even_when_rendering_directly() {
    let theme = Theme {
        files: BTreeMap::new(),
    };
    assert!(
        theme
            .output(
                &[],
                &Value::Empty,
                &BTreeMap::new(),
                &mut String::new(),
                MAX_TEMPLATES + 1
            )
            .is_err()
    );
}

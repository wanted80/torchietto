use alloc::{format, string::String};
use torchietto_model::markdown::{Block, Document, Inline};

/// Only engine rendering operations construct raw HTML.
/// ```compile_fail
/// use torchietto_theme::TrustedHtml;
/// let html: TrustedHtml = String::from("<script>").into();
/// ```
#[derive(Debug, Default)]
pub struct TrustedHtml(pub(crate) String);
impl TrustedHtml {
    /// Borrow the rendered HTML fragment.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
/// Escape author text for HTML text nodes and quoted attributes.
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}
/// Render a document with deployment-aware links and an offset for heading levels.
pub fn markdown(doc: &Document, base: &str, route: &str, heading_offset: u8) -> TrustedHtml {
    fn nodes(ns: &[Inline], base: &str, route: &str, out: &mut String) {
        for n in ns {
            match n {
                Inline::Text(s) => out.push_str(&escape(s)),
                Inline::Code(s) => out.push_str(&format!("<code>{}</code>", escape(s))),
                Inline::Link { label, target, .. } => {
                    let href = if target.starts_with('/') {
                        format!("{base}{target}")
                    } else if route.is_empty() || torchietto_model::http_url_parts(target).is_some()
                    {
                        target.clone()
                    } else {
                        format!("{base}{route}{target}")
                    };
                    out.push_str(&format!("<a href=\"{}\">", escape(&href)));
                    nodes(label, base, route, out);
                    out.push_str("</a>");
                }
                Inline::Emphasis(v) | Inline::Strong(v) | Inline::Strike(v) => {
                    let tag = match n {
                        Inline::Strong(_) => "strong",
                        Inline::Strike(_) => "s",
                        _ => "em",
                    };
                    out.push_str(&format!("<{tag}>"));
                    nodes(v, base, route, out);
                    out.push_str(&format!("</{tag}>"));
                }
            }
        }
    }
    let mut out = String::new();
    for b in &doc.blocks {
        match b {
            Block::Break => out.push_str("<hr>"),
            Block::Code(lang, s) => {
                out.push_str("<pre><code");
                if !lang.is_empty() {
                    out.push_str(&format!(" class=\"language-{}\"", escape(lang)))
                }
                out.push('>');
                out.push_str(&escape(s));
                out.push_str("</code></pre>")
            }
            Block::Heading(_, v) | Block::Paragraph(v) => {
                let tag = match b {
                    Block::Heading(n, _) => format!("h{}", n.saturating_add(heading_offset)),
                    _ => String::from("p"),
                };
                out.push_str(&format!("<{tag}>"));
                nodes(v, base, route, &mut out);
                out.push_str(&format!("</{tag}>"))
            }
            Block::List(ord, items) => {
                let tag = if *ord { "ol" } else { "ul" };
                out.push_str(&format!("<{tag}>\n"));
                for item in items {
                    out.push_str("<li>");
                    nodes(item, base, route, &mut out);
                    out.push_str("</li>\n")
                }
                out.push_str(&format!("</{tag}>"))
            }
        }
        out.push('\n')
    }
    TrustedHtml(out)
}

#[cfg(test)]
#[path = "tests/html.rs"]
mod tests;

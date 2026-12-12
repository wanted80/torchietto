use alloc::{borrow::Cow, collections::BTreeMap, format, string::String, vec::Vec};
use core::fmt::Write;
use extended_model::{Alignment, Block, Document, Inline, List, Table};
use torchietto_model::markdown::{self as model, extended as extended_model};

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
/// Render an original Markdown document with deployment-aware links and an offset for heading levels.
pub fn markdown(doc: &model::Document, base: &str, route: &str, heading_offset: u8) -> TrustedHtml {
    fn nodes(ns: &[model::Inline], base: &str, route: &str, out: &mut String) {
        for n in ns {
            match n {
                model::Inline::Text(s) => out.push_str(&escape(s)),
                model::Inline::Code(s) => out.push_str(&format!("<code>{}</code>", escape(s))),
                model::Inline::Link { label, target, .. } => {
                    let href = document_url(target, base, route);
                    out.push_str(&format!("<a href=\"{}\">", escape(&href)));
                    nodes(label, base, route, out);
                    out.push_str("</a>");
                }
                model::Inline::Emphasis(v)
                | model::Inline::Strong(v)
                | model::Inline::Strike(v) => {
                    let tag = match n {
                        model::Inline::Strong(_) => "strong",
                        model::Inline::Strike(_) => "s",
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
            model::Block::Break => out.push_str("<hr>"),
            model::Block::Code(lang, s) => {
                out.push_str("<pre><code");
                if !lang.is_empty() {
                    out.push_str(&format!(" class=\"language-{}\"", escape(lang)))
                }
                out.push('>');
                out.push_str(&escape(s));
                out.push_str("</code></pre>")
            }
            model::Block::Heading(_, v) | model::Block::Paragraph(v) => {
                let tag = match b {
                    model::Block::Heading(n, _) => format!("h{}", n.saturating_add(heading_offset)),
                    _ => String::from("p"),
                };
                out.push_str(&format!("<{tag}>"));
                nodes(v, base, route, &mut out);
                out.push_str(&format!("</{tag}>"))
            }
            model::Block::List(ord, items) => {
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

/// Render a document with deployment-aware URLs and an offset for heading levels.
pub fn extended_markdown(
    doc: &Document,
    base: &str,
    route: &str,
    heading_offset: u8,
) -> TrustedHtml {
    render_markdown(doc, base, route, heading_offset, None)
}

/// A labeled section in a rendered document, in reading order.
pub struct Heading {
    /// Fragment identifier on the corresponding heading element.
    pub id: String,
    /// Plain text suitable for a navigation link.
    pub label: String,
    /// Markdown heading level, before the presentation offset.
    pub level: u8,
}

/// Render Markdown with text-derived heading IDs and collect their navigation labels.
/// Supply a distinct prefix for each item that can appear in the same archive.
pub fn indexed_markdown(
    doc: &Document,
    base: &str,
    route: &str,
    heading_offset: u8,
    prefix: &str,
) -> (TrustedHtml, Vec<Heading>) {
    let mut headings = Vec::new();
    let html = render_markdown(
        doc,
        base,
        route,
        heading_offset,
        Some((prefix, &mut headings)),
    );
    (html, headings)
}

fn render_markdown(
    doc: &Document,
    base: &str,
    route: &str,
    heading_offset: u8,
    index: Option<(&str, &mut Vec<Heading>)>,
) -> TrustedHtml {
    let mut renderer = MarkdownRenderer {
        base,
        route,
        heading_offset,
        index,
        heading_counts: BTreeMap::new(),
        out: String::new(),
    };
    renderer.blocks(&doc.blocks);
    TrustedHtml(renderer.out)
}

fn document_url<'a>(target: &'a str, base: &str, route: &str) -> Cow<'a, str> {
    if target.starts_with('/') {
        format!("{base}{target}").into()
    } else if route.is_empty() || torchietto_model::http_url_parts(target).is_some() {
        target.into()
    } else {
        format!("{base}{route}{target}").into()
    }
}

fn heading_id(prefix: &str, label: &str, counts: &mut BTreeMap<String, usize>) -> String {
    let slug = torchietto_model::tag_slug(label)
        .ok()
        .filter(|slug| slug.chars().any(char::is_alphanumeric))
        .unwrap_or_else(|| {
            // Preserve distinct symbol-only labels, including emoji.
            let mut symbols = String::new();
            for symbol in label.chars() {
                let _ = write!(symbols, "_{:x}", u32::from(symbol));
            }
            symbols
        });
    // Double hyphens separate the item, heading text and optional occurrence number.
    let mut id = format!("{prefix}--{slug}");
    let count = counts.entry(slug).or_default();
    *count += 1;
    if *count > 1 {
        let _ = write!(id, "--{count}");
    }
    id
}

struct MarkdownRenderer<'a> {
    base: &'a str,
    route: &'a str,
    heading_offset: u8,
    index: Option<(&'a str, &'a mut Vec<Heading>)>,
    heading_counts: BTreeMap<String, usize>,
    out: String,
}

impl MarkdownRenderer<'_> {
    fn title(&mut self, title: Option<&str>) {
        if let Some(title) = title {
            self.out.push_str(&format!(" title=\"{}\"", escape(title)));
        }
    }

    fn inlines(&mut self, nodes: &[Inline]) {
        for node in nodes {
            match node {
                Inline::Text(text) => self.out.push_str(&escape(text)),
                Inline::Code(text) => self.out.push_str(&format!("<code>{}</code>", escape(text))),
                Inline::HardBreak => self.out.push_str("<br>\n"),
                Inline::Link {
                    label,
                    target,
                    title,
                    ..
                } => {
                    let href = escape(&document_url(target.as_str(), self.base, self.route));
                    self.out.push_str(&format!("<a href=\"{href}\""));
                    self.title(title.as_deref());
                    self.out.push('>');
                    self.inlines(label);
                    self.out.push_str("</a>");
                }
                Inline::Image {
                    alt, source, title, ..
                } => {
                    let src = escape(&document_url(source.as_str(), self.base, self.route));
                    self.out
                        .push_str(&format!("<img src=\"{src}\" alt=\"{}\"", escape(alt)));
                    self.title(title.as_deref());
                    self.out.push('>');
                }
                Inline::Emphasis(content) | Inline::Strong(content) | Inline::Strike(content) => {
                    let tag = match node {
                        Inline::Strong(_) => "strong",
                        Inline::Strike(_) => "s",
                        _ => "em",
                    };
                    self.inline_element(tag, content);
                }
            }
        }
    }

    fn inline_element(&mut self, tag: &str, content: &[Inline]) {
        self.out.push_str(&format!("<{tag}>"));
        self.inlines(content);
        self.out.push_str(&format!("</{tag}>"));
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block, false);
            self.out.push('\n');
        }
    }

    fn block(&mut self, block: &Block, tight: bool) {
        match block {
            Block::Break => self.out.push_str("<hr>"),
            Block::Code(lang, text) => {
                self.out.push_str("<pre><code");
                if !lang.is_empty() {
                    self.out
                        .push_str(&format!(" class=\"language-{}\"", escape(lang)));
                }
                self.out.push('>');
                self.out.push_str(&escape(text));
                self.out.push_str("</code></pre>");
            }
            Block::Paragraph(content) => {
                if standalone_image(content) {
                    self.out.push_str("<figure class=\"prose-media\">");
                    self.inlines(content);
                    self.out.push_str("</figure>");
                } else if tight {
                    self.inlines(content);
                } else {
                    self.inline_element("p", content);
                }
            }
            Block::Heading(level, text) => {
                let tag = format!("h{}", level.saturating_add(self.heading_offset));
                if let Some((prefix, headings)) = &mut self.index {
                    let label = extended_model::plain_text(text);
                    if !label.is_empty() {
                        let id = heading_id(prefix, &label, &mut self.heading_counts);
                        self.out
                            .push_str(&format!("<{tag} id=\"{}\" tabindex=\"-1\">", escape(&id)));
                        headings.push(Heading {
                            id,
                            label,
                            level: *level,
                        });
                        self.inlines(text);
                        self.out.push_str(&format!("</{tag}>"));
                        return;
                    }
                }
                self.inline_element(&tag, text);
            }
            Block::Quote(children) => {
                self.out.push_str("<blockquote>\n");
                self.blocks(children);
                self.out.push_str("</blockquote>");
            }
            Block::List(list) => self.list(list),
            Block::Table(table) => self.table(table),
        }
    }

    fn list(&mut self, list: &List) {
        let tag = if let Some(start) = list.start {
            if start == 1 {
                self.out.push_str("<ol>\n");
            } else {
                self.out.push_str(&format!("<ol start=\"{start}\">\n"));
            }
            "ol"
        } else {
            self.out.push_str("<ul>\n");
            "ul"
        };
        for item in &list.items {
            if let Some(checked) = item.checked {
                self.out.push_str(concat!(
                    "<li class=\"prose-task\"><div class=\"prose-task-body\">",
                    "<input type=\"checkbox\" disabled aria-label=\"Task status\"",
                ));
                if checked {
                    self.out.push_str(" checked");
                }
                self.out.push_str("><div>");
            } else {
                self.out.push_str("<li>");
            }
            for (index, block) in item.blocks.iter().enumerate() {
                if index > 0 {
                    self.out.push('\n');
                }
                self.block(block, list.tight);
            }
            if item.checked.is_some() {
                self.out.push_str("</div></div>");
            }
            self.out.push_str("</li>\n");
        }
        self.out.push_str(&format!("</{tag}>"));
    }

    fn table(&mut self, table: &Table) {
        self.out
            .push_str("<div class=\"prose-table\" tabindex=\"0\"><table>\n<thead>\n");
        self.table_row(&table.header, &table.alignments, "th");
        self.out.push_str("</thead>\n");
        if !table.rows.is_empty() {
            self.out.push_str("<tbody>\n");
            for row in &table.rows {
                self.table_row(row, &table.alignments, "td");
            }
            self.out.push_str("</tbody>\n");
        }
        self.out.push_str("</table></div>");
    }

    fn table_row(
        &mut self,
        cells: &[alloc::vec::Vec<Inline>],
        alignments: &[Alignment],
        tag: &str,
    ) {
        self.out.push_str("<tr>");
        for (index, alignment) in alignments.iter().enumerate() {
            self.out.push_str(&format!("<{tag}"));
            if tag == "th" {
                self.out.push_str(" scope=\"col\"");
            }
            let class = match alignment {
                Alignment::Default => "",
                Alignment::Left => "left",
                Alignment::Center => "center",
                Alignment::Right => "right",
            };
            if !class.is_empty() {
                self.out.push_str(&format!(" class=\"align-{class}\""));
            }
            self.out.push('>');
            if let Some(cell) = cells.get(index) {
                self.inlines(cell);
            }
            self.out.push_str(&format!("</{tag}>"));
        }
        self.out.push_str("</tr>\n");
    }
}

fn standalone_image(content: &[Inline]) -> bool {
    let mut visible = content
        .iter()
        .filter(|node| !matches!(node, Inline::Text(text) if text.trim().is_empty()));
    let image = match visible.next() {
        Some(Inline::Image { .. }) => true,
        Some(Inline::Link { label, .. }) => matches!(label.as_slice(), [Inline::Image { .. }]),
        _ => false,
    };
    image && visible.next().is_none()
}

#[cfg(test)]
#[path = "tests/html.rs"]
mod tests;

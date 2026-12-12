//! Portable template compiler, type contracts and escaping renderer.
#![no_std]
extern crate alloc;
mod compiler;
mod head;
mod html;
mod parser;
mod render;
mod schema;
mod shell;
mod value;
use alloc::{collections::BTreeMap, string::String, vec::Vec};
pub use compiler::TemplateError;
pub use head::Head;
pub use html::{Heading, TrustedHtml, escape, extended_markdown, indexed_markdown, markdown};
pub use schema::{CLASS_HOOKS, fields};
use torchietto_model::json::{Json, strings};
pub use value::{Value, record};

const MAX_TEMPLATES: usize = 32;

fn check_depth(depth: usize) -> Result<(), &'static str> {
    if depth > MAX_TEMPLATES {
        return Err("partial chain exceeds 32 templates");
    }
    Ok(())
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
impl Theme {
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
}

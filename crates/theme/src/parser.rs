use crate::{Expr, Node, Template, TemplateError};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

pub(super) fn parse(path: &str, source: String) -> Result<Template, TemplateError> {
    let at = |(line, detail)| TemplateError::new(path, Some(line), detail);
    let ts = tokens(&source).map_err(at)?;
    let scope = ts
        .iter()
        .find(|t| t.tag || !t.s.trim().is_empty())
        .and_then(|t| t.s.strip_prefix("! scope "))
        .unwrap_or("root")
        .trim()
        .to_string();
    let (nodes, end, line) = nodes(&mut ts.iter(), 0).map_err(at)?;
    if !end.is_empty() {
        return Err(at((line, format!("unexpected {end}"))));
    }
    Ok(Template {
        scope,
        nodes,
        source,
    })
}

#[derive(Clone, Copy)]
struct Token<'a> {
    s: &'a str,
    line: usize,
    tag: bool,
}
fn tokens(source: &str) -> Result<Vec<Token<'_>>, (usize, String)> {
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
            .ok_or_else(|| (line, "unterminated placeholder".into()))?;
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
) -> Result<(Vec<Node>, &'a str, usize), (usize, String)> {
    let mut list = Vec::new();
    while let Some(t) = input.next() {
        let s = t.s;
        let expr = if !t.tag {
            Expr::Literal(s.into())
        } else if s.starts_with('!') {
            continue;
        } else if s.starts_with('/') || s == "else" {
            return Ok((list, s, t.line));
        } else if let Some(block) = s.strip_prefix('#') {
            if depth >= 32 {
                return Err((t.line, "template nesting exceeds 32".into()));
            }
            let (kind, path) = block
                .split_once(' ')
                .ok_or_else(|| (t.line, "expected a block field".into()))?;
            let (body, mut end, _) = nodes(input, depth + 1)?;
            let mut other = Vec::new();
            if kind == "if" && end == "else" {
                (other, end, _) = nodes(input, depth + 1)?
            }
            if end.strip_prefix('/') != Some(kind) {
                return Err((t.line, format!("expected {{{{/{kind}}}}}")));
            }
            match kind {
                "each" => Expr::Each(path.trim().into(), body),
                "if" => Expr::If(path.trim().into(), body, other),
                "with" => Expr::With(path.trim().into(), body),
                _ => return Err((t.line, format!("unknown block {kind}"))),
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
    Ok((list, "", 0))
}

pub(super) fn head_count(source: &str) -> usize {
    tokens(source).map_or(0, |ts| ts.iter().filter(|t| t.tag && t.s == "head").count())
}

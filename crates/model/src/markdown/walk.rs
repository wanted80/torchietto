//! Read both public inline trees in source order without copying their contents.
//! A link is visited before its label, so an image inside a link is still
//! visible to image validation. Style wrappers count as nodes but add no text.
use super::{Inline, extended};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Link,
    Image,
}

pub(super) enum View<'a, N> {
    Text(&'a str),
    Style(&'a [N]),
    Link(&'a [N], &'a str, usize),
    Image(&'a str, &'a str, usize),
}

pub(super) trait Node: Sized {
    fn view(&self) -> View<'_, Self>;
}

impl Node for Inline {
    fn view(&self) -> View<'_, Self> {
        match self {
            Self::Text(s) | Self::Code(s) => View::Text(s),
            Self::Strong(v) | Self::Emphasis(v) | Self::Strike(v) => View::Style(v),
            Self::Link {
                label,
                target,
                line,
            } => View::Link(label, target, *line),
        }
    }
}

impl Node for extended::Inline {
    fn view(&self) -> View<'_, Self> {
        match self {
            Self::Text(s) | Self::Code(s) => View::Text(s),
            Self::HardBreak => View::Text(" "),
            Self::Strong(v) | Self::Emphasis(v) | Self::Strike(v) => View::Style(v),
            Self::Link {
                label,
                target,
                line,
                ..
            } => View::Link(label, target.as_str(), *line),
            Self::Image {
                alt, source, line, ..
            } => View::Image(alt, source.as_str(), *line),
        }
    }
}

fn visit<'a, N: Node>(nodes: &'a [N], visitor: &mut impl FnMut(&View<'a, N>)) {
    for node in nodes {
        let view = node.view();
        visitor(&view);
        if let View::Style(children) | View::Link(children, ..) = view {
            visit(children, visitor);
        }
    }
}

pub(super) fn count(nodes: &[impl Node]) -> usize {
    let mut total = 0;
    visit(nodes, &mut |_| total += 1);
    total
}

pub(super) fn plain_text(nodes: &[impl Node]) -> String {
    let mut text = String::new();
    visit(nodes, &mut |node| {
        if let View::Text(s) | View::Image(s, ..) = node {
            text.push_str(s);
        }
    });
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn targets<'a>(nodes: &'a [impl Node], kind: Target, out: &mut Vec<(&'a str, usize)>) {
    visit(nodes, &mut |node| match (kind, node) {
        (Target::Link, View::Link(_, url, line)) | (Target::Image, View::Image(_, url, line)) => {
            out.push((*url, *line))
        }
        _ => {}
    });
}

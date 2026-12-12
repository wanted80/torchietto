//! Build the template data for tags, item summaries and detail pages.
use crate::catalog::Item;
use std::collections::BTreeMap;
use torchietto_model::{ContentKind, Tag};
use torchietto_theme::{Value, extended_markdown, indexed_markdown, record};

pub(super) fn tag_view(tag: &Tag, count: usize, base: &str) -> Value {
    let label = tag.label();
    let unit = if count == 1 { "article" } else { "articles" };
    record([
        ("slug", tag.slug().into()),
        ("label", label.into()),
        (
            "accessible_label",
            format!("{label}, {count} {unit}").into(),
        ),
        ("count", count.into()),
        ("url", format!("{base}{}", tag.route().as_str()).into()),
    ])
}
pub(super) fn date_label(date: &str) -> String {
    let Some((year, rest)) = date.split_once('-') else {
        return String::new();
    };
    let Some((month, day)) = rest.split_once('-') else {
        return String::new();
    };
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| months.get(n))
        .copied()
        .unwrap_or("");
    format!("{month} {}, {year}", day.trim_start_matches('0'))
}
pub(super) enum ItemLayout<'a> {
    Detail(Option<&'a str>),
    Featured,
}

pub(super) fn item_view(
    i: &Item,
    base: &str,
    counts: &BTreeMap<&str, usize>,
    layout: ItemLayout<'_>,
) -> Value {
    let url = format!("{base}{}", i.route.as_str());
    let (document, headings, heading_menu) = match layout {
        ItemLayout::Detail(menu) => {
            let kind = match i.kind.content_kind() {
                ContentKind::Page => "page",
                ContentKind::Article => "article",
            };
            let prefix = format!("{kind}-{}", i.slug.as_str());
            let (document, headings) = indexed_markdown(&i.doc, base, i.route.as_str(), 1, &prefix);
            (
                document,
                if menu.is_some() { headings } else { Vec::new() },
                menu,
            )
        }
        ItemLayout::Featured => (
            extended_markdown(&i.doc, base, i.route.as_str(), 2),
            Vec::new(),
            None,
        ),
    };
    let headings = headings
        .into_iter()
        .map(|h| {
            record([
                ("id", h.id.into()),
                ("label", h.label.into()),
                ("level", usize::from(h.level).into()),
            ])
        })
        .collect::<Vec<_>>();
    let cover = i
        .cover
        .as_ref()
        .map(|c| {
            record([
                ("url", format!("{url}{}", c.file).into()),
                ("alt", c.alt.as_str().into()),
                ("width", c.width.into()),
                ("height", c.height.into()),
            ])
        })
        .unwrap_or_default();
    let tags = i
        .tags
        .iter()
        .map(|s| tag_view(s, counts.get(s.slug()).copied().unwrap_or(0), base))
        .collect::<Vec<_>>();
    record([
        ("title", i.title.as_str().into()),
        ("description", i.description.as_str().into()),
        ("date", i.kind.date().map_or("", |d| d.as_str()).into()),
        (
            "date_label",
            i.kind
                .date()
                .map(|d| date_label(d.as_str()))
                .unwrap_or_default()
                .into(),
        ),
        ("slug", i.slug.as_str().into()),
        ("url", url.into()),
        ("cover", cover),
        ("tags", tags.into()),
        ("document", document.into()),
        ("headings", headings.into()),
        ("heading_menu_side", heading_menu.unwrap_or_default().into()),
    ])
}

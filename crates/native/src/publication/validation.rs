//! Check portable path collisions and resolve all references against actual outputs.
use super::PublicationPath;
use crate::{
    catalog::{Catalog, Config},
    diagnostic::Diagnostic,
    fsutil::Result,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use torchietto_model::{encoded_path, normalized_path};

pub(super) fn check<'a>(
    paths: impl Iterator<Item = &'a PublicationPath>,
    catalog: &Catalog,
    config: &Config,
) -> Result<()> {
    let mut targets = BTreeSet::new();
    let mut portable = BTreeMap::new();
    for path in paths {
        let name = path.as_str();
        for end in name
            .match_indices('/')
            .map(|(i, _)| i)
            .chain(std::iter::once(name.len()))
        {
            let component_path = &name[..end];
            let is_file = end == name.len();
            if let Some((previous, was_file)) = portable.insert(
                crate::unicode_path::comparison_key(component_path),
                (component_path, is_file),
            ) && (previous != component_path || was_file != is_file)
            {
                return Err(format!(
                    "output path collision at '{previous}' and '{component_path}' (from '{name}')"
                )
                .into());
            }
        }
        let url = format!("/{}", encoded_path(name));
        if let Some(dir) = url.strip_suffix("/index.html") {
            targets.insert(format!("{dir}/"));
        }
        targets.insert(url);
    }
    for i in catalog.articles.iter().chain(&catalog.pages) {
        for (kind, references) in [("link", i.doc.links()), ("image", i.doc.images())] {
            for (target, line) in references {
                validate_reference(target, i.route.as_str(), config, &targets, kind)
                    .map_err(|e| Diagnostic::at_line(&i.source, line, e))?;
            }
        }
    }
    Ok(())
}
fn validate_reference(
    target: &str,
    route: &str,
    c: &Config,
    targets: &BTreeSet<String>,
    kind: &str,
) -> Result<()> {
    let t = target.split(['?', '#']).next().unwrap_or("");
    if t.is_empty() {
        return Ok(());
    }
    let logical = if let Some((scheme, rest)) = torchietto_model::http_url_parts(t) {
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let origin = c.url.origin();
        let site = torchietto_model::authority(origin.trim_start_matches("https://"), 443);
        let host = host.rsplit('@').next().unwrap_or(host);
        let target = torchietto_model::authority(host, 443);
        if !scheme.eq_ignore_ascii_case("https")
            || !site
                .zip(target)
                .is_some_and(|((a, ap), (b, bp))| a.eq_ignore_ascii_case(b) && ap == bp)
        {
            return Ok(());
        }
        let path = if path.is_empty() { "/" } else { path };
        let base = normalized_path(c.url.base())?;
        let base = base.trim_end_matches('/');
        let origin_path = normalized_path(path)?;
        if let Some(raw) = path
            .strip_prefix(c.url.base())
            .filter(|s| s.starts_with('/'))
        {
            normalized_path(raw)?;
        }
        let Some(trimmed) = origin_path
            .strip_prefix(base)
            .filter(|s| s.is_empty() || s.starts_with('/'))
        else {
            return Ok(());
        };
        trimmed.to_owned()
    } else if t.starts_with('/') {
        t.into()
    } else {
        format!("{route}{t}")
    };
    let norm = normalized_path(&logical)?;
    if !targets.contains(&norm)
        || (kind == "image"
            && (norm.ends_with('/')
                || Path::new(&norm)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))))
    {
        return Err(format!("unresolved internal {kind} '{target}' ({norm})").into());
    }
    Ok(())
}

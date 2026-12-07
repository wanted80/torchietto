//! Compile first-party browser assets into one content-versioned directory.
//! Keeping the relative layout intact preserves ES module cycles, dynamic
//! imports, workers, and resources located with import.meta.url.
use crate::{
    assets::{Blob, minify},
    css,
    diagnostic::Diagnostic,
    fingerprint,
    fsutil::{self, Result},
};
use std::{collections::BTreeMap, path::Path};

pub(crate) fn compile(root: &Path) -> Result<Vec<(String, String, Blob)>> {
    let dir = fsutil::path(root, "site/src")?;
    if !fsutil::at(&dir, dir.try_exists())? {
        return Ok(Vec::new());
    }
    let mut files = BTreeMap::new();
    for name in fsutil::walk(&dir)? {
        if name.split('/').any(|part| part.starts_with('.')) {
            return Err(Diagnostic::at(
                format_args!("site/src/{name}"),
                "hidden files do not belong in public assets",
            ));
        }
        let blob = Blob::file(dir.join(&name))?;
        files.insert(name, blob);
    }
    if files.contains_key("main.css") {
        let css = css::bundle(&files)?;
        files.insert("main.css".into(), Blob::Bytes(minify(&css).into_bytes()));
    }
    let mut manifest = Vec::new();
    for (name, blob) in &files {
        manifest.extend_from_slice(name.as_bytes());
        manifest.push(0);
        manifest.extend_from_slice(&blob.len().to_le_bytes());
        manifest.extend_from_slice(&blob.digest().to_le_bytes());
    }
    let version = fingerprint::hash(&manifest);
    Ok(files
        .into_iter()
        .map(|(name, blob)| {
            (
                format!("src/{name}"),
                format!("assets/build/{version:016x}/{name}"),
                blob,
            )
        })
        .collect())
}

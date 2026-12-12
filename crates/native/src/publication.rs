//! Assemble a checked publication before handing it to preview or disk activation.
mod activation;
mod render;
mod validation;
mod views;
use crate::{
    assets::{Assets, Blob},
    catalog::{Catalog, Config},
    diagnostic::Diagnostic,
    fsutil::{Result, at},
};
pub(crate) use activation::build;
pub use activation::publish;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use torchietto_model::{
    json::{Json, object},
    safe_file,
};

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct PublicationPath(String);
impl PublicationPath {
    fn parse(name: String) -> Result<Self> {
        if !safe_file(&name) {
            return Err(format!("nonportable output path: {name}").into());
        }
        Ok(Self(name))
    }
    fn as_str(&self) -> &str {
        &self.0
    }
}

/// A checked snapshot. Only `validate` constructs publications.
/// ```compile_fail
/// use torchietto_native::publish;
/// publish(std::path::Path::new("site/config.toml"));
/// ```
pub struct Publication {
    root: PathBuf,
    files: BTreeMap<PublicationPath, Blob>,
    counts: Json,
    pub(crate) base: String,
}
impl Publication {
    /// Return the validated article, page, tag and asset counts.
    pub fn counts(&self) -> &Json {
        &self.counts
    }
    pub(super) fn into_preview_files(self) -> (String, impl Iterator<Item = (String, Blob)>) {
        (
            self.base,
            self.files.into_iter().map(|(name, data)| (name.0, data)),
        )
    }
    /// Count all files that will be written during publication.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}
#[derive(Default)]
struct Outputs {
    files: BTreeMap<PublicationPath, Blob>,
    bytes: u64,
}
impl Outputs {
    fn insert(&mut self, name: String, data: Blob) -> Result<()> {
        let name = PublicationPath::parse(name)?;
        let bytes = self.bytes.saturating_add(data.len());
        if bytes > 1_073_741_824 {
            return Err("publication exceeds 1 GiB".into());
        }
        match self.files.entry(name) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                Err(format!("output collision at {}", entry.key().as_str()).into())
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                self.bytes = bytes;
                entry.insert(data);
                Ok(())
            }
        }
    }
}
/// Read and validate a site, preparing its publication without writing output.
pub fn validate(root: &Path) -> std::result::Result<Publication, String> {
    validate_site(root).map_err(Diagnostic::into_message)
}

pub(crate) fn validate_site(root: &Path) -> Result<Publication> {
    let root = at(root, root.canonicalize())?;
    let config = Config::load(&root)?;
    let mut catalog = Catalog::load(&root)?;
    let assets = Assets::load(Some(&root), config.url.base())?;
    let asset_count = catalog.attachments.len() + assets.files.len();
    let mut outputs = Outputs::default();
    for (name, data) in std::mem::take(&mut catalog.attachments) {
        outputs.insert(name, data)?;
    }
    let counts = object([
        ("articles", catalog.articles.len().into()),
        ("pages", catalog.pages.len().into()),
        ("tags", catalog.tags.len().into()),
        ("assets", asset_count.into()),
    ]);
    render::pages(&config, &catalog, &assets, &mut outputs)?;
    for (name, data) in assets.files {
        outputs.insert(name, data)?;
    }
    outputs.insert(
        "llms.txt".into(),
        Blob::Bytes(render::llms(&config, &catalog).into_bytes()),
    )?;
    let files = outputs.files;
    validation::check(files.keys(), &catalog, &config)?;
    Ok(Publication {
        root,
        files,
        counts,
        base: config.url.base().to_owned(),
    })
}
#[cfg(test)]
#[path = "tests/publication_snapshot_tests.rs"]
mod snapshot_tests;
#[cfg(test)]
#[path = "tests/publication.rs"]
mod tests;

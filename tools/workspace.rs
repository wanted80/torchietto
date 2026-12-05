//! Isolated workspaces for contributor tools and integration tests.
#[path = "../crates/native/src/tests/tempdir.rs"]
mod tempdir;
use std::{fs, io, path::Path};
pub(crate) use tempdir::TempDir;

pub(crate) fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

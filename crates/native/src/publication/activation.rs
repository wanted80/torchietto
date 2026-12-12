//! Serialize publication, recover an interrupted swap and install a complete staged tree.
use super::{Publication, validate_site};
use crate::{
    diagnostic::Diagnostic,
    fsutil::{Result, at, path},
};
use std::{
    fs::{self, File},
    mem::DropGuard,
    path::Path,
};

fn publication_lock(root: &Path) -> Result<File> {
    let lock = path(root, ".torchietto-publish.lock")?;
    let file = at(
        &lock,
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock),
    )?;
    at(&lock, file.lock())?;
    Ok(file)
}
// Callers hold the publication lock through recovery, validation and activation.
fn recover(root: &Path) -> Result<()> {
    let backup = path(root, ".torchietto-previous")?;
    let output = path(root, "public")?;
    if backup.is_dir() && !output.exists() {
        at(&backup, fs::rename(&backup, &output))?
    }
    Ok(())
}
pub(crate) fn build(root: &Path) -> Result<(Publication, Option<String>)> {
    let _lock = publication_lock(root)?;
    recover(root)?;
    let publication = validate_site(root)?;
    let warning = publish_locked(&publication)?;
    Ok((publication, warning))
}
/// Stage a complete validated site, preserving the previous publication on failure.
/// Reject a snapshot whose output differs from the current site.
pub fn publish(p: &Publication) -> std::result::Result<(), String> {
    let _lock = publication_lock(&p.root)?;
    recover(&p.root)?;
    let current = validate_site(&p.root)?;
    if p.files.len() != current.files.len()
        || p.files.iter().any(|(name, blob)| {
            current
                .files
                .get(name)
                .is_none_or(|now| blob.len() != now.len() || blob.digest() != now.digest())
        })
    {
        return Err("site changed since validation".into());
    }
    if let Some(warning) = publish_locked(&current)? {
        eprintln!("{}", warning.escape_debug());
    }
    Ok(())
}
pub(super) fn publish_locked(p: &Publication) -> Result<Option<String>> {
    stage_publication(p, |stage, output, backup| {
        activate(stage, output, backup, &|a, b| fs::rename(a, b), &|p| {
            fs::remove_dir_all(p)
        })
    })
}
pub(super) fn stage_publication(
    p: &Publication,
    replace: fn(&Path, &Path, &Path) -> Result<Option<String>>,
) -> Result<Option<String>> {
    let output = path(&p.root, "public")?;
    let backup = path(&p.root, ".torchietto-previous")?;
    let stage = path(&p.root, ".torchietto-stage")?;
    for dir in [&output, &backup, &stage] {
        if dir.exists() && !dir.is_dir() {
            return Err(Diagnostic::at(
                dir.display(),
                "expected publication directory",
            ));
        }
    }
    if backup.exists() {
        // recover restored an orphaned backup while holding the same lock.
        at(&backup, fs::remove_dir_all(&backup))?
    }
    if stage.exists() {
        at(&stage, fs::remove_dir_all(&stage))?
    }
    at(&stage, fs::create_dir(&stage))?;
    let guard = DropGuard::new(&stage, |s| {
        let _ = fs::remove_dir_all(s);
    });
    for (name, source) in &p.files {
        let dst = stage.join(name.as_str());
        let dir = dst.parent().ok_or("missing output parent")?;
        at(dir, fs::create_dir_all(dir))?;
        let mut f = at(&dst, File::create_new(&dst))?;
        source.copy(&mut f)?;
    }
    let warning = replace(&stage, &output, &backup)?;
    DropGuard::dismiss(guard);
    Ok(warning)
}
pub(super) fn activate(
    stage: &Path,
    output: &Path,
    backup: &Path,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    remove_backup: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Option<String>> {
    let previous = output.exists();
    if previous {
        at(output, rename(output, backup))?
    }
    if let Err(e) = rename(stage, output) {
        if previous {
            at(backup, rename(backup, output))?
        }
        return at(stage, Err(e));
    }
    if previous && let Err(e) = remove_backup(backup) {
        return Ok(Some(format!(
            "Published successfully. Could not remove {}: {e}",
            backup.display()
        )));
    }
    Ok(None)
}

use crate::diagnostic::Diagnostic;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use torchietto_model::safe_file;
pub(crate) type Result<T> = std::result::Result<T, Diagnostic>;
pub(crate) fn at<T>(path: &Path, r: io::Result<T>) -> Result<T> {
    r.map_err(|e| Diagnostic::at(path.display(), e))
}
/// Check each existing component, including the parent directories of optional files.
pub(crate) fn path(root: &Path, rel: &str) -> Result<PathBuf> {
    if !safe_file(rel) {
        return Err(format!("invalid relative path '{rel}'").into());
    }
    let mut cur = root.to_owned();
    let mut names = rel.split('/').peekable();
    while let Some(name) = names.next() {
        cur.push(name);
        match fs::symlink_metadata(&cur) {
            Ok(m) if m.is_symlink() => {
                return Err(Diagnostic::at(
                    cur.display(),
                    "symbolic links are unsupported",
                ));
            }
            Ok(m) if names.peek().is_some() && !m.is_dir() => {
                return Err(Diagnostic::at(cur.display(), "expected a directory"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return at(&cur, Err(e)),
        }
    }
    Ok(cur)
}
pub(crate) const WORKSPACE_LOCK: &str = ".torchietto-publish.lock";

/// Keep the same file across invocations so queued writers share one lock.
/// Dropping the handle releases it, including on an early return.
pub(crate) fn workspace_lock(root: &Path) -> Result<File> {
    let lock = path(root, WORKSPACE_LOCK)?;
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

pub(crate) fn open_regular(p: &Path) -> Result<File> {
    // Opening a named pipe can block before we get a chance to inspect its handle.
    if !at(p, fs::symlink_metadata(p))?.is_file() {
        return Err(Diagnostic::at(p.display(), "expected a regular file"));
    }
    at(p, File::open(p))
}

pub(crate) fn read(p: &Path, limit: usize) -> Result<Vec<u8>> {
    let f = open_regular(p)?;
    let m = at(p, f.metadata())?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err(Diagnostic::at(
            p.display(),
            format_args!("expected a regular file within {limit} bytes"),
        ));
    }
    read_bounded(p, f, limit)
}
fn read_bounded(p: &Path, file: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    at(
        p,
        file.take((limit as u64).saturating_add(1))
            .read_to_end(&mut b),
    )?;
    if b.len() > limit {
        return Err(Diagnostic::at(
            p.display(),
            format_args!("exceeds {limit} bytes"),
        ));
    }
    Ok(b)
}
pub(crate) fn text(p: &Path, limit: usize) -> Result<String> {
    String::from_utf8(read(p, limit)?).map_err(|e| Diagnostic::at(p.display(), e))
}
fn utf8_name(dir: &Path, name: OsString) -> Result<String> {
    name.into_string()
        .map_err(|_| Diagnostic::at(dir.display(), "non-UTF-8 filename"))
}
pub(crate) fn entries(dir: &Path) -> Result<Vec<(String, bool)>> {
    let mut files = Vec::new();
    for entry in at(dir, fs::read_dir(dir))? {
        let e = at(dir, entry)?;
        let t = at(dir, e.file_type())?;
        let name = utf8_name(dir, e.file_name())?;
        if !safe_file(&name) || !(t.is_file() || t.is_dir()) {
            return Err(Diagnostic::at(
                e.path().display(),
                "expected a portable filename and regular file or directory",
            ));
        }
        files.push((name, t.is_dir()))
    }
    files.sort();
    Ok(files)
}
pub(crate) fn walk(dir: &Path) -> Result<Vec<String>> {
    let names = scan_tree(dir, 6000)?;
    for name in &names {
        if name.split('/').any(|part| {
            part.starts_with('.')
                || part.ends_with('~')
                || part.to_ascii_lowercase().ends_with(".bak")
                || (part.starts_with('#') && part.ends_with('#'))
        }) {
            return Err(Diagnostic::at(
                dir.join(name).display(),
                "hidden files and editor backups cannot be published",
            ));
        }
    }
    Ok(names)
}
fn scan_tree(dir: &Path, limit: usize) -> Result<Vec<String>> {
    fn scan(
        dir: &Path,
        prefix: &str,
        out: &mut Vec<String>,
        depth: usize,
        limit: usize,
    ) -> Result<()> {
        if depth > 16 {
            return Err(Diagnostic::at(dir.display(), "excessive directory nesting"));
        }
        for (n, d) in entries(dir)? {
            let rel = format!("{prefix}{n}");
            if d {
                scan(&dir.join(n), &format!("{rel}/"), out, depth + 1, limit)?
            } else {
                out.push(rel)
            }
            if out.len() > limit {
                return Err("too many assets".into());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    scan(dir, "", &mut out, 0, limit)?;
    Ok(out)
}
pub(crate) fn exclusive(root: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    create_with(root, rel, |f| f.write_all(bytes))
}
fn create_with(
    root: &Path,
    rel: &str,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<()> {
    let p = path(root, rel)?;
    let dir = p.parent().ok_or("missing output parent")?;
    at(dir, fs::create_dir_all(dir))?;
    let mut f = at(&p, File::create_new(&p))?;
    let result = write(&mut f).and_then(|_| f.sync_all());
    drop(f);
    if result.is_err() {
        let _ = fs::remove_file(&p);
    }
    at(&p, result)
}
#[cfg(test)]
#[path = "tests/fsutil.rs"]
mod tests;

//! Initialize workspaces and create drafts without overwriting existing content.
use crate::{
    STARTER,
    catalog::{self, SourceKind},
    diagnostic::Diagnostic,
    fsutil::{Result, WORKSPACE_LOCK, at, exclusive, path, workspace_lock},
};
use std::{
    fs,
    mem::DropGuard,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use torchietto_model::Slug;
use torchietto_model::json::{Json, object, strings};

pub(super) fn init(root: &Path) -> Result<Json> {
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    let mut pending = Vec::new();
    for &(k, b) in STARTER {
        let dst = path(root, k)?;
        if dst.exists() {
            if !dst.is_file() {
                return Err(Diagnostic::at(k, "expected regular file"));
            }
            skipped.push(k.into())
        } else {
            pending.push((k, b))
        }
    }
    for k in ["content/articles", "content/pages"] {
        let p = path(root, k)?;
        at(&p, fs::create_dir_all(&p))?
    }
    for (k, b) in pending {
        exclusive(root, k, b)?;
        created.push(k.into())
    }
    Ok(object([
        ("created", Json::List(created)),
        ("skipped", Json::List(skipped)),
    ]))
}
pub(super) fn utc_date(time: SystemTime) -> Result<String> {
    // Gregorian civil date from whole UTC days since 1970-01-01.
    let z = (time
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs()
        / 86400) as i64
        + 719468;
    let era = z / 146097;
    let doe = z % 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    Ok(format!("{y:04}-{m:02}-{d:02}"))
}
pub(super) fn draft(
    root: &Path,
    kind: SourceKind,
    slug: &Slug,
    write: impl Fn(&Path, &str, &[u8]) -> Result<()>,
) -> Result<Json> {
    if !path(root, "site/config.toml")?.is_file() {
        return Err("initialize the workspace first".into());
    }
    let slug = slug.as_str();
    let _article_lock;
    let (rel, header) = match &kind {
        SourceKind::Page => (format!("content/pages/{slug}"), "# menu_order = 1".into()),
        SourceKind::Article(date) => {
            // Reject an existing duplicate without adding a lock file to a
            // fresh checkout. Only the check under the lock can authorize a
            // write. Keep the handle alive through cleanup of a failed draft.
            if !root.join(WORKSPACE_LOCK).exists() {
                catalog::check_article_slug(root, slug)?;
            }
            _article_lock = workspace_lock(root)?;
            catalog::check_article_slug(root, slug)?;
            let date = date.as_str();
            (
                format!("content/articles/{}/{slug}", date.replace('-', "/")),
                format!("date = {date}\ntags = []"),
            )
        }
    };
    let dst = path(root, &rel)?;
    let parent = dst.parent().ok_or("missing draft parent")?;
    at(parent, fs::create_dir_all(parent))?;
    at(&dst, fs::create_dir(&dst))?;
    let cleanup = DropGuard::new(&dst, |p| {
        let _ = fs::remove_dir_all(p);
    });
    let source = format!("{rel}/{}", kind.filename());
    let mut title = slug.replace('-', " ");
    title.truncate(catalog::limits::TITLE);
    title[..1].make_ascii_uppercase();
    let title = title.trim_end();
    let draft = format!("+++\n{header}\n+++\n\n# {title}\n\n");
    write(root, &source, draft.as_bytes())?;
    DropGuard::dismiss(cleanup);
    Ok(object([
        ("created", strings([source.as_str()])),
        ("incomplete", true.into()),
    ]))
}

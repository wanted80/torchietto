//! Native authoring, validation, publication and preview.
mod asset_build;
mod assets;
mod catalog;
mod css;
mod fingerprint;
mod frontmatter;
mod fsutil;
mod image;
mod inspection;
use inspection::{SUBJECTS, inspect};
mod preview;
mod publication;
mod unicode_path;
pub use publication::{Publication, publish, validate};
include!(concat!(env!("OUT_DIR"), "/resources.rs"));
use crate::fsutil::{Result, at, exclusive, path};
use std::{
    fs,
    mem::DropGuard,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use torchietto_model::{
    Slug,
    json::{Json, object, strings},
    valid_date,
};
#[cfg(test)]
#[path = "tests/tempdir.rs"]
mod workspace;

fn init(root: &Path) -> Result<Json> {
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    let mut pending = Vec::new();
    for &(k, b) in STARTER {
        let dst = path(root, k)?;
        if dst.exists() {
            if !dst.is_file() {
                return Err(format!("{k}: expected regular file"));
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
fn utc_date(time: SystemTime) -> Result<String> {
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
fn draft(
    root: &Path,
    kind: &str,
    slug: &str,
    date: &str,
    write: impl Fn(&Path, &str, &[u8]) -> Result<()>,
) -> Result<Json> {
    if !path(root, "site/config.toml")?.is_file() {
        return Err("initialize the workspace first".into());
    }
    let rel = if kind == "page" {
        format!("content/pages/{slug}")
    } else {
        format!("content/articles/{}/{slug}", date.replace('-', "/"))
    };
    let dst = path(root, &rel)?;
    let parent = dst.parent().ok_or("missing draft parent")?;
    at(parent, fs::create_dir_all(parent))?;
    at(&dst, fs::create_dir(&dst))?;
    let cleanup = DropGuard::new(&dst, |p| {
        let _ = fs::remove_dir_all(p);
    });
    let source = format!("{rel}/{kind}.md");
    let mut title = slug.replace('-', " ");
    title[..1].make_ascii_uppercase();
    let header = if kind == "article" {
        format!("date = {date}\ntags = []")
    } else {
        "# menu_order = 1".into()
    };
    let draft = format!("+++\n{header}\n+++\n\n# {title}\n\n");
    write(root, &source, draft.as_bytes())?;
    DropGuard::dismiss(cleanup);
    Ok(object([
        ("created", strings([source.as_str()])),
        ("incomplete", true.into()),
    ]))
}
#[derive(Debug)]
struct Failure(u8, String);
impl From<String> for Failure {
    fn from(s: String) -> Self {
        Self(1, s)
    }
}
fn usage(s: &str) -> Failure {
    Failure(2, s.into())
}
fn dispatch(root: &Path, args: &[String], json: bool) -> std::result::Result<Json, Failure> {
    let cmd = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| usage("a command is required"))?;
    let a: Vec<_> = args[1..].iter().map(String::as_str).collect();
    match (cmd, a.as_slice()) {
        ("--version", []) => Ok(object([])),
        ("init", []) => Ok(init(root)?),
        ("new", [kind @ ("article" | "page"), slug, options @ ..]) => {
            Slug::parse(slug).map_err(|e| usage(&e))?;
            let date = match (*kind, options) {
                ("article", []) => utc_date(SystemTime::now())?,
                ("article", [opt]) => opt
                    .strip_prefix("--date=")
                    .filter(|s| valid_date(s))
                    .ok_or_else(|| usage("use --date=YYYY-MM-DD with a real date"))?
                    .into(),
                ("page", []) => String::new(),
                _ => return Err(usage("invalid draft options")),
            };
            Ok(draft(root, kind, slug, &date, exclusive)?)
        }
        ("inspect", [subject, options @ ..]) if json && SUBJECTS.contains(subject) => {
            let (mut effective, mut filter) = (false, None);
            for opt in options {
                match *opt {
                    "--effective" if matches!(*subject, "assets" | "theme") && !effective => {
                        effective = true
                    }
                    s if *subject == "theme"
                        && s.starts_with("--template=")
                        && filter.is_none() =>
                    {
                        filter = s.strip_prefix("--template=")
                    }
                    _ => return Err(usage("invalid or duplicate inspect option")),
                }
            }
            let mut result = inspect(root, subject, effective, filter)?.into_fields()?;
            result.insert("subject".into(), (*subject).into());
            Ok(Json::Object(result))
        }
        ("theme", ["export", key]) => {
            let (_, b) = THEME
                .iter()
                .find(|(k, _)| k == key)
                .ok_or_else(|| Failure(1, format!("unknown bundled file '{key}'")))?;
            let dest = format!("site/theme/{key}");
            exclusive(root, &dest, b)?;
            Ok(object([("created", strings([dest.as_str()]))]))
        }
        ("validate" | "build", []) => {
            if cmd == "build" {
                let (p, warning) = publication::build(root)?;
                let mut counts = p.counts().fields()?.clone();
                counts.insert("files".into(), p.file_count().into());
                let mut report = object([
                    ("output", "public/".into()),
                    ("counts", Json::Object(counts)),
                ]);
                if let Some(warning) = warning
                    && let Json::Object(fields) = &mut report
                {
                    fields.insert("warning".into(), warning.into());
                }
                Ok(report)
            } else {
                let p = validate(root)?;
                Ok(object([
                    ("valid", true.into()),
                    ("counts", p.counts().clone()),
                ]))
            }
        }
        ("preview", options) if !json => {
            let (mut host, mut port) = (None, None);
            for s in options {
                if let Some(h) = s.strip_prefix("--host=")
                    && host.is_none()
                    && !h.is_empty()
                    && (h.parse::<std::net::IpAddr>().is_ok()
                        || h.split('.').all(|label| {
                            !label.is_empty()
                                && label
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        }))
                {
                    host = Some(h)
                } else if let Some(p) = s.strip_prefix("--port=")
                    && port.is_none()
                {
                    port = Some(
                        p.parse::<u16>()
                            .map_err(|_| usage("port must be 0 through 65535"))?,
                    )
                } else {
                    return Err(usage("invalid preview option"));
                }
            }
            preview::run(root, host.unwrap_or("127.0.0.1"), port.unwrap_or(8080))?;
            Ok(object([]))
        }
        _ => Err(usage(
            "use --version, init, new, inspect <subject> --json, theme export, validate, build or preview",
        )),
    }
}
/// Run a command in the current directory and return its process exit status.
pub fn cli(mut args: Vec<String>) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    let cmd = args.first().cloned().unwrap_or_default();
    let result = (|| {
        if json {
            let min = match cmd.as_str() {
                "new" | "theme" => 3,
                "inspect" => 2,
                _ => 1,
            };
            let positions = args
                .iter()
                .enumerate()
                .filter(|(_, s)| *s == "--json")
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let [i] = positions[..] else {
                return Err(usage("use --json only once"));
            };
            if i < min || cmd == "preview" {
                return Err(usage(
                    "--json must follow required arguments and is unavailable for preview",
                ));
            }
            args.remove(i);
        }
        dispatch(Path::new("."), &args, json)
    })();
    report(&cmd, json, result)
}
fn report(cmd: &str, json: bool, result: std::result::Result<Json, Failure>) -> u8 {
    let mut fields = std::collections::BTreeMap::from([
        ("schema".into(), "torchietto.agent/v1".into()),
        (
            "torchietto_version".into(),
            env!("CARGO_PKG_VERSION").into(),
        ),
    ]);
    let status = match result.and_then(|value| Ok(value.into_fields()?)) {
        Ok(data) => {
            if cmd != "--version" {
                fields.insert("command".into(), cmd.into());
            }
            if !json {
                print_result(cmd, &data);
            }
            fields.extend(data);
            0
        }
        Err(Failure(code, msg)) => {
            if !json {
                eprintln!("{}", msg.escape_debug())
            }
            fields.insert(
                "error".into(),
                object([
                    (
                        "code",
                        if code == 2 {
                            "cli.invalid_arguments".into()
                        } else {
                            format!("{cmd}.failed").into()
                        },
                    ),
                    ("message", msg.into()),
                ]),
            );
            code
        }
    };
    if json {
        println!("{}", Json::Object(fields))
    }
    status
}
fn print_result(cmd: &str, data: &std::collections::BTreeMap<String, Json>) {
    let paths = data
        .get("created")
        .and_then(|v| v.list().ok())
        .unwrap_or_default();
    match cmd {
        "--version" => println!("Torchietto {}", env!("CARGO_PKG_VERSION")),
        "build" | "validate" => {
            let summary = data
                .get("counts")
                .and_then(|v| v.fields().ok())
                .into_iter()
                .flatten()
                .map(|(key, n)| {
                    let label = if n == &Json::from(1usize) {
                        key.trim_end_matches('s')
                    } else {
                        key
                    };
                    format!("{n} {label}")
                })
                .collect::<Vec<_>>()
                .join(", ");
            if cmd == "build" {
                println!("Built public/ ({summary}).");
                if let Some(warning) = data.get("warning").and_then(|v| v.text().ok()) {
                    eprintln!("{}", warning.escape_debug());
                }
            } else {
                println!("Valid site ({summary}).")
            }
        }
        "init" if paths.is_empty() => println!("Workspace already initialized."),
        "init" | "new" | "theme" => {
            for name in paths.iter().filter_map(|p| p.text().ok()) {
                println!("Created {name}")
            }
            if cmd == "new" {
                println!("Complete the Markdown file before validating.")
            }
        }
        _ => {}
    }
}
#[cfg(test)]
#[path = "tests/cli.rs"]
mod tests;

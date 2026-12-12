//! Decode arguments and report command outcomes for both humans and agents.
use crate::{
    THEME,
    authoring::{draft, init, utc_date},
    catalog::{ArticleDate, ContentKind},
    diagnostic::Diagnostic,
    fsutil::exclusive,
    inspection::{SUBJECTS, inspect},
    preview, publication, terminal,
};
use std::{path::Path, time::SystemTime};
use torchietto_model::{
    Slug,
    json::{Json, object, strings},
};

#[derive(Debug)]
struct Failure(u8, Diagnostic);
impl From<String> for Failure {
    fn from(s: String) -> Self {
        Self(1, s.into())
    }
}
impl From<Diagnostic> for Failure {
    fn from(error: Diagnostic) -> Self {
        Self(1, error)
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
            let slug = Slug::parse(slug).map_err(|e| usage(&e))?;
            let article = |date: String| {
                ArticleDate::parse(date)
                    .map(ContentKind::Article)
                    .ok_or_else(|| usage("use --date=YYYY-MM-DD with a real date"))
            };
            let kind = match (*kind, options) {
                ("article", []) => article(utc_date(SystemTime::now())?)?,
                ("article", [opt]) => {
                    article(opt.strip_prefix("--date=").unwrap_or_default().into())?
                }
                ("page", []) => ContentKind::Page,
                _ => return Err(usage("invalid draft options")),
            };
            Ok(draft(root, kind, &slug, exclusive)?)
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
                .ok_or_else(|| Failure::from(format!("unknown bundled file '{key}'")))?;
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
                let p = publication::validate_site(root)?;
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
        _ if !json => Err(Failure(2, terminal::invalid_command(cmd).into())),
        _ => Err(usage(
            "use --version, init, new, inspect <subject> --json, theme export, validate, build or preview",
        )),
    }
}
/// Run a command with native operating-system arguments, excluding the program name.
pub fn cli_os(args: Vec<std::ffi::OsString>) -> u8 {
    let json = args.iter().any(|arg| arg == "--json");
    match args
        .into_iter()
        .map(std::ffi::OsString::into_string)
        .collect::<std::result::Result<_, _>>()
    {
        Ok(args) => cli(args),
        Err(_) => report(
            "",
            json,
            Err(usage("command arguments must be valid UTF-8")),
        ),
    }
}

/// Run a command in the current directory and return its process exit status.
pub fn cli(mut args: Vec<String>) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    if !json {
        match terminal::help(&args) {
            Ok(true) => return 0,
            Ok(false) => {}
            Err(error) => return report_output_error(error),
        }
    }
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
            if !json && let Err(error) = terminal::result(cmd, &data) {
                return report_output_error(error);
            }
            fields.extend(data);
            0
        }
        Err(Failure(code, msg)) => {
            if !json {
                terminal::failure(cmd, code, &msg);
            }
            let mut error = std::collections::BTreeMap::new();
            let kind = if code == 2 {
                "cli.invalid_arguments".to_owned()
            } else {
                format!("{cmd}.failed")
            };
            error.insert("code".into(), kind.into());
            if let Some((path, line, detail)) = msg.location() {
                error.insert("path".into(), path.into());
                error.insert("detail".into(), detail.into());
                if let Some(line) = line {
                    error.insert("line".into(), line.into());
                }
            }
            error.insert("message".into(), msg.into_message().into());
            fields.insert("error".into(), Json::Object(error));
            code
        }
    };
    if json && let Err(error) = terminal::write_stdout(&format!("{}\n", Json::Object(fields))) {
        return report_output_error(error);
    }
    status
}
fn report_output_error(error: std::io::Error) -> u8 {
    terminal::failure("", 1, &terminal::output_error(error));
    1
}
#[cfg(test)]
#[path = "tests/cli.rs"]
mod tests;

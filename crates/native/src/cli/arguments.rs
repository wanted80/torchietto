//! Validate syntax before any command reads or writes the site.
use super::{Failure, usage};
use crate::{
    authoring::utc_date,
    catalog::{ArticleDate, ContentKind},
    inspection::SUBJECTS,
    terminal,
};
use std::time::SystemTime;
use torchietto_model::Slug;

#[derive(Debug)]
pub(super) enum Command<'a> {
    Version,
    Init,
    New {
        kind: ContentKind,
        slug: Slug,
    },
    Inspect {
        subject: &'a str,
        effective: bool,
        filter: Option<&'a str>,
    },
    Export {
        key: &'a str,
    },
    Validate,
    Build,
    Preview {
        host: &'a str,
        port: u16,
    },
}

pub(super) fn parse(args: &[String], json: bool) -> Result<Command<'_>, Failure> {
    let cmd = args
        .first()
        .ok_or_else(|| usage("a command is required"))?
        .as_str();
    let mut operands: Vec<_> = args.iter().map(String::as_str).collect();
    if json {
        let min = match cmd {
            "new" | "theme" => 3,
            "inspect" => 2,
            _ => 1,
        };
        let mut positions = operands.iter().enumerate().filter(|(_, s)| **s == "--json");
        let (Some((index, _)), None) = (positions.next(), positions.next()) else {
            return Err(usage("use --json only once"));
        };
        if index < min || cmd == "preview" {
            return Err(usage(
                "--json must follow required arguments and is unavailable for preview",
            ));
        }
        operands.remove(index);
    }
    match (cmd, &operands[1..]) {
        ("--version", []) => Ok(Command::Version),
        ("init", []) => Ok(Command::Init),
        ("theme", ["export", key]) => Ok(Command::Export { key }),
        ("validate", []) => Ok(Command::Validate),
        ("build", []) => Ok(Command::Build),
        ("new", [kind @ ("article" | "page"), slug, options @ ..]) => draft(kind, slug, options),
        ("inspect", [subject, options @ ..]) if json && SUBJECTS.contains(subject) => {
            inspection(subject, options)
        }
        ("preview", options) if !json => preview(options),
        _ if !json => Err(Failure(2, terminal::invalid_command(cmd).into())),
        _ => Err(usage(
            "use --version, init, new, inspect <subject> --json, theme export, validate, build or preview",
        )),
    }
}

fn draft(kind: &str, slug: &str, options: &[&str]) -> Result<Command<'static>, Failure> {
    let slug = Slug::parse(slug).map_err(|e| usage(&e))?;
    let article = |date: String| {
        ArticleDate::parse(date)
            .map(ContentKind::Article)
            .ok_or_else(|| usage("use --date=YYYY-MM-DD with a real date"))
    };
    let kind = match (kind, options) {
        ("article", []) => article(utc_date(SystemTime::now())?)?,
        ("article", [opt]) => article(opt.strip_prefix("--date=").unwrap_or_default().into())?,
        ("page", []) => ContentKind::Page,
        _ => return Err(usage("invalid draft options")),
    };
    Ok(Command::New { kind, slug })
}

fn inspection<'a>(subject: &'a str, options: &[&'a str]) -> Result<Command<'a>, Failure> {
    let (mut effective, mut filter) = (false, None);
    for opt in options {
        match *opt {
            "--effective" if matches!(subject, "assets" | "theme") && !effective => {
                effective = true
            }
            s if subject == "theme" && s.starts_with("--template=") && filter.is_none() => {
                filter = s.strip_prefix("--template=")
            }
            _ => return Err(usage("invalid or duplicate inspect option")),
        }
    }
    Ok(Command::Inspect {
        subject,
        effective,
        filter,
    })
}

fn preview<'a>(options: &[&'a str]) -> Result<Command<'a>, Failure> {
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
    Ok(Command::Preview {
        host: host.unwrap_or("127.0.0.1"),
        port: port.unwrap_or(8080),
    })
}

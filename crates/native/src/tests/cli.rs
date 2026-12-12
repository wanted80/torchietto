use super::{
    arguments::{self, Command},
    cli,
    report::report,
};
use crate::workspace::TempDir;
use crate::{
    authoring::{draft, init, utc_date},
    catalog::ContentKind,
    fsutil::exclusive,
    inspection::{SUBJECTS, inspect},
};
use std::time::UNIX_EPOCH;
use torchietto_model::{
    Slug,
    json::{Json, object, strings},
};
#[test]
fn interrupted_markdown_draft_rolls_back_the_directory()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    init(&dir.path)?;
    let result = draft(
        &dir.path,
        ContentKind::Page,
        &Slug::parse("about")?,
        |root, path, data| {
            exclusive(root, path, data)?;
            Err("interrupted Markdown write".into())
        },
    );
    assert!(result.is_err_and(|error| error.message().contains("interrupted")));
    assert!(!dir.path.join("content/pages/about").exists());
    Ok(())
}
#[test]
fn detects_invalid_invocations_and_invalid_command_responses()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    for subject in SUBJECTS {
        inspect(&dir.path, subject, false, None)?;
    }
    init(&dir.path)?;
    inspect(&dir.path, "assets", true, None)?;
    assert!(inspect(&dir.path, "missing", false, None).is_err());
    assert_eq!(report("build", true, Ok(Json::Null)), 1);
    assert_eq!(cli(vec!["preview".into(), "--json".into()]), 2);
    assert_eq!(
        cli(vec![
            "preview".into(),
            "--host=localhost".into(),
            "--port=bad".into()
        ]),
        2
    );
    assert_eq!(utc_date(UNIX_EPOCH)?, "1970-01-01");
    assert!(utc_date(UNIX_EPOCH - std::time::Duration::from_secs(1)).is_err());
    Ok(())
}

#[test]
fn terminal_report_accepts_an_empty_preview_result() {
    assert_eq!(report("preview", false, Ok(object([]))), 0);
}

#[test]
fn terminal_output_covers_created_skipped_and_warned_publications() {
    for (cmd, value) in [
        ("--version", object([])),
        ("preview", object([])),
        ("init", object([])),
        ("init", object([("created", strings(["site/config.toml"]))])),
        ("new", object([("created", strings(["page.md"]))])),
        (
            "build",
            object([
                (
                    "counts",
                    object([("pages", 1usize.into()), ("files", 2usize.into())]),
                ),
                ("warning", "cleanup failed".into()),
            ]),
        ),
        ("validate", object([("counts", object([]))])),
        ("build", object([])),
        ("theme", object([("created", strings(["layout.html"]))])),
    ] {
        assert_eq!(report(cmd, false, Ok(value)), 0);
    }
}

#[test]
fn command_parser_validates_options_without_opening_a_workspace() {
    let args = [
        "inspect",
        "theme",
        "--json",
        "--template=layout.html",
        "--effective",
    ]
    .map(String::from);
    assert!(matches!(
        arguments::parse(&args, true),
        Ok(Command::Inspect {
            subject: "theme",
            filter: Some("layout.html"),
            effective: true
        })
    ));
    let args = ["preview", "--host=::1", "--port=0"].map(String::from);
    assert!(matches!(
        arguments::parse(&args, false),
        Ok(Command::Preview {
            host: "::1",
            port: 0
        })
    ));
    let args = ["new", "page", "--json", "about"].map(String::from);
    assert!(matches!(
        arguments::parse(&args, true),
        Err(super::Failure(2, _))
    ));
}

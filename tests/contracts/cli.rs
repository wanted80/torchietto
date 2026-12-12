use super::support::*;
use std::process::Command;

fn human(site: &Site, args: &[&str], status: i32) -> String {
    let run = Command::new(BIN)
        .current_dir(site.root())
        .args(args)
        .output()
        .expect("execute CLI");
    assert_eq!(
        run.status.code(),
        Some(status),
        "{args:?}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(if status == 0 { run.stdout } else { run.stderr }).expect("UTF-8 response")
}

#[test]
fn terminal_workflow_and_usage_errors() {
    let site = Site::empty();
    assert!(site.error(&["validate"]).contains("site/config.toml"));
    assert!(human(&site, &[], 2).contains("command is required"));
    assert!(human(&site, &["--version"], 0).contains(env!("CARGO_PKG_VERSION")));
    assert!(human(&site, &["new", "page", "about"], 1).contains("initialize"));
    for args in [
        &["unknown"][..],
        &["new", "page", "about", "--date=2026-01-01"],
        &["preview", "--host=-bad!"],
        &["preview", "--host="],
        &["preview", "--port=x"],
        &["preview", "--port=0", "--port=0"],
    ] {
        assert!(!human(&site, args, 2).is_empty());
    }
    site.expect_status(&["init", "--json"], 2);
    site.expect_status(&["new", "--json", "page", "x"], 2);
    assert!(human(&site, &["init"], 0).contains("Created site/config.toml"));
    assert!(human(&site, &["init"], 0).contains("already initialized"));
    assert!(human(&site, &["validate"], 0).contains("Valid site"));
    assert!(
        human(&site, &["theme", "export", "layout.html"], 0).contains("site/theme/layout.html")
    );
    assert!(human(&site, &["theme", "export", "unknown"], 1).contains("unknown bundled"));
    assert!(human(&site, &["new", "page", "about"], 0).contains("Complete the Markdown"));
    let source = "content/pages/about/page.md";
    assert_eq!(snapshot(&site.root().join("content/pages/about")).len(), 1);
    site.write(source, site.read(source) + "An introduction.");
    assert!(human(&site, &["build"], 0).contains("1 page"));
    assert!(human(&site, &["new", "article", "new-post"], 0).contains("/new-post/article.md"));
}

#[test]
fn terminal_help_is_discoverable_and_piped_version_stays_on_one_line() {
    let site = Site::empty();
    let help = human(&site, &["--help"], 0);
    assert!(help.contains("Publish a Markdown site."));
    assert!(help.contains("torchietto <command> --help"));
    assert!(!help.contains(['\x1b', '█']));
    assert!(human(&site, &[], 2).contains("Create a page or article draft"));
    let preview = human(&site, &["preview", "--help"], 0);
    assert!(preview.contains("torchietto preview [--host=<host>] [--port=<port>]"));
    assert_eq!(human(&site, &["help", "preview"], 0), preview);
    let invalid = human(&site, &["buid"], 2);
    assert!(invalid.starts_with("error: unknown command 'buid'\n"));
    assert!(invalid.contains("torchietto --help"));
    assert!(human(&site, &["help", "buid"], 2).contains("invalid arguments for 'help'"));
    assert!(
        human(&site, &["inspect", "content"], 2).contains("inspect requires a subject and --json")
    );
    let invalid_json = site.expect_status(&["buid"], 2);
    assert_eq!(
        text(&invalid_json, &["error", "code"]),
        "cli.invalid_arguments"
    );
    assert_eq!(
        human(&site, &["--version"], 0),
        concat!("Torchietto ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert!(snapshot(site.root()).is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn interactive_help_respects_terminal_color_settings() -> std::io::Result<()> {
    let site = Site::empty();
    let help = r#"exec "$TORCHIETTO_TEST_BIN" validate --help"#;
    let no_args = r#"exec "$TORCHIETTO_TEST_BIN""#;
    for (args, status, term, no_color, logo, color) in [
        (help, 0, "xterm-256color", None, true, true),
        (help, 0, "xterm-256color", Some(""), true, true),
        (help, 0, "xterm-256color", Some("1"), true, false),
        (help, 0, "dumb", None, false, false),
        (no_args, 2, "xterm-256color", None, true, true),
    ] {
        let mut command = Command::new("script");
        command
            .current_dir(site.root())
            .env("TORCHIETTO_TEST_BIN", BIN)
            .env("TERM", term)
            .env("SHELL", "/bin/sh")
            .args(["-qec", args, "/dev/null"]);
        if let Some(value) = no_color {
            command.env("NO_COLOR", value);
        } else {
            command.env_remove("NO_COLOR");
        }
        let result = command.output()?;
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert_eq!(result.status.code(), Some(status), "{stdout}");
        let expected = if status == 0 {
            "torchietto validate [--json]"
        } else {
            "a command is required"
        };
        assert!(stdout.contains(expected), "{stdout}");
        assert_eq!(stdout.contains("▐▌▐▌"), logo, "{stdout}");
        assert_eq!(stdout.contains("\x1b[36m"), color, "{stdout}");
    }
    Ok(())
}

#[test]
fn terminal_errors_align_markdown_locations_and_keep_json_messages() {
    let site = Site::journal();
    let source = "content/pages/about/page.md";
    site.write(source, "# About\n\nField notes.\n\n![Pier](missing.svg)\n");
    assert_eq!(
        human(&site, &["validate"], 1),
        "error: unresolved internal image 'missing.svg' (/about/missing.svg)\n  --> content/pages/about/page.md:5\n"
    );
    assert_eq!(
        site.error(&["validate"]),
        "content/pages/about/page.md:5: unresolved internal image 'missing.svg' (/about/missing.svg)"
    );

    site.write(source, "# About\n\nField notes.\n\n> ### Tide heights\n");
    assert_eq!(
        human(&site, &["validate"], 1),
        "error: heading skips level 2\n  --> content/pages/about/page.md:5\n"
    );
    assert_eq!(
        site.error(&["validate"]),
        "content/pages/about/page.md: line 5: heading skips level 2"
    );
}

#[test]
fn terminal_reports_a_stylesheet_error_on_its_source_line() {
    let site = Site::journal();
    site.write("site/src/main.css", "@import './styles/card.css';");
    site.write(
        "site/src/styles/card.css",
        "/* Tide chart */\n\n.hero { background: url(chart.svg) }",
    );
    let error = human(&site, &["validate"], 1);
    assert_eq!(
        error,
        "error: missing asset 'styles/chart.svg'\n  --> site/src/styles/card.css:3\n"
    );
    assert_eq!(
        site.error(&["validate"]),
        "site/src/main.css:1: site/src/styles/card.css:3: missing asset 'styles/chart.svg'"
    );
    site.write(
        "site/src/styles/card.css",
        "/* Tide chart */\n@import './missing.css';",
    );
    assert_eq!(
        human(&site, &["validate"], 1),
        "error: missing asset 'styles/missing.css'\n  --> site/src/styles/card.css:2\n"
    );
}

#[cfg(unix)]
#[test]
fn terminal_diagnostics_preserve_colons_and_spaces_in_workspace_paths() -> std::io::Result<()> {
    let site = Site::empty();
    let directory = site.root().join("Notes: winter");
    std::fs::create_dir(&directory)?;
    let run = Command::new(BIN)
        .current_dir(&directory)
        .arg("validate")
        .output()?;
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    let config = directory.canonicalize()?.join("site/config.toml");
    assert!(
        stderr.contains(&format!("\n  --> {}\n", config.display())),
        "{stderr}"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn terminal_commands_report_failed_stdout_writes() -> std::io::Result<()> {
    let site = Site::empty();
    for args in [&["--help"][..], &["--version"], &["--version", "--json"]] {
        let run = Command::new(BIN)
            .current_dir(site.root())
            .args(args)
            .stdout(std::fs::File::options().write(true).open("/dev/full")?)
            .output()?;
        assert_eq!(run.status.code(), Some(1), "{args:?}");
        assert!(String::from_utf8_lossy(&run.stderr).contains("error: could not write to stdout:"));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn terminal_commands_allow_a_closed_consumer_pipe() -> std::io::Result<()> {
    let site = Site::empty();
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    let run = Command::new(BIN)
        .current_dir(site.root())
        .arg("--version")
        .stdout(writer)
        .output()?;
    assert!(run.status.success());
    assert!(run.stderr.is_empty());
    Ok(())
}

#[test]
fn initialization_reports_an_existing_directory_at_a_file_path() {
    let site = Site::empty();
    site.write("site/config.toml/unexpected", "");
    assert!(site.error(&["init"]).contains("expected regular file"));
}

#[cfg(unix)]
#[test]
fn interrupted_draft_write_removes_the_incomplete_directory() -> std::io::Result<()> {
    let site = Site::empty();
    site.cli(&["init"]);
    // Return a write error in the child once it attempts to write the nonempty metadata.
    let output = Command::new("sh")
        .current_dir(site.root())
        .args([
            "-c",
            r#"trap '' XFSZ; ulimit -f 0; exec "$1" new page interrupted"#,
            "test",
            BIN,
        ])
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    assert!(!site.root().join("content/pages/interrupted").exists());
    site.cli(&["new", "page", "interrupted"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn successful_activation_reports_cleanup_warnings_in_both_formats() -> std::io::Result<()> {
    use std::{fs, os::unix::fs::PermissionsExt};
    let site = Site::journal();
    site.cli(&["build"]);
    for json in [true, false] {
        let old = site.root().join("public/old");
        fs::create_dir(&old)?;
        fs::write(old.join("download"), "previous")?;
        fs::set_permissions(&old, fs::Permissions::from_mode(0o000))?;
        let mut cmd = Command::new(BIN);
        cmd.current_dir(site.root()).arg("build");
        if json {
            cmd.arg("--json");
        }
        let run = cmd.output()?;
        assert!(run.status.success());
        let backup = site.root().join(".torchietto-previous/old");
        // Elevated test users can remove the directory regardless of POSIX mode bits.
        if backup.exists() {
            fs::set_permissions(&backup, fs::Permissions::from_mode(0o700))?;
            let report = if json { run.stdout } else { run.stderr };
            assert!(String::from_utf8_lossy(&report).contains("Could not remove"));
        }
        site.cli(&["build"]);
    }
    Ok(())
}

#[test]
fn bundled_demo_builds_through_the_terminal_workflow() {
    let site = Site::empty();
    let demo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    for dir in ["site", "content"] {
        super::workspace::copy_tree(&demo.join(dir), &site.root().join(dir))
            .expect("copy demo input");
    }
    assert!(human(&site, &["validate"], 0).contains("8 articles"));
    assert!(human(&site, &["build"], 0).contains("8 articles"));
    let html = site.read("public/index.html");
    assert!(html.contains("Welcome"));
    assert!(html.contains("href=\"https://github.com/wanted80/torchietto\""));
    let topic = site.read("public/tags/css/index.html");
    assert!(topic.contains(r#"<p class="eyebrow">Topic</p>"#));
    assert!(topic.contains("<h1>CSS</h1>"));
    assert!(topic.contains("<title>Tag: CSS — Torchietto</title>"));
    for (limit, tag_limit, more_articles, more_tags) in
        [(7usize, 9usize, false, true), (6, 10, true, false)]
    {
        site.set_toml("site/config.toml", "articles", &limit.to_string());
        site.set_toml("site/config.toml", "tags", &tag_limit.to_string());
        site.cli(&["build"]);
        let home = site.read("public/index.html");
        let archive = home
            .split_once(r#"<section class="home-archive""#)
            .and_then(|(_, section)| section.split_once("</section>"))
            .expect("homepage archive section")
            .0;
        assert_eq!(archive.matches("<h3><a ").count(), limit);
        assert!(archive.contains(r#"href="/torchietto/articles/start-your-site/""#));
        assert!(archive.contains(r#"<time datetime="2026-08-25">August 25, 2026</time>"#));
        assert!(!archive.contains("tag-list"));
        assert_eq!(
            archive.contains(r#"class="button-link" href="/torchietto/articles/""#),
            more_articles
        );
        assert_eq!(home.matches(r#"class="tag-count""#).count(), tag_limit);
        assert_eq!(
            home.contains(r#"class="button-link" href="/torchietto/tags/""#),
            more_tags
        );
        assert!(home.contains(r#"aria-label="Getting started, 4 articles""#));
        assert!(home.contains(r#"aria-label="CSS, 1 article""#));
    }
}

#[test]
fn empty_home_and_collections_render_their_own_messages() {
    let site = Site::empty();
    site.cli(&["init"]);
    site.cli(&["build"]);
    let home = site.read("public/index.html");
    assert!(home.contains(r#"class="home-grid home-grid-empty""#));
    assert!(home.contains("No articles have been published yet."));
    for (file, heading, introduction, message) in [
        (
            "public/articles/index.html",
            "Archive",
            "Every article on My Torchietto.",
            "No articles have been published yet.",
        ),
        (
            "public/pages/index.html",
            "Directory",
            "Every permanent page on My Torchietto.",
            "No pages have been published yet.",
        ),
        (
            "public/tags/index.html",
            "Topics",
            "Every topic on My Torchietto.",
            "No tags are available yet.",
        ),
    ] {
        let html = site.read(file);
        assert!(html.contains(&format!(r#"<p class="eyebrow">{heading}</p>"#)));
        assert!(html.contains(introduction), "{file}: {introduction}");
        assert!(html.contains(message), "{file}: {message}");
    }
    assert!(
        site.read("public/tags/index.html")
            .contains(r#"class="tag-grid tag-index""#)
    );
}

#[test]
fn a_single_untagged_article_hides_the_secondary_home_collections() {
    let site = Site::empty();
    site.cli(&["init"]);
    site.write(
        "content/articles/2026/01/01/first/article.md",
        "# First\n\nFirst article.",
    );
    site.cli(&["build"]);
    let home = site.read("public/index.html");
    assert!(home.contains(r#"class="featured-article""#));
    assert!(home.contains(r#"class="home-grid home-grid-empty""#));
    assert!(!home.contains(r#"class="home-archive""#));
    assert!(!home.contains(r#"class="home-tags""#));
    assert!(!home.contains("No articles have been published yet."));
}

#[test]
fn preview_disallows_machine_output_and_validates_repeated_hosts() {
    let site = Site::empty();
    let reply = site.expect_status(&["preview"], 2);
    assert!(text(&reply, &["error", "message"]).contains("unavailable for preview"));
    assert!(
        human(
            &site,
            &["preview", "--host=localhost", "--host=localhost"],
            2
        )
        .contains("invalid preview option")
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_arguments_report_usage_errors() -> Result<(), Box<dyn std::error::Error>> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let site = Site::empty();
    for json in [true, false] {
        let mut command = Command::new(BIN);
        command
            .current_dir(site.root())
            .args(["new", "page"])
            .arg(OsStr::from_bytes(b"caf\xff"));
        if json {
            command.arg("--json");
        }
        let output = command.output()?;
        assert_eq!(output.status.code(), Some(2));
        if json {
            let response = torchietto_model::json::parse(std::str::from_utf8(&output.stdout)?)?;
            assert_eq!(
                response.get("error")?.get("code")?.text()?,
                "cli.invalid_arguments"
            );
        } else {
            assert!(String::from_utf8_lossy(&output.stderr).contains("UTF-8"));
        }
    }
    Ok(())
}

#[test]
fn advertised_slug_constraints_apply_before_writing_drafts()
-> Result<(), Box<dyn std::error::Error>> {
    let site = Site::empty();
    site.cli(&["init"]);
    let content = site.cli(&["inspect", "content"]);
    let slug = content.get("slug")?;
    let limit = slug.get("max_length")?.natural()?;
    assert_eq!(limit, 255);
    let reserved = slug.get("reserved")?.list()?;
    for name in [
        "articles",
        "con",
        "aux",
        "lpt9",
        "com1",
        &"a".repeat(limit + 1),
    ] {
        assert!(name.len() > limit || reserved.contains(&name.into()));
        site.expect_status(&["new", "page", name], 2);
    }
    assert!(snapshot(&site.root().join("content/pages")).is_empty());
    let limits = content.get("limits")?;
    assert_eq!(limits.get("articles")?.natural()?, 1000);
    let chars = limits.get("title_characters")?.natural()?;
    let name = format!("{}-end", "a".repeat(chars - 1));
    site.cli(&["new", "page", &name]);
    let path = format!("content/pages/{name}/page.md");
    let draft = site.read(&path);
    let heading = draft
        .split_once("\n+++\n")
        .expect("draft front matter")
        .1
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .expect("draft title");
    assert_eq!(heading.len(), chars - 1);
    assert_eq!(heading, heading.trim());
    site.write(&path, draft + "A finished page.");
    site.cli(&["validate"]);
    Ok(())
}

#[test]
fn json_errors_retain_source_locations_and_messages() -> Result<(), Box<dyn std::error::Error>> {
    for (path, source, line, detail) in [
        (
            "site/theme/templates/page.html",
            "ok\n{{unclosed",
            2,
            "unterminated placeholder",
        ),
        (
            "site/theme/templates/page.html",
            "ok\n\n{{bad}}",
            3,
            "unknown root field 'bad'",
        ),
        (
            "content/pages/about/page.md",
            "# Title\n\n### Skip",
            3,
            "heading skips level 2",
        ),
    ] {
        let site = Site::journal();
        site.write(path, source);
        let response = site.expect_status(&["validate"], 1);
        let error = response.get("error")?;
        assert_eq!(error.get("path")?.text()?, path);
        assert_eq!(error.get("line")?.natural()?, line);
        assert_eq!(error.get("detail")?.text()?, detail);
        assert!(error.get("message")?.text()?.contains(detail));
    }
    Ok(())
}

#[test]
fn json_formatted_errors_distinguish_front_matter_and_nested_assets()
-> Result<(), Box<dyn std::error::Error>> {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    let original = site.read(&source);
    site.write(
        &source,
        "+++\r\ntags = [\r\n'é',\r\n42]\r\n+++\r\n# Title\r\n\r\nBody",
    );
    let response = site.expect_status(&["validate"], 1);
    let error = response.get("error")?;
    assert_eq!(error.get("path")?.text()?, source);
    assert_eq!(error.get("line")?.natural()?, 4);
    assert_eq!(error.get("detail")?.text()?, "expected a string in tags");
    site.write(&source, original);
    let cover = format!("{ARTICLE}/cover.webp");
    site.write(&cover, "bad data");
    let response = site.expect_status(&["validate"], 1);
    let error = response.get("error")?;
    assert!(
        error
            .get("path")?
            .text()?
            .replace('\\', "/")
            .ends_with(&cover)
    );
    assert!(error.get("line").is_err());
    assert!(error.get("message")?.text()?.contains(&source));
    Ok(())
}

#[test]
fn json_points_to_the_template_when_layout_expansion_invalidates_the_head()
-> Result<(), Box<dyn std::error::Error>> {
    let site = Site::journal();
    let path = "site/theme/layout.html";
    site.write(
        path,
        "<head>{{site.title}}\n{{head}}</head><body>{{body}}</body>",
    );
    let response = site.expect_status(&["build"], 1);
    let error = response.get("error")?;
    assert_eq!(error.get("path")?.text()?, path);
    assert_eq!(error.get("line")?.natural()?, 2);
    assert!(error.get("detail")?.text()?.contains("inside <head>"));
    Ok(())
}

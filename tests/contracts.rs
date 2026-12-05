//! End-to-end contracts for the executable selected by Cargo's current profile and target.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Contract failures include the expected fixture or response shape."
)]

#[path = "contracts/assets.rs"]
mod assets;
#[path = "contracts/catalog.rs"]
mod catalog;
#[path = "contracts/cli.rs"]
mod cli;
#[path = "contracts/covers.rs"]
mod covers;
#[path = "contracts/preview.rs"]
mod preview;
#[path = "contracts/regressions.rs"]
mod regressions;
#[path = "contracts/support.rs"]
mod support;
#[path = "../tools/workspace.rs"]
mod workspace;

use std::fs;
use support::*;
use torchietto_model::json::{Json, strings};

#[test]
fn inspection_and_theme_inheritance() {
    let empty = Site::empty();
    let filter = format!("--template={CARD}");
    let default = empty.cli(&["inspect", "theme", &filter]);
    let template = field(&default, &["files", CARD]);
    let bundled = text(template, &["source"]);
    assert!(bundled.contains("{{title}}"));
    assert_eq!(
        fs::read_dir(empty.root())
            .expect("read the empty workspace")
            .count(),
        0
    );

    let site = Site::journal();
    site.cli(&["theme", "export", CARD]);
    let card = format!("site/theme/{CARD}");
    assert_eq!(site.read(&card), bundled);
    assert_eq!(
        text(
            &site.expect_status(&["theme", "export", CARD], 1),
            &["error", "code"]
        ),
        "theme.failed"
    );
    let source = "{{! scope item}}\n<li class=\"custom-card\">{{title}}</li>";
    site.write(&card, source);
    let before = snapshot(site.root());
    let data = site.cli(&["inspect", "theme", "--effective"]);
    assert_eq!(text(&data, &["files", CARD, "source"]), source);
    assert_eq!(text(&data, &["files", CARD, "origin"]), "override");
    assert_eq!(
        text(&data, &["files", "partials/header.html", "origin"]),
        "bundled"
    );
    assert_eq!(
        text(&data, &["fields", text(template, &["scope"]), "title"]),
        "text"
    );
    assert!(
        field(&data, &["engine_defaults", "colors"])
            .get("--color-accent")
            .is_ok()
    );
    assert_eq!(snapshot(site.root()), before);
    site.cli(&["build"]);
    assert!(
        site.read("public/articles/index.html")
            .contains("<li class=\"custom-card\">Tides &lt;today&gt;</li>")
    );
    let home = site.read("public/index.html");
    assert!(home.contains("data-theme-toggle"));
    for icon in ["favicon.ico", "favicon.svg"] {
        assert!(home.contains(&format!(r#"<link rel="icon" href="/notes/{icon}""#)));
        assert!(site.root().join("public").join(icon).is_file());
    }
}

#[test]
fn item_layout_is_used_for_articles_and_pages() {
    let site = Site::journal();
    site.write("site/theme/assets/logo name.svg", "<svg/>");
    site.write(
        "site/theme/templates/essay.html",
        r#"<aside>{{item.title}} <img src="{{asset "assets/logo name.svg"}}"></aside>"#,
    );
    site.write("site/site.js", "void 1;");
    site.write("site/theme/theme.js", "void 2;");
    for source in [
        format!("{ARTICLE}/article.md"),
        "content/pages/about/page.md".into(),
    ] {
        site.set_toml(&source, "layout", "'templates/essay.html'");
    }
    site.cli(&["build"]);
    for page in ["about", "articles/tide-tables"] {
        let html = site.read(&format!("public/{page}/index.html"));
        assert!(html.contains("<aside>"));
        assert!(html.contains("src=\"/notes/assets/site/logo%20name.svg\""));
        let (_, script) = html
            .split_once("<script defer src=\"/notes/assets/theme.")
            .expect("theme script URL");
        let (digest, rest) = script
            .split_once(".js\"></script>")
            .expect("theme script closing tag");
        assert_fingerprint(digest);
        assert!(
            rest.trim_start()
                .starts_with("<script defer src=\"/notes/assets/site.")
        );
        assert!(html.contains(&format!("href=\"https://example.org/notes/{page}/\"")));
    }
}

#[test]
fn agents_can_discover_commands_without_creating_a_workspace() {
    let site = Site::empty();
    let caps = site.cli(&["inspect", "capabilities"]);
    assert!(
        field(&caps, &["inspection_subjects"])
            .list()
            .expect("list of inspection subjects")
            .contains(&"assets".into())
    );
    assert_eq!(
        text(&caps, &["customization", "asset_sources"]),
        "site/src/"
    );
    let config = site.cli(&["inspect", "config"]);
    assert_eq!(text(&config, &["syntax"]), "TOML, UTF-8");
    for key in field(&config, &["required"])
        .list()
        .expect("required configuration keys")
    {
        assert!(
            field(&config, &["starter_values"])
                .get(key.text().expect("configuration key name"))
                .is_ok()
        );
    }
    assert_eq!(
        text(
            &site.cli(&["inspect", "content"]),
            &["types", "page", "metadata"]
        ),
        "TOML front matter"
    );
    assert_eq!(
        field(&site.cli(&["inspect", "assets"]), &["entries"]),
        &strings(["main.css", "main.mjs"])
    );
    site.expect_status(&["inspect", "assets", "--template=theme.css"], 2);
    assert_eq!(
        fs::read_dir(site.root())
            .expect("read the inspection workspace")
            .count(),
        0
    );
}

#[test]
fn invalid_themes_report_the_source_and_preserve_the_publication() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for (name, source, needle) in [
        (CARD, "{{! scope item}}\n{{unknown}}", "unknown"),
        (
            CARD,
            "{{! scope item}}\n{{> partials/article-card.html}}",
            "recursive",
        ),
        ("layout.html", "<head></head>{{head}}", "inside <head>"),
        (
            "layout.html",
            "<head><noscript>stray text</noscript>{{head}}</head>",
            "inside <head>",
        ),
        (
            "layout.html",
            "<head>stray text {{head}}</head>",
            "inside <head>",
        ),
        (
            "layout.html",
            "<head>{{site.title}}{{head}}</head>",
            "inside <head>",
        ),
        (
            "layout.html",
            "<head><!-- {{head}} --></head>",
            "inside <head>",
        ),
        (
            "layout.html",
            "<head>{{#if title}}{{head}}{{/if}}</head>",
            "inside <head>",
        ),
    ] {
        let path = format!("site/theme/{name}");
        site.write(&path, source);
        let message = site.error(&["build"]);
        assert!(
            message.contains(name) && message.contains(needle),
            "{message}"
        );
        if name == CARD {
            assert!(message.contains(":2:"), "{message}");
        }
        assert_eq!(snapshot(&public), before);
        fs::remove_file(site.root().join(&path)).expect("remove the failing theme override");
    }
    fs::rename(&public, site.root().join(".torchietto-previous"))
        .expect("simulate an interrupted activation");
    site.write(".torchietto-stage/incomplete", "partial");
    site.cli(&["build"]);
    assert_eq!(snapshot(&public), before);
    assert!(!site.root().join(".torchietto-previous").exists());
}

#[test]
fn private_attachments_fail_before_the_publication_is_replaced() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for (dir, filename) in [
        (ARTICLE, ".settings"),
        (ARTICLE, "downloads/.draft/private.txt"),
        (ARTICLE, "article.md~"),
        ("content/pages/about", "notes.BAK"),
        ("content/pages/about", "#page.md#"),
    ] {
        let rel = format!("{dir}/{filename}");
        site.write(&rel, "working copy");
        assert!(site.error(&["build"]).contains(&rel));
        assert_eq!(snapshot(&public), before);
        fs::remove_file(site.root().join(rel)).expect("remove working copy");
    }
    site.cli(&["build"]);
}

#[test]
fn a_build_waiting_for_the_publication_lock_reads_the_latest_content() -> std::io::Result<()> {
    let site = Site::journal();
    site.cli(&["build"]);
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(site.root().join(".torchietto-publish.lock"))?;
    lock.lock()?;
    let mut build = std::process::Command::new(BIN)
        .current_dir(site.root())
        .args(["build", "--json"])
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert!(build.try_wait()?.is_none());
    site.write_body(
        "content/pages/about/page.md",
        "Edited while the build was waiting.",
    );
    drop(lock);
    let result = build.wait_with_output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert!(
        site.read("public/about/index.html")
            .contains("Edited while the build was waiting.")
    );
    Ok(())
}

#[test]
fn only_directory_indexes_supply_directory_links() {
    let site = Site::journal();
    site.write(&format!("{ARTICLE}/search-index.html"), "search");
    site.write(&format!("{ARTICLE}/guide/index.html"), "guide");
    let source = format!("{ARTICLE}/article.md");
    site.write_body(&source, "[Missing](search-)");
    assert!(
        site.error(&["validate"])
            .contains("unresolved internal link")
    );
    site.write_body(&source, "[Search](search-index.html) and [Guide](guide/)");
    site.cli(&["build"]);
}

#[test]
fn portable_publication_checks_files_and_parent_directories_across_asset_roots() {
    let site = Site::journal();
    site.write("site/theme/assets/Images", "download");
    site.write("site/assets/images/logo.svg", "<svg/>");
    assert!(site.error(&["validate"]).contains("output path collision"));
    fs::remove_file(site.root().join("site/theme/assets/Images")).expect("remove file");
    site.write("site/theme/assets/Images/banner.svg", "<svg/>");
    assert!(site.error(&["validate"]).contains("output path collision"));
    fs::remove_dir_all(site.root().join("site/theme/assets/Images")).expect("remove directory");
    site.write("site/theme/assets/images/banner.svg", "<svg/>");
    site.cli(&["build"]);
}

#[test]
fn invalid_edit_after_interruption_restores_public() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    fs::rename(&public, site.root().join(".torchietto-previous"))
        .expect("simulate an interrupted activation");
    site.write("site/theme/layout.html", "<p>Missing shell</p>");
    site.expect_status(&["build"], 1);
    assert_eq!(snapshot(&public), before);
}

#[test]
fn authoring_validates_drafts_dates_covers_and_links() {
    let site = Site::journal();
    site.expect_status(&["new", "page", "tags"], 2);
    site.expect_status(&["new", "article", "test", "--date=2026-02-29"], 2);
    site.expect_status(&["--json", "inspect", "theme"], 2);
    let draft = ["new", "article", "test", "--date=2024-02-29"];
    let result = site.cli(&draft);
    assert_eq!(field(&result, &["incomplete"]), &Json::Bool(true));
    let [source] = field(&result, &["created"]).list().expect("draft paths") else {
        panic!("expected one Markdown source");
    };
    let source = source.text().expect("Markdown source path");
    let template = site.read(source);
    assert!(template.contains("date = 2024-02-29"));
    assert!(template.contains("# Test"));
    site.expect_status(&draft, 1);
    site.expect_status(&["validate"], 1);
    let line = template.lines().count() + 1;
    site.write(source, format!("{template}[Missing](nowhere.txt)"));
    assert!(
        site.error(&["validate"])
            .contains(&format!("{source}:{line}"))
    );
    site.write(source, format!("{template}[About](/about/)"));
    site.cli(&["validate"]);
    site.write(
        source,
        template.replace("tags = []", "cover = true") + "About.",
    );
    assert!(site.error(&["validate"]).contains("cover"));
}

#[test]
fn long_unclosed_markdown_markers_are_rendered_literally() {
    let site = Site::journal();
    for source in ["[".repeat(4096) + "](unclosed", "*a ".repeat(4096)] {
        site.write_body("content/pages/about/page.md", &source);
        site.cli(&["build"]);
        assert!(
            site.read("public/about/index.html")
                .contains(&format!("<p>{source}</p>"))
        );
    }
}

#[test]
fn configuration_and_internal_links_respect_the_deployment_url() {
    let site = Site::journal();
    let cfg = "site/config.toml";
    let original = site.read(cfg);
    for url in [
        "http://example.org",
        "https://user@example.org",
        "https://example.org/notes/../outside",
        "https://example.org:invalid",
        "https://example.org/encoded%2fslash",
    ] {
        site.set_toml(cfg, "url", &format!("'{url}'"));
        assert!(site.error(&["validate"]).contains(cfg), "{url}");
    }
    site.write(cfg, original);
    site.set_toml(cfg, "csp", "false");
    let page = "content/pages/about/page.md";
    site.write_body(
        page,
        "[Other site](https://example.org/outside/) and [encoded dot](/articles/tide-tables/%2e)",
    );
    site.cli(&["build"]);
    assert!(
        !site
            .read("public/about/index.html")
            .contains("Content-Security-Policy")
    );
    site.write_body(page, "[Missing](https://example.org:443/notes/missing/)");
    assert!(
        site.error(&["validate"])
            .contains("unresolved internal link")
    );
}

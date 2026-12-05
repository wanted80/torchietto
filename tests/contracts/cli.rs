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

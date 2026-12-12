use super::support::*;
use std::fs;

#[test]
fn config_validates_profiles_site_language_and_policy() {
    let site = Site::journal();
    let cfg = "site/config.toml";
    let original = site.read(cfg);
    site.write(cfg, "title =");
    assert!(
        site.error(&["validate"])
            .contains("site/config.toml: line 1")
    );
    site.write(cfg, "# Empty site settings\n");
    assert!(
        site.error(&["validate"])
            .contains("site/config.toml: missing field 'title'")
    );
    site.write(cfg, &original);
    let many = format!("[{}]", ["'entry'"; 33].join(", "));
    for (field, value, message) in [
        (
            "heading_menu",
            "'top'",
            "line 1: expected 'off', 'left' or 'right'",
        ),
        ("heading_menu", "true", "expected 'off', 'left' or 'right'"),
        ("language", "'en-x'", "invalid language tag"),
        ("articles", "0", "must be positive"),
        ("profiles", "false", "expected an array of profiles"),
        ("profiles", "[true]", "expected a table"),
        ("profiles", "[{label='No URL'}]", "missing field 'url'"),
        ("csp", "true", "expected a table"),
        ("profiles", many.as_str(), "too many profile links"),
        ("profiles", "[{extra = true}]", "unknown field 'extra'"),
        (
            "profiles",
            "[{url='https://example.net', icon=1}]",
            "expected a string for 'icon'",
        ),
        (
            "profiles",
            "[{url='https://example.net/?q=a b', label='A'}]",
            "invalid profile URL",
        ),
        (
            "profiles",
            "[{url='https://example.net', icon='unknown'}]",
            "unknown profile icon",
        ),
        (
            "profiles",
            "[{url='https://example.net'}]",
            "requires label or icon",
        ),
        ("csp", &format!("{{img-src = {many}}}"), "too many origins"),
        (
            "csp",
            "{font-src = ['https://example.net/fonts']}",
            "expected HTTPS origin",
        ),
        ("author", "''", "trimmed, nonempty"),
        ("articles", "-1", "expected a nonnegative integer"),
        ("description", "2026-01-02", "expected a string"),
        ("unknown", "true", "line 1: unknown field"),
    ] {
        site.set_toml(cfg, field, value);
        assert!(site.error(&["validate"]).contains(message), "{field}");
        site.write(cfg, &original);
    }
    let profiles = [
        "github",
        "mastodon",
        "bluesky",
        "linkedin",
        "instagram",
        "youtube",
        "x",
        "/dev/null",
        "generic",
    ]
    .map(|icon| format!("{{url='https://example.net', icon='{icon}'}}"));
    site.set_toml(cfg, "profiles", &format!("[{}]", profiles.join(", ")));
    site.set_toml(cfg, "language", "'fr-CA'");
    site.set_toml(cfg, "csp", "{img-src = ['https://images.example.net']}");
    site.cli(&["build"]);
    let html = site.read("public/index.html");
    assert!(html.contains("lang=\"fr-CA\""));
    assert!(html.contains("https://images.example.net"));
    assert_eq!(html.matches("href=\"https://example.net\"").count(), 9);
    assert_eq!(
        html.matches("aria-label=\"https://example.net\"").count(),
        9
    );
    assert!(!html.contains("<span>https://example.net</span>"));
}

#[test]
fn article_validation_reports_the_source_of_metadata_errors() {
    let site = Site::journal();
    let meta = format!("{ARTICLE}/article.md");
    let original = site.read(&meta);
    for (field, value, detail) in [
        ("layout", "'/wrong'", "layout must name"),
        ("date", "1999-01-01", "match directory date"),
        (
            "tags",
            "['a','b','c','d','e','f','g','h','i']",
            "eight tags",
        ),
        ("tags", "[' news ']", "invalid tag label"),
        ("tags", "['Rust','rust']", "duplicate tag"),
        ("tags", "['---']", "empty tag slug"),
        ("cover", "false", "alt requires cover"),
        ("cover", "'true'", "invalid type"),
        ("alt", "''", "trimmed, nonempty"),
        ("title", "' '", "trimmed, nonempty"),
    ] {
        site.set_toml(&meta, field, value);
        let message = site.error(&["validate"]);
        assert!(
            message.contains(&meta) && message.contains(detail),
            "{message}"
        );
        site.write(&meta, &original);
    }
    site.write(
        &meta,
        original
            .lines()
            .filter(|line| !line.starts_with("alt = "))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    site.cli(&["build"]);
    assert!(
        site.read("public/articles/tide-tables/index.html")
            .contains(r#"property="og:image:alt" content="""#)
    );
}

#[test]
fn catalog_checks_the_structure_and_unique_routes() {
    let site = Site::journal();
    let root = site.root();
    for (dir, detail) in [
        ("content/articles/abcd", "invalid year"),
        ("content/articles/2026/13", "invalid month"),
        (
            "content/articles/2026/01/42",
            "invalid article directory date",
        ),
        ("content/articles/2026/12/31/tide-tables", "duplicate route"),
    ] {
        let path = root.join(dir);
        fs::create_dir_all(&path).expect("make content directory");
        assert!(site.error(&["validate"]).contains(detail));
        fs::remove_dir_all(path).expect("remove fixture");
    }
    for dir in [
        "content/pages",
        "content/articles",
        "content/articles/2026",
        "content/articles/2026/09",
        "content/articles/2026/09/10",
    ] {
        site.write(&format!("{dir}/README.txt"), "Describes this collection");
    }
    site.cli(&["new", "page", "contact"]);
    let meta = "content/pages/contact/page.md";
    site.write(meta, "+++\nmenu_order = 0\n+++\n# Contact\n\nGet in touch.");
    assert!(
        site.error(&["validate"])
            .contains("menu_order must be positive")
    );
    site.set_toml(meta, "menu_order", "1");
    assert!(site.error(&["validate"]).contains("duplicate menu_order"));
    site.set_toml(meta, "menu_order", "2");
    site.set_toml(
        &format!("{ARTICLE}/article.md"),
        "tags",
        "['Edition 2', 'Edition 10', 'Edition 02a', 'Edition 2b']",
    );
    site.cli(&["build"]);
    let tags = site.read("public/tags/index.html");
    assert!(
        tags.find(">Edition 2<").expect("Edition 2")
            < tags.find(">Edition 10<").expect("Edition 10")
    );
    site.write(&format!("{ARTICLE}/INDEX.HTML"), "collides with article");
    assert!(site.error(&["validate"]).contains("reserved output name"));
}

#[test]
fn catalog_rejects_missing_sources_conflicting_labels_and_excess_files() {
    let site = Site::journal();
    let meta = format!("{ARTICLE}/article.md");
    site.set_toml(&meta, "layout", "true");
    assert!(site.error(&["validate"]).contains("expected a string"));
    let site = Site::journal();
    let other = "content/articles/2026/09/10/other";
    super::workspace::copy_tree(&site.root().join(ARTICLE), &site.root().join(other))
        .expect("prepare catalog fixture");
    site.set_toml(&meta, "tags", "['News']");
    site.set_toml(&format!("{other}/article.md"), "tags", "['news']");
    assert!(
        site.error(&["validate"])
            .contains("inconsistent tag labels")
    );
    fs::remove_dir_all(site.root().join(other)).expect("prepare catalog fixture");
    for i in 0..129 {
        site.write(&format!("{ARTICLE}/note-{i}.txt"), "");
    }
    assert!(site.error(&["validate"]).contains("too many attachments"));
    fs::remove_file(site.root().join("content/pages/about/page.md"))
        .expect("prepare catalog fixture");
    assert!(
        site.error(&["validate"])
            .contains("page.md: missing required file")
    );
    for i in 0..50 {
        fs::create_dir(site.root().join(format!("content/pages/page-{i}")))
            .expect("prepare catalog fixture");
    }
    assert!(
        site.error(&["validate"])
            .contains("catalog exceeds page or article limit")
    );
}

#[test]
fn invalid_author_text_and_folder_slugs_report_the_input_path() {
    let site = Site::journal();
    let meta = format!("{ARTICLE}/article.md");
    site.write(&meta, "An opening paragraph without a title.");
    assert!(site.error(&["validate"]).contains(&meta));
    site.write(&meta, [0xff]);
    assert!(site.error(&["validate"]).contains(&meta));
    fs::create_dir(site.root().join("content/pages/Bad")).expect("add invalid slug");
    assert!(site.error(&["validate"]).contains("content/pages/Bad"));
}

#[test]
fn unavailable_item_layout_names_the_document() {
    let site = Site::journal();
    site.set_toml(
        &format!("{ARTICLE}/article.md"),
        "layout",
        "'templates/absent.html'",
    );
    let error = site.error(&["build"]);
    assert!(
        error.contains(&format!("{ARTICLE}/article.md")) && error.contains("templates/absent.html")
    );
}

#[test]
fn equivalent_toml_front_matter_publishes_identical_sites() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    let source = format!("{ARTICLE}/article.md");
    let original = site.read(&source);
    let (_, body) = original.split_once("\n+++\n").expect("front matter");
    let header = "+++\r\ntitle = 'Tides <today>' # raw title\r\ndescription = \"\"\"Morning measurements from the pier.\"\"\"\r\ndate = '2026-09-10'\r\ntags = [\r\n  'Marée',\r\n]\r\ncover = true\r\nalt = 'Journal cover'\r\n+++\r\n";
    site.write(&source, format!("\u{feff}{header}{body}"));
    site.cli(&["build"]);
    assert_eq!(snapshot(&public), before);
}

#[test]
fn front_matter_reports_malformed_fields_and_preserves_the_publication() {
    let site = Site::empty();
    site.cli(&["init"]);
    let source = "content/articles/2026/01/02/coast/article.md";
    let body = "# Coastal *notes*\n\n[Field notes](/) from the **port**, with `code` and ~~crossed text~~.\n\n## Next\n\nMore.";
    site.write(source, body);
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    let html = site.read("public/articles/coast/index.html");
    assert_eq!(html.matches(">Coastal notes</h1>").count(), 1);
    assert!(html.contains("<h2 id=\"article-coast--next\" tabindex=\"-1\">Next</h2>"));
    assert!(html.contains("Field notes from the port, with code and crossed text."));
    for (header, expected) in [
        ("extra = 5", "line 2: unknown field"),
        (
            "tags = ['a','b','c','d','e','f','g','h','i']",
            "line 2: at most eight",
        ),
        ("description = ''", "line 2: 'description'"),
        ("cover = true\nalt = ''", "line 2: cover=true"),
        ("title = 3", "line 2: expected a string"),
        (
            "date = 2026-01-03",
            "line 2: date must match directory date",
        ),
        ("tags = 'wrong'", "line 2: invalid type"),
        ("tags = [\n42]", "line 3: expected a string"),
        ("tags = [", "line"),
        ("tags = []\ntags = []", "line 3"),
    ] {
        site.write(source, format!("+++\n{header}\n+++\n{body}"));
        let error = site.error(&["build"]);
        assert!(
            error.contains(source) && error.contains(expected),
            "{error}"
        );
        assert_eq!(snapshot(&public), before);
    }
    for (data, error) in [
        ("+++\ntags = []".to_owned(), "expected closing +++"),
        (
            format!("+++\n#{}\n+++\n{body}", "a".repeat(16_384)),
            "16 KiB",
        ),
        ("a".repeat(262_145), "256 KiB"),
        (
            "+++\ntags = []\n+++\n# Notes\n\n```rust\n".to_owned(),
            "line 6: unclosed code fence",
        ),
        ("A paragraph only.".to_owned(), "start with a # heading"),
        ("# No description\n\n---".to_owned(), "opening paragraph"),
    ] {
        site.write(source, data);
        assert!(site.error(&["validate"]).contains(error));
    }
    site.write(source, format!("# Été\n\n{}", "é".repeat(321)));
    site.cli(&["build"]);
    assert!(
        site.read("public/articles/coast/index.html")
            .contains(&format!("{}…", "é".repeat(319)))
    );
    let page = "content/pages/about/page.md";
    site.write(page, "+++\nmenu_order = -1\n+++\n# About\n\nBody.");
    assert!(
        site.error(&["validate"])
            .contains("line 2: menu_order must be a positive integer")
    );
}

#[test]
fn fresh_checkouts_build_with_any_combination_of_empty_collections() {
    for (pages, articles) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let site = Site::empty();
        site.cli(&["init"]);
        // A checkout contains only the tracked files.
        fs::remove_dir_all(site.root().join("content")).expect("omit empty directories");
        if pages != 0 {
            site.write("content/pages/about/page.md", "# About\n\nHere.");
        }
        if articles != 0 {
            site.write(&format!("{ARTICLE}/article.md"), "# Notes\n\nToday.");
        }
        let before = snapshot(site.root());
        site.cli(&["validate"]);
        assert_eq!(snapshot(site.root()), before);
        let built = site.cli(&["build"]);
        for (key, n) in [("pages", pages), ("articles", articles)] {
            assert_eq!(field(&built, &["counts", key]).natural(), Ok(n));
        }
    }
}

#[test]
fn misplaced_sources_cannot_silently_remove_a_publication() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    let source = site.read(&format!("{ARTICLE}/article.md"));
    fs::remove_dir_all(site.root().join(ARTICLE)).expect("relocate article");
    for path in [
        "content/article.md",
        "content/pages/page.md",
        "content/articles/notes.md",
        "content/articles/2026/article.md",
        "content/articles/2026/09/article.md",
        "content/articles/2026/09/10/article.md",
    ] {
        site.write(path, &source);
        for action in ["validate", "build"] {
            let error = site.error(&[action]);
            assert!(
                error.contains(path) && error.contains("misplaced Markdown"),
                "{error}"
            );
        }
        assert_eq!(snapshot(&public), before);
        fs::remove_file(site.root().join(path)).expect("move source");
    }
    site.write("content/pages/about/page.md", "# About\n\nHere.");
    site.write("content/articles/README.md", "Collection notes");
    site.cli(&["validate"]);
}

#[test]
fn duplicate_article_slug_is_rejected_before_creating_a_dated_draft() {
    let site = Site::journal();
    let before = snapshot(site.root());
    let error = site.error(&["new", "article", "tide-tables", "--date=2025-01-01"]);
    assert!(error.contains(ARTICLE) && error.contains("duplicate route"));
    assert!(!site.root().join("content/articles/2025").exists());
    assert_eq!(snapshot(site.root()), before);
}

#[test]
fn nested_configuration_errors_point_at_the_failing_value() -> Result<(), Box<dyn std::error::Error>>
{
    let site = Site::journal();
    let cfg = "site/config.toml";
    let original = site.read(cfg);
    let common = original.split_once("[home]").expect("home table").0;
    for (prefix, tail, problem) in [
        ("[home]\narticles=1\n", "tags=0", "home.tags"),
        ("[home]\narticles=1\n", "extra=true", "unknown field"),
        ("[home]\n", "articles=1", "missing field"),
        ("[csp]\n", "img-src=0", "array of origins"),
        ("[csp]\nimg-src=[\n", "123]", "string for an origin"),
        (
            "[csp]\nimg-src=[\n'https://ok.example',\n",
            "'http://invalid.example']",
            "HTTPS URL",
        ),
        (
            "[[profiles]]\nurl='https://example.net'\n",
            "icon='wrong'",
            "unknown profile icon",
        ),
        (
            "[[profiles]]\nurl='https://example.net'\n",
            "label='  '",
            "trimmed",
        ),
        (
            "[[profiles]]\nlabel='Été'\n",
            "url='http://example.net'",
            "HTTPS URL",
        ),
    ] {
        let head = if prefix.starts_with("[home]") {
            common
        } else {
            &original
        };
        let source = format!("{head}{prefix}{tail}\n");
        site.write(cfg, source.replace('\n', "\r\n"));
        let error = site.expect_status(&["validate"], 1);
        let error = error.get("error")?;
        let line = if problem == "missing field" {
            head.lines().count() + 1
        } else {
            source.lines().count()
        };
        assert_eq!(error.get("line")?.natural()?, line, "{error:?}");
        assert!(error.get("path")?.text()?.replace('\\', "/").ends_with(cfg));
        assert!(error.get("detail")?.text()?.contains(problem), "{error:?}");
    }
    Ok(())
}

#[test]
fn a_file_in_place_of_a_collection_cannot_erase_the_publication() -> std::io::Result<()> {
    for collection in ["content/pages", "content/articles"] {
        let site = Site::journal();
        site.cli(&["build"]);
        let public = site.root().join("public");
        let before = snapshot(&public);
        fs::rename(site.root().join(collection), site.root().join("saved"))?;
        site.write(collection, "placeholder");
        let error = site.expect_status(&["build"], 1);
        assert_eq!(text(&error, &["error", "path"]), collection);
        assert!(text(&error, &["error", "detail"]).contains("directory"));
        assert_eq!(snapshot(&public), before);
    }
    Ok(())
}

#[test]
fn misspelled_collections_cannot_replace_the_last_publication() -> std::io::Result<()> {
    for (correct, misplaced) in [
        ("content/pages", "content/Pages"),
        ("content/articles", "content/Articles"),
        ("content/pages", "content/pages-typo"),
        ("content", "Content"),
    ] {
        let site = Site::empty();
        site.cli(&["init"]);
        site.write("content/pages/about/page.md", "# About\n\nHere.");
        site.write(&format!("{ARTICLE}/article.md"), "# Tides\n\nToday.");
        site.cli(&["build"]);
        let public = site.root().join("public");
        let before = snapshot(&public);
        // Use an intermediate name so case-only moves also work on macOS and Windows.
        let temp = site.root().join("moving");
        fs::rename(site.root().join(correct), &temp)?;
        fs::rename(&temp, site.root().join(misplaced))?;
        for action in ["validate", "build"] {
            let error = site.expect_status(&[action], 1);
            assert_eq!(text(&error, &["error", "path"]), misplaced);
            assert_eq!(snapshot(&public), before);
        }
        fs::rename(site.root().join(misplaced), &temp)?;
        fs::rename(&temp, site.root().join(correct))?;
        site.cli(&["build"]);
        assert_eq!(snapshot(&public), before);
    }
    Ok(())
}

#[test]
fn concurrent_drafts_serialize_the_slug_check_across_dates() -> std::io::Result<()> {
    use std::process::{Command, Stdio};

    let site = Site::empty();
    site.cli(&["init"]);
    site.cli(&["build"]);
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(site.root().join(".torchietto-publish.lock"))?;
    lock.lock()?;
    let start = |date: &str| {
        Command::new(BIN)
            .current_dir(site.root())
            .args(["new", "article", "coast", date, "--json"])
            .stdout(Stdio::piped())
            .spawn()
    };
    let mut first = start("--date=2025-01-01")?;
    let mut second = start("--date=2026-02-02")?;
    std::thread::sleep(std::time::Duration::from_millis(250));
    let waiting = first.try_wait()?.is_none() && second.try_wait()?.is_none();
    drop(lock);
    let mut results = [first.wait_with_output()?, second.wait_with_output()?];
    assert!(waiting, "both writers must wait for the workspace lock");
    results.sort_by_key(|r| r.status.code());
    assert_eq!(results[0].status.code(), Some(0));
    assert_eq!(results[1].status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&results[1].stdout).contains("duplicate route /articles/coast/")
    );

    let articles = site.root().join("content/articles");
    assert_eq!(
        fs::read_dir(&articles)?.count(),
        1,
        "the loser created a year"
    );
    let files = snapshot(&articles);
    assert_eq!(files.len(), 1);
    let (path, body) = files.first_key_value().expect("one complete draft");
    let mut finished = body.clone();
    finished.extend_from_slice(b"The coast.\n");
    fs::write(articles.join(path), finished)?;
    site.cli(&["validate"]);
    Ok(())
}

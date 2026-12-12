use super::support::*;
use std::fs;

#[test]
fn heading_menu_links_to_body_headings_on_detail_pages() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    let body = "# Marée & **tide**\n\n## [North](/about/)\n\n> ### Marée & *tide*\n\n# Marée & tide 2\n\n# 🌊\n\n# ☀️\n\n# ❤️\n\n# ![](cover.webp)";
    let sections = [
        ("marée-tide", "Marée &amp; tide"),
        ("north", "North"),
        ("marée-tide--2", "Marée &amp; tide"),
        ("marée-tide-2", "Marée &amp; tide 2"),
        ("_1f30a", "🌊"),
        ("_2600_fe0f", "☀️"),
        ("_2764_fe0f", "❤️"),
    ];
    let article = "public/articles/tide-tables/index.html";
    let menu = "class=\"heading-menu\"";
    for (side, intro) in [("right", ""), ("left", "# New introduction\n\n")] {
        site.write_body(&source, &format!("{intro}{body}"));
        site.set_toml("site/config.toml", "heading_menu", &format!("'{side}'"));
        site.cli(&["build"]);
        let html = site.read(article);
        assert!(html.contains(&format!("data-side=\"{side}\"")));
        for (slug, label) in sections {
            let id = format!("article-tide-tables--{slug}");
            assert!(html.contains(&format!("href=\"#{id}\">{label}</a>")));
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1);
        }
        assert_eq!(
            html.matches("href=\"#article-tide-tables--").count(),
            sections.len() + usize::from(!intro.is_empty())
        );
        for page in [
            "public/about/index.html",
            "public/index.html",
            "public/articles/index.html",
        ] {
            assert!(!site.read(page).contains(menu), "{page}");
        }
    }
    site.set_toml("site/config.toml", "heading_menu", "'off'");
    site.cli(&["build"]);
    let html = site.read(article);
    assert!(!html.contains(menu));
    for (slug, _) in sections {
        assert!(html.contains(&format!("id=\"article-tide-tables--{slug}\"")));
    }
}

#[test]
fn rejects_case_aliases_of_required_sources_before_publication() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for (dir, filename, alias) in [
        (ARTICLE, "article.md", "Article.md"),
        ("content/pages/about", "page.md", "PAGE.MD"),
    ] {
        let dir = site.root().join(dir);
        let original = dir.join(filename);
        let other = dir.join(alias);
        fs::rename(&original, dir.join("moving")).expect("move exact name");
        fs::rename(dir.join("moving"), &other).expect("install alias");
        assert!(
            site.error(&["build"])
                .contains(&format!("{alias}: use the exact filename '{filename}'"))
        );
        assert_eq!(snapshot(&public), before);
        fs::rename(other, dir.join("moving")).expect("move alias");
        fs::rename(dir.join("moving"), original).expect("restore original");
    }
}

#[test]
fn documents_keep_their_item_links_in_archives_and_on_the_homepage() {
    let site = Site::journal();
    site.write(&format!("{ARTICLE}/readings.csv"), "tide");
    site.write_body(&format!("{ARTICLE}/article.md"), "[data](readings.csv?next=https://example.net) [plain](readings.csv) [fragment](#main) [offsite](HTTPS://example.net/) [home](/)");
    site.write(
        "site/theme/templates/articles.html",
        "{{#each articles}}{{document}}{{/each}}",
    );
    site.cli(&["build"]);
    for page in [
        "index.html",
        "articles/index.html",
        "articles/tide-tables/index.html",
    ] {
        let html = site.read(&format!("public/{page}"));
        for (url, label) in [
            (
                "/notes/articles/tide-tables/readings.csv?next=https://example.net",
                "data",
            ),
            ("/notes/articles/tide-tables/readings.csv", "plain"),
            ("/notes/articles/tide-tables/#main", "fragment"),
            ("HTTPS://example.net/", "offsite"),
            ("/notes/", "home"),
        ] {
            assert!(
                html.contains(&format!("href=\"{url}\">{label}</a>")),
                "{page}: {url}"
            );
        }
    }
}

#[test]
fn markdown_links_preserve_legacy_filenames_with_unpaired_parentheses() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    site.write(&format!("{ARTICLE}/notes(draft.txt"), "Draft");
    site.write(&format!("{ARTICLE}/notes(draft).txt"), "Notes");
    site.write_body(
        &source,
        concat!(
            "[Download](notes(draft.txt)\n\n",
            "[Read](notes(draft.txt) from last season.)\n\n",
            "[Balanced](notes(draft).txt \"Draft notes\")",
        ),
    );
    site.cli(&["build"]);
    let html = site.read("public/articles/tide-tables/index.html");
    assert!(html.contains(r#"href="/notes/articles/tide-tables/notes(draft.txt">Download</a>"#));
    assert!(html.contains(
        r#"href="/notes/articles/tide-tables/notes(draft.txt">Read</a> from last season.)"#
    ));
    assert!(html.contains(
        r#"href="/notes/articles/tide-tables/notes(draft).txt" title="Draft notes">Balanced</a>"#
    ));
}

#[test]
fn markdown_images_resolve_against_their_source_item_and_deployment_path() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    site.write(&format!("{ARTICLE}/maps/café chart(1).svg"), "<svg/>");
    site.write("site/assets/mark.svg", "<svg/>");
    site.write_body(
        &source,
        "[![Tide **chart** [north pier]](maps/caf%C3%A9%20chart(1).svg)](/about/)\n\n![](/assets/site/mark.svg)",
    );
    site.write_body(
        "content/pages/about/page.md",
        "![Tide chart](../articles/tide-tables/maps/caf%C3%A9%20chart(1).svg )\n\n![Clouds](HTTPS://images.example.org/clouds.svg)",
    );
    let inspection = site.cli(&["inspect", "content"]);
    assert!(
        field(&inspection, &["markdown", "supported"])
            .list()
            .expect("supported Markdown features")
            .iter()
            .any(|value| value.text() == Ok("images"))
    );
    site.cli(&["build"]);
    for path in [
        "public/index.html",
        "public/articles/tide-tables/index.html",
    ] {
        let html = site.read(path);
        assert!(html.contains(concat!(
            r#"<a href="/notes/about/"><img src="/notes/articles/tide-tables/maps/caf%C3%A9%20chart(1).svg""#,
            r#" alt="Tide chart [north pier]"></a>"#
        )));
        assert!(html.contains(r#"<img src="/notes/assets/site/mark.svg" alt="">"#));
    }
    let html = site.read("public/about/index.html");
    assert!(
        html.contains(
            r#"src="/notes/about/../articles/tide-tables/maps/caf%C3%A9%20chart(1).svg""#
        )
    );
    assert!(html.contains(r#"src="HTTPS://images.example.org/clouds.svg""#));
    assert_eq!(
        site.read("public/articles/tide-tables/maps/café chart(1).svg"),
        "<svg/>"
    );
}

#[test]
fn same_origin_image_urls_validate_the_file_with_or_without_user_information() {
    let site = Site::journal();
    let source = "content/pages/about/page.md";
    site.set_toml("site/config.toml", "url", r#""https://example.org/notes""#);
    for origin in ["https://example.org", "https://reader@example.org"] {
        let url = format!("{origin}/notes/about/chart.svg");
        site.write_body(
            source,
            &format!("Harbor notes.\n\n![Map [north pier]]({url})"),
        );
        let error = site.error(&["validate"]);
        assert!(
            error.contains(&format!("unresolved internal image '{url}'")),
            "{error}"
        );
    }

    site.write("content/pages/about/chart.svg", "<svg/>");
    site.cli(&["build"]);
    assert!(
        site.read("public/about/index.html")
            .contains(r#"alt="Map [north pier]""#)
    );
}

#[test]
fn published_markdown_preserves_list_starts_breaks_and_sparse_tables() {
    let site = Site::empty();
    site.cli(&["init"]);
    site.write(
        "content/pages/notes/page.md",
        concat!(
            "# Harbor notes\n\n",
            "Tides & wind  \nfrom the pier.\n\n",
            "4. Fourth\n5. ~~Fifth~~ and *italic*\n\n",
            "-   Parent\n\t- Child\n- [x]literal\n\n",
            "---\n\n```text\nNorth\n```\n\n```\nSouth\n```\n\n",
            "| Name | Height |\n| :--- | ---: |\n| Pier |\n\n",
            "| Head | Only |\n| --- | --- |\n",
        ),
    );
    site.cli(&["build"]);
    let html = site.read("public/notes/index.html");
    for expected in [
        "content=\"Tides &amp; wind from the pier.\"",
        "<ol start=\"4\">",
        "<s>Fifth</s>",
        "<em>italic</em>",
        "<li>Parent\n<ul>\n<li>Child</li>",
        "<li>[x]literal</li>",
        "<hr>",
        "<pre><code class=\"language-text\">North</code></pre>",
        "<pre><code>South</code></pre>",
        "<td class=\"align-left\">Pier</td><td class=\"align-right\"></td>",
    ] {
        assert!(html.contains(expected), "{expected}");
    }
    assert_eq!(html.matches("<tbody>").count(), 1);
}

#[test]
fn markdown_tables_preserve_prose_with_literal_pipes_and_ambiguous_headers() {
    let site = Site::empty();
    site.cli(&["init"]);
    site.write(
        "content/pages/notes/page.md",
        concat!(
            "# Harbor notes\n\n",
            "Use `a|b` before the break.\n---\n\n",
            "Readings this week.\n| Place |\n---\n| Pier |\n",
            "Use `c|d` after the table.\n\n",
            "Water | Location\n--- | invalid\n\n",
            "Place | Height\n--- | --- | ---\n",
        ),
    );
    site.cli(&["build"]);
    let html = site.read("public/notes/index.html");
    assert!(html.contains(r#"content="Use a|b before the break.""#));
    assert!(html.contains("<p>Use <code>a|b</code> before the break.</p>\n<hr>"));
    assert!(html.contains("<p>Readings this week.</p>\n<div class=\"prose-table\""));
    assert!(html.contains("</table></div>\n<p>Use <code>c|d</code> after the table.</p>"));
    assert!(html.contains("<p>Water | Location\n--- | invalid</p>"));
    assert!(html.contains("<p>Place | Height\n--- | --- | ---</p>"));
}

#[test]
fn bracketed_link_labels_publish_with_the_correct_clickable_text() {
    let site = Site::journal();
    site.write_body(
        "content/pages/about/page.md",
        concat!(
            "[Map [north pier]][chart]\n\n",
            "*[See [map] and [North pier][chart] for details.]*\n\n",
            "[Outer [North pier](/about/)](/unused/)\n\n",
            "[chart]: /about/",
        ),
    );
    site.cli(&["build"]);
    let html = site.read("public/about/index.html");
    for expected in [
        r#"<a href="/notes/about/">Map [north pier]</a>"#,
        r#"<em>[See [map] and <a href="/notes/about/">North pier</a> for details.]</em>"#,
        r#"[Outer <a href="/notes/about/">North pier</a>](/unused/)"#,
    ] {
        assert!(html.contains(expected), "{expected}");
    }
}

#[test]
fn markdown_tables_report_extra_cells_and_keep_the_previous_build() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    let source = format!("{ARTICLE}/article.md");
    site.write_body(
        &source,
        "Harbor notes.\n\n| Signal | Reading |\n| --- | --- |\n| Tide | 2 m | Check the gauge |",
    );
    let line = site.read(&source).lines().count();
    let error = site.error(&["build"]);
    assert!(
        error.contains(&format!(
            "{source}: line {line}: table row has 3 cells, expected at most 2"
        )),
        "{error}"
    );
    assert_eq!(snapshot(&public), before);
}

#[test]
fn markdown_tight_lists_keep_the_flat_list_node_budget() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    site.write_body(
        &source,
        &format!("Harbor notes.\n\n{}", "- Low tide\n".repeat(3400)),
    );
    site.cli(&["build"]);
    let html = site.read("public/articles/tide-tables/index.html");
    assert_eq!(html.matches("<li>Low tide</li>").count(), 3400);
}

#[test]
fn nested_markdown_headings_share_the_outline_and_implicit_title_offset() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    for skipped in ["> ### Quoted heading", "- ### Listed heading"] {
        site.write(
            &source,
            format!("# Tides\n\nReadings from the pier.\n\n{skipped}"),
        );
        let error = site.error(&["validate"]);
        assert!(error.contains(&format!("{source}: line 5: heading skips level 2")));
    }

    site.write(
        &source,
        "# Tides\n\nReadings from the pier.\n\n> ## Quoted heading\n\n- ### Listed heading",
    );
    site.cli(&["build"]);
    let html = site.read("public/articles/tide-tables/index.html");
    assert!(html.contains("<blockquote>\n<h2 id=\"article-tide-tables--quoted-heading\" tabindex=\"-1\">Quoted heading</h2>"));
    assert!(html.contains("<li><h3 id=\"article-tide-tables--listed-heading\" tabindex=\"-1\">Listed heading</h3></li>"));
}

#[test]
fn missing_markdown_images_report_the_source_line_and_keep_the_previous_build() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    let source = format!("{ARTICLE}/article.md");
    let body = "[![Missing](maps/chart.svg)](/about/)";
    site.write_body(&source, &format!("Introduction.\n\n- {body}"));
    let line = site.read(&source).lines().count();
    let error = site.error(&["build"]);
    assert!(error.contains(&format!(
        "{source}:{line}: unresolved internal image 'maps/chart.svg'"
    )));
    assert_eq!(snapshot(&public), before);
}

#[test]
fn markdown_images_reject_generated_html_and_keep_the_previous_build() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    site.write_body(&source, "[About](/about/index.html)");
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for url in [
        "/about/",
        "/about/index.html",
        "/404.html",
        "https://example.org/notes/about/index%2Ehtml?edition=2",
    ] {
        site.write_body(&source, &format!("Harbor notes.\n\n![Chart]({url})"));
        let line = site.read(&source).lines().count();
        let error = site.error(&["build"]);
        assert!(
            error.contains(&format!(
                "{source}:{line}: unresolved internal image '{url}'"
            )),
            "{error}"
        );
        assert_eq!(snapshot(&public), before);
    }
}

#[test]
fn markdown_reference_paths_in_nested_content_are_validated_at_the_use_site() {
    let site = Site::journal();
    let source = format!("{ARTICLE}/article.md");
    site.write_body(
        &source,
        concat!(
            "> Tide readings.\n\n",
            "- [x] Record the high tide\n  - Consult the [chart][tide].\n\n",
            "| Station | Map |\n| --- | :---: |\n| Pier | ![Tide chart][tide] |\n\n",
            "[tide]: maps/café.svg",
        ),
    );
    let body = site.read(&source);
    let line = body
        .lines()
        .position(|line| line.contains("Consult"))
        .expect("link use")
        + 1;
    assert!(site.error(&["validate"]).contains(&format!(
        "{source}:{line}: unresolved internal link 'maps/café.svg'"
    )));
    site.write(&format!("{ARTICLE}/maps/café.svg"), "<svg/>");
    site.cli(&["build"]);
    let html = site.read("public/articles/tide-tables/index.html");
    assert!(html.contains("<blockquote>\n<p>Tide readings.</p>"));
    assert!(html.contains(r#"<th scope="col" class="align-center">Map</th>"#));
    assert!(
        html.contains(r#"<img src="/notes/articles/tide-tables/maps/café.svg" alt="Tide chart">"#)
    );
    assert!(!html.contains("[tide]:"));
}

#[test]
fn rejects_canonically_equivalent_routes_and_asset_directories() {
    let site = Site::journal();
    let meta = format!("{ARTICLE}/article.md");
    site.set_toml(&meta, "tags", "['Café']");
    site.cli(&["build"]);
    let before = snapshot(&site.root().join("public"));
    site.set_toml(&meta, "tags", "['Café', 'Cafe\u{301}']");
    assert!(site.error(&["build"]).contains("output path collision"));
    assert_eq!(snapshot(&site.root().join("public")), before);
    site.set_toml(&meta, "tags", "['Café']");
    site.write("site/assets/études/one.txt", "one");
    site.write("site/theme/assets/e\u{301}tudes/two.txt", "two");
    assert!(site.error(&["validate"]).contains("output path collision"));
}

#[test]
fn validates_quoted_image_candidates_in_the_declaring_stylesheet() {
    let site = Site::journal();
    site.write("site/src/main.css", "@import 'styles/cards.css';");
    site.write("site/src/styles/art.svg", "<svg/>");
    let card = "site/src/styles/cards.css";
    site.write(card, r#".card { background: image-set('art.svg?size=2#logo' type("image/svg+xml") 2x, url(art.svg) 1x, "https://example.net/hi.svg" 3x); content: "literal"; }"#);
    site.cli(&["build"]);
    let before = snapshot(&site.root().join("public"));
    for func in ["image-set", "-webkit-image-set", "src", "image"] {
        site.write(
            card,
            format!("/* title */\n.card {{background: {func}('lost.svg')}}"),
        );
        assert!(
            site.error(&["build"])
                .contains("styles/cards.css:2: missing asset 'styles/lost.svg'")
        );
        assert_eq!(snapshot(&site.root().join("public")), before);
    }
    site.write(
        card,
        r#".card { background: -webkit-image-set("\61 rt.svg" 1x, "art\.svg" 2x) }"#,
    );
    site.cli(&["validate"]);
}

#[test]
fn internal_links_and_images_cannot_hide_empty_path_segments() {
    let site = Site::journal();
    site.write("content/pages/about/files/café.svg", "<svg/>");
    let source = "content/pages/about/page.md";
    site.write_body(
        source,
        "![Pier](files/caf%C3%A9.svg?url=https://example.net)",
    );
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for md in [
        "![Pier](files//caf%C3%A9.svg)",
        "[Pier](/about/files//café.svg)",
        "[Pier](https://example.org/notes/about/files//café.svg)",
    ] {
        site.write_body(source, md);
        let err = site.error(&["build"]);
        assert!(
            err.contains(source) && err.contains("empty internal path segment"),
            "{err}"
        );
        assert_eq!(snapshot(&public), before);
    }
}

#[test]
fn profile_handles_belong_in_paths_and_credentials_are_still_rejected() {
    let site = Site::journal();
    for (host, icon) in [
        ("mastodon.social", "mastodon"),
        ("www.youtube.com", "youtube"),
    ] {
        let url = format!("https://{host}/@coast");
        site.set_toml(
            "site/config.toml",
            "profiles",
            &format!("[{{url='{url}', icon='{icon}'}}]"),
        );
        site.cli(&["build"]);
        assert!(site.read("public/index.html").contains(&url));
    }
    site.set_toml(
        "site/config.toml",
        "profiles",
        "[{url='https://coast@example.com/@coast', icon='mastodon'}]",
    );
    assert!(site.error(&["validate"]).contains("invalid HTTPS URL"));
}

#[test]
fn nested_emphasis_preserves_metadata_links_code_and_heading_labels() {
    let site = Site::journal();
    site.write("content/pages/about/page.md","# *About **our** coast*\n\n**Wind *and* tide** near [home](/).\n\n## ***Readings***\n\n*See **[logs](/)** and `*`*");
    site.cli(&["build"]);
    let html = site.read("public/about/index.html");
    for expected in [
        "About our coast",
        "Wind and tide near home.",
        "<strong>Wind <em>and</em> tide</strong>",
        "<strong><em>Readings</em></strong>",
        "page-about--readings",
        "<em>See <strong><a",
        "<code>*</code></em>",
    ] {
        assert!(html.contains(expected), "{expected}");
    }
}

#[test]
fn literal_markers_survive_in_page_metadata_and_body() {
    let site = Site::journal();
    site.write(
        "content/pages/about/page.md",
        "# **Use *.rs as a wildcard**\n\n**a 2*3 product**",
    );
    site.cli(&["build"]);
    let html = site.read("public/about/index.html");
    for expected in [
        "<title>Use *.rs as a wildcard — Coastal Journal</title>",
        r#"name="description" content="a 2*3 product""#,
        "<p><strong>a 2*3 product</strong></p>",
    ] {
        assert!(html.contains(expected), "{expected}");
    }
}

#[test]
fn absolute_links_only_apply_publication_rules_inside_the_deployment() {
    let site = Site::journal();
    let source = "content/pages/about/page.md";
    for path in [
        "/archive/https://other.example/a",
        "/notes-archive/one//two",
        "/archive//../notes/other//app",
    ] {
        let url = format!("https://example.org{path}");
        site.write_body(source, &format!("[Archive]({url})"));
        site.cli(&["build"]);
        assert!(
            site.read("public/about/index.html")
                .contains(&format!(r#"href="{url}""#))
        );
    }

    let public = site.root().join("public");
    let before = snapshot(&public);
    for (path, message) in [
        ("/notes/about//", "empty internal path segment"),
        ("/%6eotes/about//", "empty internal path segment"),
        ("/archive/../notes/about//", "empty internal path segment"),
        ("/notes/%2e%2e/archive", "traverses above root"),
        ("/%6eotes/../archive", "traverses above root"),
        ("/archive/%2f", "invalid path segment"),
        ("/archive/../notes/missing/", "unresolved internal link"),
    ] {
        site.write_body(source, &format!("[Link](https://example.org{path})"));
        let error = site.error(&["build"]);
        assert!(error.contains(message), "{path}: {error}");
        assert_eq!(snapshot(&public), before);
    }
}

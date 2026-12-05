use super::support::*;
use std::fs;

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

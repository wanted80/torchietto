//! Public API contracts for template compilation and rendering.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use std::collections::{BTreeMap, BTreeSet};
use torchietto_model::ContentKind;
use torchietto_model::markdown::{Block, Document, Inline};
use torchietto_theme::{Theme, Value, markdown, record};

fn compile(path: &str, source: &str) -> Result<Theme, String> {
    Theme::compile(
        BTreeMap::from([(path.into(), source.into())]),
        &BTreeSet::new(),
    )
}

#[test]
fn compiler_diagnostics_identify_the_invalid_template_construct() {
    for (source, error) in [
        ("{{", "unterminated placeholder"),
        ("{{/if}}", "unexpected /if"),
        ("{{#if}}", "expected a block field"),
        ("{{#if title}}", "expected {{/if}}"),
        ("{{#other title}}{{/other}}", "unknown block other"),
        ("{{! scope nowhere}}", "invalid template scope"),
        ("{{> missing}}", "unknown partial"),
        ("{{asset missing}}", "unknown asset"),
        ("{{head}}", "head belongs directly"),
        ("{{tags}}", "use each or with"),
        ("{{#each title}}{{/each}}", "each needs a list"),
        ("{{#with title}}{{/with}}", "with needs an object"),
        ("{{#each tags}}{{missing}}{{/each}}", "unknown tag field"),
    ] {
        let Err(message) = compile("page", source) else {
            panic!("{source} compiled")
        };
        assert!(message.contains(error), "{message}");
    }
    let deep = format!("{}x{}", "{{#if title}}".repeat(33), "{{/if}}".repeat(33));
    assert!(
        compile("page", &deep)
            .err()
            .expect("valid test fixture")
            .contains("exceeds 32")
    );
    let sources = BTreeMap::from([
        ("page".into(), "{{> partials/tag}}".into()),
        ("partials/tag".into(), "{{! scope tag}}{{label}}".into()),
    ]);
    assert!(
        Theme::compile(sources, &BTreeSet::new())
            .err()
            .expect("valid test fixture")
            .contains("expects tag scope")
    );
}

#[test]
fn layout_checks_the_actual_position_of_head_after_expansion() -> Result<(), String> {
    for invalid in [
        "<!--",
        "<head a='>",
        "<head><header>{{head}}</head>",
        "<head><head>{{head}}</head>",
        "<head><style>{{head}}</head>",
    ] {
        assert!(compile("layout.html", invalid).is_err(), "{invalid}");
    }
    for source in [
        "<div></div><head>{{head}}</head>",
        "<head><noscript><div></div></noscript>{{head}}</head>",
        "<head>text{{head}}</head>",
    ] {
        let layout = compile("layout.html", source)?;
        assert!(
            layout
                .render("layout.html", &record([]), &BTreeMap::new())
                .is_err()
        );
    }
    let source = "<head><noscript><meta name='x'><link href='y'></noscript>{{head}}</head>";
    let layout = compile("layout.html", source)?;
    assert!(
        layout
            .render("layout.html", &record([]), &BTreeMap::new())?
            .as_str()
            .contains("<noscript>")
    );
    Ok(())
}

#[test]
fn renderer_handles_absent_and_mismatched_values_and_limits_page_size() -> Result<(), String> {
    let source =
        "{{title}}:{{site.title}}:{{#each tags}}T{{/each}}{{#if description}}yes{{else}}no{{/if}}";
    let theme = compile("page", source)?;
    let data = record([
        ("site", Value::Number(1)),
        ("description", Value::Number(0)),
    ]);
    assert_eq!(
        theme.render("page", &data, &BTreeMap::new())?.as_str(),
        "::no"
    );
    assert!(theme.render("absent", &data, &BTreeMap::new()).is_err());
    let theme = Theme::compile(
        BTreeMap::from([("page".into(), "{{asset x}}".into())]),
        &BTreeSet::from(["x".into()]),
    )?;
    assert!(theme.render("page", &data, &BTreeMap::new()).is_err());
    let theme = compile("page", "{{title}}")?;
    let data = record([("title", "x".repeat(5_242_881).into())]);
    assert!(
        theme
            .render("page", &data, &BTreeMap::new())
            .is_err_and(|error| error.contains("exceeds 5 MiB"))
    );
    Ok(())
}

#[test]
fn renders_mixed_markdown_blocks_and_nested_links() -> Result<(), String> {
    let source = "first\nsecond\n---\n# Heading\n* ~~old~~\n1. *read [a `]`](file)*\n\n**Please note.**\n\n```\n<code>\n```\n\n```rust\na < b\n```";
    let doc = Document::parse(source)?;
    let html = markdown(&doc, "/site", "/entry/", 1);
    for expected in [
        "<p>first\nsecond</p>",
        "<hr>",
        "<h2>Heading</h2>",
        "<ul>",
        "<ol>",
        "<s>old</s>",
        "<strong>Please note.</strong>",
        "<em>read <a href=\"/site/entry/file\">a <code>]</code></a></em>",
        "<pre><code>&lt;code&gt;</code></pre>",
        "<pre><code class=\"language-rust\">a &lt; b</code></pre>",
    ] {
        assert!(html.as_str().contains(expected), "{html:?}");
    }
    Ok(())
}

#[test]
fn original_markdown_api_still_accepts_published_list_and_link_types() {
    let doc = Document {
        blocks: vec![Block::List(
            true,
            vec![vec![Inline::Link {
                label: vec![Inline::Text("Harbour".into())],
                target: "tides".into(),
                line: 1,
            }]],
        )],
    };
    assert_eq!(
        markdown(&doc, "/site", "/journal/", 1).as_str(),
        "<ol>\n<li><a href=\"/site/journal/tides\">Harbour</a></li>\n</ol>\n"
    );
}

#[test]
fn head_omits_optional_preloads_and_icons_with_no_assets() {
    fn head<K>(article: K) -> torchietto_theme::Head<'static, K> {
        torchietto_theme::Head {
            title: "Site",
            social_title: "Site",
            author: "Writer",
            sitename: "Journal",
            canonical: "https://example.net/",
            description: "Short",
            bundled_theme_script: false,
            noindex: false,
            article,
            csp: None,
            image: None,
        }
    }

    let assets = BTreeMap::new();
    let page = head(ContentKind::Page);
    let html = page.render(&assets);
    assert_eq!(html.as_str(), head(false).render(&assets).as_str());
    assert!(
        html.as_str()
            .contains(r#"property="og:type" content="website""#)
    );
    assert!(html.as_str().contains("<title>Site</title>"));
    for tag in ["rel=\"preload\"", "rel=\"icon\"", "<script"] {
        assert!(!html.as_str().contains(tag));
    }

    let article = head(ContentKind::Article);
    let legacy = head(true);
    let html = article.render(&assets);
    assert_eq!(html.as_str(), legacy.render(&assets).as_str());
    assert!(
        html.as_str()
            .contains(r#"property="og:type" content="article""#)
    );
}

#[test]
fn describes_named_template_sources() -> Result<(), String> {
    let theme = compile("page", "Hello")?;
    assert_eq!(
        theme
            .describe("page")
            .expect("valid test fixture")
            .get("source")?
            .text()?,
        "Hello"
    );
    assert!(theme.describe("missing").is_none());
    Ok(())
}

#[test]
fn modifying_a_record_preserves_other_owners() {
    let mut data = record([("title", "original".into())]);
    let other = data.clone();
    data.fields_mut()
        .expect("valid test fixture")
        .insert("title".into(), "new".into());
    assert!(matches!(other.field("title"),Value::Text(s) if &**s=="original"));
    assert!(Value::Empty.fields_mut().is_none());
}

#[test]
fn partial_depth_counts_shared_subtrees_in_both_traversal_orders() -> Result<(), String> {
    for descending in [false, true] {
        for count in [31, 32] {
            let path = |n| format!("partials/{:02}", if descending { count - n } else { n });
            let mut sources = BTreeMap::from([("root".into(), format!("{{{{> {}}}}}", path(0)))]);
            for i in 0..count {
                let body = if i + 1 == count {
                    "leaf".into()
                } else {
                    format!("{{{{> {}}}}}", path(i + 1))
                };
                sources.insert(path(i), body);
            }
            let result = Theme::compile_detailed(sources, &BTreeSet::new());
            if count == 31 {
                let theme = result.map_err(|e| e.to_string())?;
                assert_eq!(
                    theme
                        .render("root", &Value::Empty, &BTreeMap::new())?
                        .as_str(),
                    "leaf"
                );
            } else {
                let e = result.err().expect("too many templates");
                assert_eq!(e.line, Some(1));
                assert!(e.detail.contains("over-deep"));
            }
        }
    }
    Ok(())
}

#[test]
fn nested_partial_cycles_name_the_innermost_include() {
    let sources = BTreeMap::from([
        ("entry".into(), "{{> partials/a}}".into()),
        ("partials/a".into(), "{{> partials/b}}".into()),
        ("partials/b".into(), "text\n{{> partials/a}}".into()),
    ]);
    let error = Theme::compile_detailed(sources, &BTreeSet::new())
        .err()
        .expect("cyclic includes");
    assert_eq!(error.path, "partials/b");
    assert_eq!(error.line, Some(2));
    assert!(error.detail.contains("recursive"));
}

#[test]
fn render_propagates_errors_inside_a_conditional() -> Result<(), String> {
    let theme = Theme::compile(
        BTreeMap::from([("page".into(), "{{#if title}}{{asset logo}}{{/if}}".into())]),
        &BTreeSet::from(["logo".into()]),
    )?;
    let data = record([("title", "Welcome".into())]);
    assert!(
        theme
            .render("page", &data, &BTreeMap::new())
            .is_err_and(|e| e.contains("missing asset"))
    );
    Ok(())
}

#[test]
fn rendering_reports_the_failing_partial_and_expression() -> Result<(), String> {
    let sources = BTreeMap::from([
        ("page".into(), "{{> partials/card}}".into()),
        (
            "partials/card".into(),
            "line one\n{{#if title}}\n{{asset logo}}\n{{/if}}".into(),
        ),
    ]);
    let theme = Theme::compile(sources, &BTreeSet::from(["logo".into()]))?;
    let error = theme
        .render_detailed(
            "page",
            &record([("title", "Coast".into())]),
            &BTreeMap::new(),
        )
        .expect_err("missing runtime asset");
    assert_eq!(error.path, "partials/card");
    assert_eq!(error.line, Some(3));
    assert_eq!(error.detail, "missing asset 'logo'");
    Ok(())
}

#[test]
fn unmatched_inner_markers_preserve_outer_styles_in_both_grammars() -> Result<(), String> {
    use torchietto_model::markdown::extended;
    use torchietto_theme::extended_markdown;

    for (input, plain, html) in [
        (
            "**a 2*3 product**",
            "a 2*3 product",
            "<strong>a 2*3 product</strong>",
        ),
        (
            "**Use *.rs as a wildcard**",
            "Use *.rs as a wildcard",
            "<strong>Use *.rs as a wildcard</strong>",
        ),
        (
            "*Some ~~ in the middle*",
            "Some ~~ in the middle",
            "<em>Some ~~ in the middle</em>",
        ),
        ("~~about ~5 km~~", "about ~5 km", "<s>about ~5 km</s>"),
        ("~~a *literal~~", "a *literal", "<s>a *literal</s>"),
        ("*a **literal*", "a **literal", "<em>a **literal</em>"),
        (
            "***海** and coast*",
            "海 and coast",
            "<em><strong>海</strong> and coast</em>",
        ),
        (
            "***sea* and coast**",
            "sea and coast",
            "<strong><em>sea</em> and coast</strong>",
        ),
        (
            "**a *b *c****",
            "a b c",
            "<strong>a <em>b <em>c</em></em></strong>",
        ),
        (
            "**a *b *c** d**",
            "a b c d",
            "<strong>a <em>b <em>c</em></em> d</strong>",
        ),
        ("*one***two**", "onetwo", "<em>one</em><strong>two</strong>"),
        ("**a ~~b** c~~", "a ~~b c~~", "<strong>a ~~b</strong> c~~"),
        ("**a *b***", "a b", "<strong>a <em>b</em></strong>"),
        ("*a **b***", "a b", "<em>a <strong>b</strong></em>"),
    ] {
        let source = format!("# {input}\n\n{input}");
        let mut original = Document::parse(&source)?;
        let mut extended = extended::Document::parse(&source)?;
        assert_eq!(original.take_title().as_deref(), Some(plain), "{input}");
        assert_eq!(extended.take_title().as_deref(), Some(plain), "{input}");
        assert_eq!(
            original.first_paragraph().as_deref(),
            Some(plain),
            "{input}"
        );
        assert_eq!(
            extended.first_paragraph().as_deref(),
            Some(plain),
            "{input}"
        );
        let expected = format!("<p>{html}</p>\n");
        assert_eq!(
            markdown(&original, "", "/", 0).as_str(),
            expected,
            "{input}"
        );
        assert_eq!(
            extended_markdown(&extended, "", "/", 0).as_str(),
            expected,
            "{input}"
        );
    }
    Ok(())
}

#![allow(
    clippy::expect_used,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
fn sheets(source: &str) -> BTreeMap<String, Blob> {
    [
        ("main.css", source),
        ("extra.css", ".extra{}"),
        ("image.png", ""),
    ]
    .map(|(name, data)| (name.into(), Blob::Bytes(data.as_bytes().into())))
    .into()
}
#[test]
fn rejects_malformed_declarations_with_source_diagnostics() {
    for (css, error) in [
        ("/* unfinished", "unterminated CSS comment"),
        ("'broken\n", "unterminated CSS string"),
        ("url('image.png'!", "expected ')'"),
        ("url(path", "unterminated CSS url"),
        ("url(x\\a)", "percent-encoding"),
        ("@import missing", "expected a quoted"),
        ("@import 'extra.css' {}", "expected ';'"),
        ("url(missing.png)", "missing asset"),
    ] {
        let message = bundle(&sheets(css)).expect_err("fixture must be rejected");
        assert!(
            message.message().contains("main.css:1:") && message.message().contains(error),
            "{message}"
        );
    }
}
#[test]
fn stylesheet_diagnostics_count_source_lines_after_comments() {
    let message = bundle(&sheets("/* A note. */\n\nurl(missing.png)")).expect_err("missing asset");
    assert_eq!(
        message.location(),
        Some(("site/src/main.css", Some(3), "missing asset 'missing.png'"))
    );
}
#[test]
fn invalid_utf8_in_a_stylesheet_names_the_file() {
    let files = BTreeMap::from([("main.css".into(), Blob::Bundled(b"body {\xff}"))]);
    let message = bundle(&files).expect_err("invalid stylesheet bytes");
    let (path, line, detail) = message.location().expect("stylesheet location");
    assert_eq!(path, "site/src/main.css");
    assert_eq!(line, None);
    assert!(detail.contains("invalid utf-8"), "{detail}");
}
#[test]
fn preserves_module_semantics_and_checks_css_line_continuations() -> Result<()> {
    for css in [
        "@import 'https://example.org/theme.css';",
        "@namespace url(https://example.org/xml);",
        r#"@import "extra.css" supports(foo("value") /* ok */ \x);"#,
        r#".\1c{background:(url(/* comment */ '#local'));}"#,
        ".x{background:image-set('im\\\r\nage.png' 1x, '\\69\r\nmage.png' 2x, 'im\\\nage.png' 3x)}",
        "@charset 'utf-8'; .x{background:url(#x)}",
    ] {
        assert_eq!(bundle(&sheets(css))?, css);
    }
    Ok(())
}
#[test]
fn sheet_limits_report_missing_files_and_excess_expansion() {
    let files = sheets("body{}");
    let mut css = Bundle {
        files: &files,
        stack: Vec::new(),
        output: String::new(),
        keep_imports: false,
        sheets: 0,
    };
    assert!(
        css.sheet("absent")
            .is_err_and(|error| error.message().contains("missing asset"))
    );
    css.sheets = 4096;
    assert!(
        css.sheet("main.css")
            .is_err_and(|error| error.message().contains("4096"))
    );
    css.sheets = 0;
    css.stack = vec!["parent".into(); 32];
    assert!(
        css.sheet("main.css")
            .is_err_and(|error| error.message().contains("32 levels"))
    );
    css.output = " ".repeat(LIMIT);
    assert!(
        css.append("x")
            .is_err_and(|error| error.message().contains("4 MiB"))
    );
}

#[test]
fn expands_local_imports_and_rebases_urls() -> Result<()> {
    let mut files = sheets("@import url('sub/extra.css');");
    files.insert(
        "sub/extra.css".into(),
        Blob::Bundled(br#".x{background:url('../image.png#fragment')}"#),
    );
    assert!(bundle(&files)?.contains(r#"url("image.png#fragment")"#));
    files.insert(
        "sub/extra.css".into(),
        Blob::Bundled(b"@import '../main.css';"),
    );
    assert!(bundle(&files).is_err_and(|e| e.message().contains("cycle")));
    assert_eq!(unescape_string(r"im\gage"), "imgage");
    assert_eq!(unescape_string("image.png"), "image.png");
    assert!(resolve("main.css", "../image.png").is_err());
    Ok(())
}

#[test]
fn decodes_hex_escapes_with_and_without_trailing_whitespace() -> Result<()> {
    for s in ["\\000061.png", "\\61 .png", "\\61\r\n.png"] {
        assert_eq!(unescape_string(s), "a.png");
    }
    assert_eq!(
        resolve("main.css", "./dir//x.png")?,
        Some(("dir/x.png".into(), ""))
    );
    Ok(())
}

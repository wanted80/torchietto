use super::*;
use crate::workspace::TempDir;

#[test]
fn theme_diagnostics_preserve_messages_and_use_recognized_locations() {
    for text in ["invalid theme", "layout.html:invalid line: unknown field"] {
        let diagnostic = theme_diagnostic(text.into());
        assert_eq!(diagnostic.message(), format!("site/theme/{text}"));
        assert_eq!(diagnostic.location(), None);
    }
    for (text, line) in [
        ("layout.html: unknown field", None),
        ("layout.html:5: unknown field", Some(5)),
    ] {
        let diagnostic = theme_diagnostic(text.into());
        assert_eq!(diagnostic.message(), format!("site/theme/{text}"));
        assert_eq!(
            diagnostic.location(),
            Some(("site/theme/layout.html", line, "unknown field"))
        );
    }
}

#[test]
fn minifier_preserves_strings_escapes_and_invalid_css() {
    for s in [
        " 'unfinished",
        " 'escape\\",
        " 'line\nend'",
        " /*open",
        " trailing\\",
        "a{ ] }",
        "  open {",
    ] {
        assert_eq!(minify(s), s);
    }
    assert_eq!(
        minify(r#"a { x:"a\"b"; y:\ab x; z:\000001 ; }"#),
        r#"a{x:"a\"b";y:\ab x;z:\000001 ;}"#
    );
    assert_eq!(minify(r#"a { x:\!!; }"#), r#"a{x:\!!;}"#);
}
#[test]
fn asset_reads_verify_the_size_digest_and_output_writer()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let path = dir.path.join("asset");
    std::fs::write(&path, "test")?;
    let blob = Blob::file(path.clone())?;
    std::fs::write(&path, "edit")?;
    assert!(
        blob.bytes(4)
            .is_err_and(|error| error.message().contains("changed during validation"))
    );
    assert!(Blob::Bytes(vec![1]).copy(&mut File::open(&path)?).is_err());
    assert!(
        stream_bounded(&path, &b"1234"[..], &mut io::sink(), 3)
            .is_err_and(|error| error.message().contains("asset exceeds"))
    );
    assert!(
        token(&BTreeMap::new(), "--missing")
            .is_err_and(|error| error.message().contains("--missing"))
    );
    Ok(())
}

#[test]
fn minifier_keeps_hex_escape_adjacent_to_punctuation() {
    assert_eq!(minify(r"a { x:\ab!; }"), r"a{x:\ab!;}");
}

#[test]
fn streaming_accepts_the_exact_byte_limit() -> Result<()> {
    for limit in [3, 4] {
        let mut bytes = Vec::new();
        let result = stream_bounded(Path::new("source"), &b"data"[..], &mut bytes, limit);
        if limit == 4 {
            assert_eq!(result?, (digest(FNV_OFFSET, b"data"), 4));
            assert_eq!(bytes, b"data");
        } else {
            assert!(result.is_err());
        }
    }
    Ok(())
}

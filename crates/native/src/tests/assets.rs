use super::*;
use crate::workspace::TempDir;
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
            .is_err_and(|error| error.contains("changed during validation"))
    );
    assert!(Blob::Bytes(vec![1]).copy(&mut File::open(&path)?).is_err());
    assert!(
        stream_bounded(&path, &b"1234"[..], &mut io::sink(), 3)
            .is_err_and(|error| error.contains("asset exceeds"))
    );
    assert!(token(&BTreeMap::new(), "--missing").is_err_and(|error| error.contains("--missing")));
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

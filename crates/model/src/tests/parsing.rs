//! Public API contracts for portable input parsing.
use crate::{
    authority, decode,
    json::{self, Json},
    markdown::Document,
};
use alloc::format;
use alloc::string::{String, ToString};

#[test]
fn json_roundtrips_escapes_and_preserves_numbers() -> Result<(), String> {
    let source = r#"["\b\f\n\r\t\/\\\"\u0001\u2028",-1.25E-03,2e+4,0e0]"#;
    let value = json::parse(source)?;
    assert_eq!(value.list()?[0].text()?, "\x08\x0c\n\r\t/\\\"\x01\u{2028}");
    let printed = value.to_string();
    assert!(printed.contains("-1.25E-03,2e+4,0e0"));
    assert_eq!(json::parse(&printed)?, value);
    assert!(Json::Null.fields().is_err());
    assert!(Json::Null.list().is_err());
    assert!(Json::Null.text().is_err());
    assert!(Json::Null.natural().is_err());
    assert!(value.list()?[1].natural().is_err());
    assert!(json::parse(r#"{"extra":0}"#)?.only(&[]).is_err());
    Ok(())
}

#[test]
fn json_diagnostics_identify_invalid_input() {
    for (input, message) in [
        (r#""\uXXXX""#, "Unicode escape"),
        (r#""\é""#, "invalid escape"),
        (r#""\z""#, "invalid escape"),
        (r#""\uD834\u0030""#, "surrogate pair"),
        (r#"{"a" 0}"#, "expected ':'"),
        ("{x}", "quoted string"),
        (r#"{"a":1 "b":2}"#, "expected ','"),
        ("2.", "fraction digits"),
        ("2e-", "exponent digits"),
        ("\"line\nbreak\"", "unescaped control"),
    ] {
        assert!(
            json::parse(input).is_err_and(|error| error.contains(message)),
            "{input}"
        );
    }
    let deep = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    assert!(json::parse(&deep).is_err_and(|error| error.contains("exceeds 64")));
}

#[test]
fn rejects_bad_links_and_reports_the_source_line() {
    for target in ["a%0", "//example.com", "two words"] {
        let doc = format!("first\n[link]({target})");
        assert!(
            Document::parse(&doc)
                .is_err_and(|error| error.contains("line 2: invalid Markdown link"))
        );
    }
    assert!(
        Document::parse("# x\n### z")
            .is_err_and(|error| error.contains("line 2: heading skips level"))
    );
    assert!(
        Document::parse("text\n```rs")
            .is_err_and(|error| error.contains("line 2: unclosed code fence"))
    );
    assert!(decode("%xx").is_err());
    assert!(decode("%ff").is_err());
    assert_eq!(authority("[::1]:8000", 443), Some(("[::1]", 8000)));
    assert_eq!(authority("[not-an-ip]", 443), None);
}

#[test]
fn empty_and_populated_containers_keep_their_types() -> Result<(), String> {
    let v = json::parse(r#"{"values":[0,1.5,{},[]],"enabled":false}"#)?;
    v.only(&["values", "enabled"])?;
    assert!(v.only(&["enabled"]).is_err());
    let xs = v.get("values")?.list()?;
    assert_eq!(xs[0].natural()?, 0);
    assert!(xs[1].natural().is_err());
    assert!(xs[2].fields()?.is_empty());
    assert!(
        xs[2]
            .get("missing")
            .is_err_and(|e| e == "missing field 'missing'")
    );
    assert!(xs[3].list()?.is_empty());
    for (host, expected) in [
        ("example.org", Some(("example.org", 443))),
        ("example.org:8080", Some(("example.org", 8080))),
        ("[::1]", Some(("[::1]", 443))),
        ("bad-", None),
        ("example.org:bad", None),
    ] {
        assert_eq!(authority(host, 443), expected);
    }
    Ok(())
}

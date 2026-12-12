use super::*;
#[test]
fn validates_dates_and_routes() -> Result<(), String> {
    assert!(valid_date("2000-02-29"));
    for date in [
        "1900-02-29",
        "2026-02-29",
        "0000-01-01",
        "2026-13-01",
        "2026-01-00",
        "2026-1-01",
    ] {
        assert!(!valid_date(date), "{date}")
    }
    for slug in ["articles", "-about", "a--b", "A", "../", "é"] {
        assert!(Slug::parse(slug).is_err())
    }
    assert_eq!(
        Route::tag("Caffè 東京")?.as_str(),
        "/tags/caff%C3%A8-%E6%9D%B1%E4%BA%AC/"
    );
    assert!(normalized_path("/%2e%2e/top").is_err());
    assert!(decode("%2f").is_err());
    Ok(())
}
#[test]
fn rejects_invalid_json_and_roundtrips_unicode() -> Result<(), String> {
    for raw in [
        r#"{"a":1,"a":2}"#,
        "[01]",
        "false true",
        r#""\uD800""#,
        "[1,]",
    ] {
        assert!(json::parse(raw).is_err(), "{raw}")
    }
    let v = json::parse(r#"["\ud83d\udc1d","\"<&",true,-1.2e3]"#)?;
    assert_eq!(json::parse(&v.to_string())?, v);
    Ok(())
}

#[test]
fn normalizes_relative_segments_and_boundary_dates() -> Result<(), String> {
    assert_eq!(normalized_path("/x/./y/../")?, "/x/");
    assert_eq!(normalized_path("/x/name")?, "/x/name");
    assert!(valid_date("2026-04-30"));
    assert!(valid_date("2026-02-28"));
    Ok(())
}

#[test]
fn encoded_segments_round_trip_and_normalized_paths_are_idempotent() -> Result<(), String> {
    for ch in (32..=0x10ffff).step_by(173).filter_map(char::from_u32) {
        let segment = format!("café-東京-{ch}");
        let escaped = encode(&segment);
        assert_eq!(decode(&escaped)?, segment);
        let path = normalized_path(&format!("/temp/../{escaped}/./"))?;
        assert_eq!(path, format!("/{escaped}/"));
        assert_eq!(normalized_path(&path)?, path);
    }
    Ok(())
}

#[test]
fn slug_boundaries_and_reserved_names_are_consistent() -> Result<(), String> {
    let longest = "a".repeat(Slug::MAX_LENGTH);
    assert_eq!(Slug::parse(&longest)?.as_str(), longest);
    assert!(Slug::parse(&(longest + "b")).is_err());
    for name in Slug::reserved() {
        assert!(Slug::parse(name).is_err());
        let allowed = format!("{name}-notes");
        let slug = Slug::parse(&allowed)?;
        assert!(safe_file(slug.as_str()));
    }
    Ok(())
}

#[test]
fn routes_use_content_kind_and_preserve_existing_callers() -> Result<(), String> {
    let slug = Slug::parse("coast")?;
    for (kind, legacy, path) in [
        (ContentKind::Article, true, "/articles/coast/"),
        (ContentKind::Page, false, "/coast/"),
    ] {
        assert_eq!(Route::item(&slug, kind).as_str(), path);
        assert_eq!(Route::item(&slug, legacy), Route::item(&slug, kind));
    }
    Ok(())
}

#[test]
fn json_reports_a_separate_line_for_trailing_data() {
    let source = "\"é\"\n  extra";
    assert_eq!(
        json::parse_detailed(source).err(),
        Some(SourceError::at(2, "trailing data"))
    );
    assert_eq!(
        json::parse(source).err().as_deref(),
        Some("line 2: trailing data")
    );
}

#[test]
fn absolute_paths_respect_the_deployment_boundary() -> Result<(), String> {
    for (base, path, local) in [
        ("", "/site", Some("/site")),
        ("/site", "/site", Some("/")),
        ("/site", "/%73ite", Some("/")),
        ("/site", "/other/../site", Some("/")),
        ("/site/nested", "/site", None),
        ("/site/nested", "/%73ite/nested/page", Some("/page")),
        ("/café", "/caf%C3%A9/page/", Some("/page/")),
        ("/site", "/other/../site/index.html", Some("/index.html")),
        ("/site", "/other//../site/", None),
        ("/site", "/sites//", None),
        ("/site", "/archive/https://example.org/a", None),
    ] {
        assert_eq!(path_in_deployment(path, base)?.as_deref(), local, "{path}");
    }
    for path in [
        "/site//a",
        "/%73ite//a",
        "/site/%2e%2e/offsite",
        "/other/%zz",
        "/%2e%2e",
    ] {
        assert!(path_in_deployment(path, "/site").is_err(), "{path}");
    }
    Ok(())
}

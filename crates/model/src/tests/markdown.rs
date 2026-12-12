use super::*;

#[test]
fn original_document_extracts_metadata_and_counts_nested_inline_nodes() -> Result<(), String> {
    let mut doc = Document::parse(
        "# **Tide** `table`\n\nA [map](map.svg).\n\n- *See [Pier](/pier/)*\n\n## Further readings\n\n---",
    )?;
    assert_eq!(doc.node_count(), 19);
    assert_eq!(doc.first_paragraph().as_deref(), Some("A map."));
    assert_eq!(doc.take_title().as_deref(), Some("Tide table"));
    assert_eq!(doc.links(), alloc::vec![("map.svg", 3), ("/pier/", 5)]);
    assert!(matches!(doc.blocks.get(2), Some(Block::Heading(1, _))));
    assert_eq!(doc.take_title(), None);
    Ok(())
}

#[test]
fn incomplete_inline_markers_remain_literal() {
    for s in ["label\ncontinued]", "unclosed", "a ` `", "a `"] {
        assert_eq!(label_end(s), None, "{s}");
    }
    for tail in ["x`", "![a]", "[incomplete", "*"] {
        assert!(style_pairs(&format!("**{tail}")).is_empty(), "{tail}");
    }
    assert!(
        inlines("nested", 3, 17)
            .is_err_and(|error| error.line == Some(3) && error.detail.contains("inline nesting"))
    );
}

#[test]
fn inline_delimiters_preserve_complete_spans_during_style_scans() -> Result<(), String> {
    let source = "a *italic* **bold** ~~old~~ *read [a `]`](file) and `*`*. ![image](placeholder)";
    let doc = Document::parse(source)?;
    assert_eq!(doc.links(), alloc::vec![("file", 1)]);
    assert!(Document::parse("[x](a%z)").is_err());
    Ok(())
}

#[test]
fn parses_source_blocks_and_rejects_an_invalid_target_at_each_boundary() -> Result<(), String> {
    let source = "first\nsecond\n---\n# title\n- one\n- two\n1. ordered\n\n```rs\nx\n```";
    assert!(Document::parse(source)?.blocks.len() >= 5);
    assert!(Document::parse("  ").is_err());
    for target in ["", "bad%0", "//example.org", "a b", "other:sample"] {
        assert!(!valid_target(target));
    }
    assert!(valid_target("https://example.org/a"));
    assert!(Document::parse("text\nfirst [open\nsecond [still open").is_ok());
    Ok(())
}

#[test]
fn an_unmatched_style_opener_remains_text_after_a_complete_span() -> Result<(), SourceError> {
    let nodes = inlines("**first** tail *unfinished", 1, 0)?;
    assert!(
        matches!(nodes.as_slice(), [Inline::Strong(_),Inline::Text(text)] if text==" tail *unfinished")
    );
    Ok(())
}

#[test]
fn both_models_infer_plain_text_from_nested_styles() -> Result<(), String> {
    for word in ["mark", "marea", "海", "cafe\u{301}", "🌦️", "a & b"] {
        for (outer, inner) in [("*", "**"), ("**", "*"), ("~~", "*"), ("**", "~~")] {
            for suffix in ["", " end"] {
                let source = format!("# {outer}start {inner}{word}{inner}{suffix}{outer}\n\nBody");
                let title = format!("start {word}{suffix}");
                assert_eq!(
                    Document::parse(&source)?.take_title(),
                    Some(title.clone()),
                    "{source}"
                );
                assert_eq!(
                    extended::Document::parse(&source)?.take_title(),
                    Some(title),
                    "{source}"
                );
            }
        }
    }
    for text in [
        "~one~",
        "* *",
        "a ! b",
        "*a ![unclosed*",
        "x *[unclosed*",
        "x *[a [b*",
        "~~old ~~",
        "*[x](file)*",
        "*a**b*",
        "*a***b**",
        "x *a *b*",
    ] {
        Document::parse(text)?;
        extended::Document::parse(text)?;
    }
    Ok(())
}

#[test]
fn detailed_errors_retain_header_offsets_and_legacy_messages() -> Result<(), String> {
    for (source, line) in [
        (" \t", None),
        ("Title\r\n\r\n### skip", Some(6)),
        ("α\n[link](bad%xx)", Some(5)),
        ("```rs", Some(4)),
    ] {
        let legacy = Document::parse_detailed(source, 3).err();
        let mut budget = 4096;
        let current = extended::Document::parse_detailed(source, 3, &mut budget).err();
        assert_eq!(legacy, current);
        let Some(current) = current else {
            return Err("invalid source accepted".into());
        };
        assert_eq!(current.line, line);
        assert_eq!(
            Document::parse_after(source, 3).err(),
            Some(current.to_string())
        );
        assert_eq!(
            extended::Document::parse_after(source, 3).err(),
            Some(current.to_string())
        );
        assert_eq!(budget, 4096);
    }
    Ok(())
}

#[test]
fn shared_inline_syntax_preserves_metadata_and_source_lines() -> Result<(), String> {
    for newline in ["\n", "\r\n"] {
        let source = [
            "# **海 *map***",
            "",
            "Read *[a `]`](page)*,",
            "~~see [**b**](other)~~ [unclosed",
            "and 🌦️ [more](#end).",
            "",
            "- `[skip](code)` and [c](file)",
        ]
        .join(newline);
        let mut original = Document::parse_after(&source, 3)?;
        let mut extended = extended::Document::parse_after(&source, 3)?;
        assert_eq!(original.node_count(), extended.node_count());
        assert_eq!(original.first_paragraph(), extended.first_paragraph());
        assert_eq!(original.links(), extended.links());
        assert_eq!(
            original.links(),
            alloc::vec![("page", 6), ("other", 7), ("#end", 8), ("file", 10)]
        );
        assert_eq!(original.take_title(), extended.take_title());
    }
    Ok(())
}

#[test]
fn images_and_escapes_remain_specific_to_extended_markdown() -> Result<(), String> {
    let source = "![wave](sea.png)\\\n\\*literal\\*";
    let original = Document::parse(source)?;
    let extended = extended::Document::parse(source)?;
    assert_eq!(
        original.first_paragraph().as_deref(),
        Some("![wave](sea.png)\\ \\literal\\")
    );
    assert!(original.links().is_empty());
    assert_eq!(
        extended.first_paragraph().as_deref(),
        Some("wave *literal*")
    );
    assert_eq!(extended.images(), alloc::vec![("sea.png", 1)]);
    Ok(())
}

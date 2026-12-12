use super::*;
#[test]
fn incomplete_inline_markers_remain_literal() {
    let references = References::new();
    for s in ["label\ncontinued]", "unclosed", "a ` `", "a `"] {
        assert!(
            InlineSpans::new(s, &references).label_end(s, true).is_err(),
            "{s}"
        );
    }
    for tail in ["x`", "![a]", "[incomplete", "*"] {
        let source = format!("**{tail}");
        assert!(
            InlineSpans::new(&source, &references)
                .style_pairs(&source)
                .is_empty()
        );
    }
    for source in [
        r"*an escaped \* followed by a closer*",
        "*[Outer [inner*",
        r"*one ! two \x*",
        "*[a [b*",
    ] {
        let pairs = InlineSpans::new(source, &references).style_pairs(source);
        assert_eq!(pairs.get(&0).map(|p| p.1), source.rfind('*'));
    }
    assert!(
        inlines("nested", 3, 17, &references, &mut 100)
            .is_err_and(|error| error.line == Some(3) && error.detail.contains("inline nesting"))
    );
}

#[test]
fn inline_delimiters_preserve_complete_spans_during_style_scans() -> Result<(), String> {
    let source = "a *italic* **bold** ~~old~~ *read [a `]`](file) and `*`*. ![image](placeholder)";
    let doc = Document::parse(source)?;
    assert_eq!(doc.links(), alloc::vec![("file", 1)]);
    assert_eq!(doc.images(), alloc::vec![("placeholder", 1)]);
    assert!(Document::parse("[x](a%z)").is_err());
    Ok(())
}

#[test]
fn linked_images_keep_their_source_lines_and_contribute_plain_alt_text() -> Result<(), String> {
    let doc = Document::parse_after(
        "Intro\n*[![A **harbor** `map`](art.svg \"Chart (detail)\")](/about/)*\n`![Example](literal.svg)`",
        5,
    )?;
    assert_eq!(doc.images(), alloc::vec![("art.svg", 7)]);
    assert_eq!(doc.links(), alloc::vec![("/about/", 7)]);
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("Intro A harbor map ![Example](literal.svg)")
    );

    let doc = Document::parse("# Harbor\n\n![](decoration.svg)\n\nAbout the harbor.")?;
    assert_eq!(doc.first_paragraph().as_deref(), Some("About the harbor."));
    Ok(())
}

#[test]
fn nested_brackets_in_image_descriptions_are_literal_text() -> Result<(), String> {
    let doc = Document::parse(
        r#"[![Map [north pier] and \[south\]](map(north).svg)](/maps/) ![Chart [detail]][chart]

[chart]: chart.svg"#,
    )?;
    assert_eq!(doc.links(), alloc::vec![("/maps/", 1)]);
    assert_eq!(
        doc.images(),
        alloc::vec![("map(north).svg", 1), ("chart.svg", 1)]
    );
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("Map [north pier] and [south] Chart [detail]")
    );
    assert!(
        Document::parse("![Outer [unfinished ![Inner](chart.svg)")?
            .images()
            .contains(&("chart.svg", 1))
    );
    let nested = "[".repeat(17);
    assert!(
        InlineSpans::new(&nested, &References::new())
            .label_end(&nested, false)
            .is_err()
    );
    Ok(())
}

#[test]
fn rejects_invalid_image_sources_and_preserves_unclosed_markup() -> Result<(), String> {
    for source in [
        "",
        "broken%2",
        "#top",
        "//example.org/x",
        "data:image/png",
        "a b",
    ] {
        assert!(
            Document::parse_after(&format!("![Alt]({source})"), 4)
                .is_err_and(|error| error.contains("line 5: invalid Markdown image source")),
            "{source}"
        );
    }
    let doc = Document::parse("![Unclosed](missing\n![Present](map.svg)")?;
    assert_eq!(doc.images(), alloc::vec![("map.svg", 2)]);
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Paragraph(nodes)] if matches!(
            nodes.first(), Some(Inline::Text(text)) if text == "![Unclosed](missing\n"
        )
    ));
    Ok(())
}

#[test]
fn legacy_destination_fallback_preserves_links_and_leaves_incomplete_images_literal()
-> Result<(), String> {
    let doc = Document::parse(concat!(
        "[Download](notes(draft.txt) [About](/about/)\n",
        "![Incomplete](notes(draft.svg)\n",
        "[Malformed](notes draft.txt(1)",
    ))?;
    assert_eq!(
        doc.links(),
        alloc::vec![("notes(draft.txt", 1), ("/about/", 1)]
    );
    assert!(doc.images().is_empty());
    Ok(())
}

#[test]
fn incomplete_destinations_preserve_later_links_and_images_on_the_same_line() -> Result<(), String>
{
    let doc = Document::parse(concat!(
        "![Unfinished](north( [Draft](unfinished [Notes](  notes(v2).md  'See (appendix' )\n",
        "*![Draft](unknown( ![Pier](maps/café(2).svg \"Tide ) chart\")*",
    ))?;
    assert_eq!(doc.links(), alloc::vec![("notes(v2).md", 1)]);
    assert_eq!(doc.images(), alloc::vec![("maps/café(2).svg", 2)]);
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("![Unfinished](north( [Draft](unfinished Notes ![Draft](unknown( Pier")
    );
    Ok(())
}

#[test]
fn ordinary_parentheses_do_not_start_indexed_destinations() {
    let text = "(draft) [Map](harbor.svg)";
    let destinations = Destinations::new(text);
    assert!(destinations.parse(&text[1..], false).is_none());
    let url = text.trim_prefix("(draft) [Map](");
    assert_eq!(
        destinations.parse(url, false),
        Some(("harbor.svg", None, ""))
    );
}

#[test]
fn prose_can_end_in_a_bracketed_link_before_a_table() -> Result<(), String> {
    let doc = Document::parse(concat!(
        "*[See [map] and [North pier][chart] for details.]*\n",
        "| Harbor |\n| --- |\n| North pier |\n\n",
        "[chart]: /chart/",
    ))?;
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Paragraph(_), Block::Table(_)]
    ));
    assert_eq!(doc.links(), alloc::vec![("/chart/", 1)]);
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("[See [map] and North pier for details.]")
    );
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
    let nodes = inlines(
        "**first** tail *unfinished",
        1,
        0,
        &References::new(),
        &mut 100,
    )?;
    assert!(
        matches!(nodes.as_slice(), [Inline::Strong(_),Inline::Text(text)] if text==" tail *unfinished")
    );
    Ok(())
}

#[test]
fn descriptions_prefer_top_level_prose_after_lists() -> Result<(), String> {
    let doc = Document::parse("- At a glance\n\nThe full introduction.")?;
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("The full introduction.")
    );
    Ok(())
}

#[test]
fn descriptions_fall_back_to_nested_paragraphs() -> Result<(), String> {
    let doc = Document::parse("> - 1. First *field* note")?;
    assert_eq!(doc.first_paragraph().as_deref(), Some("First field note"));
    Ok(())
}

#[test]
fn public_markdown_destinations_enforce_link_and_image_rules() {
    assert_eq!(
        LinkTarget::parse("#chart").as_ref().map(LinkTarget::as_str),
        Some("#chart")
    );
    assert!(LinkTarget::parse("ftp://example.org/chart.svg").is_none());
    assert!(ImageSource::parse("#chart").is_none());
    assert_eq!(
        ImageSource::parse("maps/chart.svg")
            .as_ref()
            .map(ImageSource::as_str),
        Some("maps/chart.svg")
    );
}

#[test]
fn escaped_quotes_in_inline_and_reference_titles_are_literal() -> Result<(), String> {
    let doc = Document::parse(
        r#"[Notes](notes "The \"north\" pier") ![Chart][map]

[map]: map.svg 'It\'s Étienne\'s \\ chart'"#,
    )?;
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Paragraph(nodes)] if matches!(
            nodes.as_slice(),
            [Inline::Link { title: Some(link), .. }, Inline::Text(_), Inline::Image { title: Some(image), .. }]
                if link == "The \"north\" pier" && image == "It's Étienne's \\ chart"
        )
    ));
    Ok(())
}

#[test]
fn escaped_title_attributes_charge_the_bytes_the_renderer_uses() -> Result<(), String> {
    let source = r#"![Map][chart] [Notes](/map/ "It\'s")

[chart]: x.svg "l\"été & the <pier>""#;
    let expected = "x.svgl&quot;été &amp; the &lt;pier&gt;/map/It&apos;s".len();
    let mut remaining = expected;
    Document::parse_with_attribute_budget(source, 0, &mut remaining)?;
    assert_eq!(remaining, 0);

    let mut remaining = expected - 1;
    assert!(Document::parse_with_attribute_budget(source, 0, &mut remaining).is_err());
    assert_eq!(remaining, expected - 1);
    Ok(())
}

#[test]
fn malformed_reference_syntax_stays_literal_and_valid_definitions_have_source_lines()
-> Result<(), String> {
    let source = concat!(
        "    [indented]: indented.svg\n",
        "[a[b]: not-a-key.svg\n",
        "[empty]:\n",
        "[extra]: extra.svg 'Title' extra\n",
        "[unclosed]: missing.svg 'Unfinished title\n",
        "[chart]: <map.svg> 'A chart'\n\n",
        "[Empty]() ![Try][nested[bracket] ![Unfinished](other.svg \"Unfinished\n",
        "![Map][chart]\n\n![Missing][unfinished",
    );
    let doc = Document::parse(source)?;
    assert!(doc.links().is_empty());
    assert_eq!(doc.images(), alloc::vec![("map.svg", 9)]);
    assert!(
        doc.first_paragraph()
            .is_some_and(|text| text.contains("[unclosed]:"))
    );
    assert!(matches!(
        doc.blocks.last(),
        Some(Block::Paragraph(nodes)) if plain_text(nodes) == "![Missing][unfinished"
    ));
    assert!(
        Document::parse_after("[chart]: //example.org/chart.svg", 4)
            .is_err_and(|e| e.starts_with("line 5: invalid Markdown reference target"))
    );
    Ok(())
}

#[test]
fn malformed_linked_image_labels_keep_the_surrounding_text() {
    let tail = "See ![missing](unfinished";
    assert_eq!(
        InlineSpans::new(tail, &References::new()).label_end(tail, true),
        Ok(13)
    );
}

#[test]
fn reference_attributes_charge_each_use_before_the_document_is_returned() -> Result<(), String> {
    let source = "[Pier][map]\n\n> ![Chart][map]\n\n[map]: map.svg 'A&B'";
    let mut remaining = 28;
    Document::parse_with_attribute_budget(source, 0, &mut remaining)?;
    assert_eq!(remaining, 0);

    let mut remaining = 27;
    let result = Document::parse_with_attribute_budget(source, 5, &mut remaining);
    assert!(result.is_err_and(|e| e.starts_with("line 8: exceeds expanded Markdown")));
    assert_eq!(remaining, 27);
    Ok(())
}

#[test]
fn nested_blocks_and_tables_resolve_forward_references_in_source_order() -> Result<(), String> {
    let doc = Document::parse_after(
        concat!(
            "> A reading  \n> from the [North pier][ station   NOTES ].\n\n",
            "- [X] Visit the station\n  4. Check [Station notes][].\n  5. Take ![a map][chart].\n\n",
            "| Location | Plan |\n| --- | :---: |\n| `pier|dock` | [Station notes] |\n",
            "| Pier \\| dock | ![chart] |\n\n",
            "[Station notes]: /notes/\n[chart]: café.svg 'Harbor chart'",
        ),
        3,
    )?;
    assert_eq!(
        doc.links(),
        alloc::vec![("/notes/", 5), ("/notes/", 8), ("/notes/", 13)]
    );
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("A reading from the North pier.")
    );
    assert_eq!(doc.images(), alloc::vec![("café.svg", 9), ("café.svg", 14)]);
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Quote(_), Block::List(List { items, .. }), Block::Table(Table { alignments, rows, .. })]
            if matches!(items.as_slice(), [ListItem { checked: Some(true), blocks }]
                if matches!(blocks.as_slice(),
                    [Block::Paragraph(_), Block::List(List { start: Some(4), .. })]))
            && matches!(alignments.as_slice(), [Alignment::Default, Alignment::Center])
            && plain_text(&rows[0][0]) == "pier|dock"
            && plain_text(&rows[1][0]) == "Pier | dock"
    ));
    Ok(())
}

#[test]
fn fenced_definitions_stay_literal_and_excess_nesting_reports_a_line() -> Result<(), String> {
    let doc = Document::parse("[reference]\n\n```\n[reference]: /in-code/\n```")?;
    assert!(doc.links().is_empty());
    assert_eq!(
        Document::parse_after("```rust\nunfinished", 4)
            .err()
            .as_deref(),
        Some("line 5: unclosed code fence")
    );
    assert!(
        Document::parse_after(&format!("{}Quoted", "> ".repeat(18)), 4)
            .is_err_and(|e| e == "line 5: block nesting exceeds 16 levels")
    );
    Ok(())
}

#[test]
fn descriptions_collapse_explicit_backslash_line_breaks() -> Result<(), String> {
    let doc = Document::parse("Water level\\\nrecorded at noon.")?;
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Paragraph(nodes)] if matches!(
            nodes.as_slice(),
            [Inline::Text(_), Inline::HardBreak, Inline::Text(_)]
        )
    ));
    assert_eq!(
        doc.first_paragraph().as_deref(),
        Some("Water level recorded at noon.")
    );
    Ok(())
}

#[test]
fn lists_expand_tabs_at_each_level_and_keep_tabs_in_fenced_code() -> Result<(), String> {
    for (with_tabs, with_spaces) in [
        ("-   Parent\n\t- Child", "-   Parent\n    - Child"),
        (
            "- Parent\n\t- Child\n\t\t- Grandchild",
            "- Parent\n    - Child\n        - Grandchild",
        ),
        ("-\tParent\n\t- Child", "-   Parent\n    - Child"),
        ("> -\tParent\n> \t- Child", "> - Parent\n>   - Child"),
        (
            "- Parent\n  ```\n\tcode\tvalue\n  ```",
            "- Parent\n  ```\n    code\tvalue\n  ```",
        ),
    ] {
        let actual = Document::parse(with_tabs)?;
        assert_eq!(
            format!("{actual:?}"),
            format!("{:?}", Document::parse(with_spaces)?)
        );
    }
    assert!(
        Document::parse("- ![Bad](#fragment)")
            .is_err_and(|e| e.starts_with("line 1: invalid Markdown image source"))
    );
    Ok(())
}

#[test]
fn task_markers_adjacent_to_text_are_literal() -> Result<(), String> {
    let doc = Document::parse("- [x]marker")?;
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::List(List { items, .. })] if items[0].checked.is_none()
    ));
    assert_eq!(doc.first_paragraph().as_deref(), Some("[x]marker"));
    Ok(())
}

#[test]
fn ambiguous_table_rows_remain_text() -> Result<(), String> {
    for source in [
        "Water | Location\n--- | invalid",
        "Water | Location\n--- | --- | ---",
    ] {
        let doc = Document::parse(source)?;
        assert!(matches!(doc.blocks.as_slice(), [Block::Paragraph(_)]));
    }
    let doc = Document::parse("Water | Height\n:--- | ---:\n`unfinished | \\meter")?;
    assert!(matches!(
        doc.blocks.as_slice(),
        [Block::Table(Table { alignments, rows, .. })]
            if matches!(alignments.as_slice(), [Alignment::Left, Alignment::Right])
                && plain_text(&rows[0][0]) == "`unfinished"
                && plain_text(&rows[0][1]) == "\\meter"
    ));
    Ok(())
}

#[test]
fn literal_pipes_preserve_prose_next_to_tables_and_breaks() -> Result<(), String> {
    for prose in ["Use `a|b` here.", r"Use a\|b here."] {
        let doc = Document::parse(&format!("{prose}\n---"))?;
        assert!(matches!(
            doc.blocks.as_slice(),
            [Block::Paragraph(_), Block::Break]
        ));
        assert_eq!(doc.first_paragraph().as_deref(), Some("Use a|b here."));

        let doc = Document::parse(&format!("| Column |\n---\n| Cell |\n{prose}"))?;
        assert!(matches!(
            doc.blocks.as_slice(),
            [Block::Table(Table { rows, .. }), Block::Paragraph(_)] if rows.len() == 1
        ));
    }
    Ok(())
}

#[test]
fn wide_table_rows_report_their_source_line() {
    let source = "| Place | Height |\n| --- | --- |\n| Pier | 2 m | High |";
    assert!(
        Document::parse_after(source, 5)
            .is_err_and(|error| { error == "line 8: table row has 3 cells, expected at most 2" })
    );
}

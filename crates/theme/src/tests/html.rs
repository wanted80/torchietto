use super::*;

#[test]
fn extended_renderer_preserves_ordered_list_starts_and_code_language_classes() -> Result<(), String>
{
    let doc =
        Document::parse("4. Fourth\n5. Fifth\n\n---\n\n```rust\na < b\n```\n\n```\nA | B\n```")?;
    assert_eq!(
        extended_markdown(&doc, "", "", 1).as_str(),
        "<ol start=\"4\">\n<li>Fourth</li>\n<li>Fifth</li>\n</ol>\n<hr>\n<pre><code class=\"language-rust\">a &lt; b</code></pre>\n<pre><code>A | B</code></pre>\n"
    );
    Ok(())
}

#[test]
fn tables_preserve_headers_alignment_and_missing_cells() -> Result<(), String> {
    let header = "Name | Height\n:--- | ---:";
    let doc = Document::parse(header)?;
    let html = extended_markdown(&doc, "", "", 1);
    assert!(
        html.as_str()
            .contains("<th scope=\"col\" class=\"align-right\">Height</th>")
    );
    assert!(!html.as_str().contains("<tbody>"));

    let doc = Document::parse(&alloc::format!("{header}\n| Pier |\n| Shore | 2 m |"))?;
    let html = extended_markdown(&doc, "", "", 1);
    assert!(
        html.as_str()
            .contains("<td class=\"align-left\">Pier</td><td class=\"align-right\"></td>")
    );
    assert!(html.as_str().contains("<td class=\"align-right\">2 m</td>"));
    Ok(())
}

#[test]
fn escapes_author_text_in_text_and_attributes() -> Result<(), String> {
    assert_eq!(escape("<>&\"'"), "&lt;&gt;&amp;&quot;&apos;");
    let doc = Document::parse("Raw <b> and `<em>`. *Hello `*` world*.")?;
    assert_eq!(
        extended_markdown(&doc, "", "", 1).as_str(),
        "<p>Raw &lt;b&gt; and <code>&lt;em&gt;</code>. <em>Hello <code>*</code> world</em>.</p>\n"
    );
    Ok(())
}

#[test]
fn renders_linked_images_with_escaped_alternative_text_and_titles() -> Result<(), String> {
    let doc = Document::parse(
        r#"[![A *map* <&"'](map.svg?v=1&detail=2 'Map <&" (detail)')](/about/) ![](/assets/dot.svg)"#,
    )?;
    assert_eq!(
        extended_markdown(&doc, "/notes", "/articles/tides/", 1).as_str(),
        concat!(
            r#"<p><a href="/notes/about/"><img src="/notes/articles/tides/map.svg?v=1&amp;detail=2" alt="A map &lt;&amp;&quot;&apos;" title="Map &lt;&amp;&quot; (detail)"></a> "#,
            "<img src=\"/notes/assets/dot.svg\" alt=\"\"></p>\n"
        )
    );
    Ok(())
}

#[test]
fn frames_standalone_images_and_preserves_inline_images() -> Result<(), String> {
    let doc = Document::parse(
        "[![Tide map][map]][view]\n\nSee ![small map][map] here.\n\n[map]: maps/tide.png\n[view]: /about/",
    )?;
    assert_eq!(
        extended_markdown(&doc, "/notes", "/articles/tides/", 1).as_str(),
        concat!(
            r#"<figure class="prose-media"><a href="/notes/about/"><img src="/notes/articles/tides/maps/tide.png" alt="Tide map"></a></figure>"#,
            "\n",
            r#"<p>See <img src="/notes/articles/tides/maps/tide.png" alt="small map"> here.</p>"#,
            "\n"
        )
    );
    Ok(())
}

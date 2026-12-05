use super::*;
#[test]
fn escapes_author_text_in_text_and_attributes() -> Result<(), String> {
    assert_eq!(escape("<>&\"'"), "&lt;&gt;&amp;&quot;&apos;");
    let doc = Document::parse("Raw <b> and `<em>`. *Hello `*` world*. ![image](missing.png)")?;
    assert_eq!(
        markdown(&doc, "", "", 1).as_str(),
        "<p>Raw &lt;b&gt; and <code>&lt;em&gt;</code>. <em>Hello <code>*</code> world</em>. ![image](missing.png)</p>\n"
    );
    Ok(())
}

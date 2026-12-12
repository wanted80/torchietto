use alloc::format;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellInput {
    Template,
    RenderedPrefix,
}
/// Check the placeholder in the template and its actual insertion point after expansion.
pub(super) fn shell(source: &str, input: ShellInput) -> bool {
    let source = source.trim_prefix('\u{feff}');
    let s = source.to_ascii_lowercase();
    let mut pos = 0;
    let mut inside = false;
    let mut seen_head = false;
    let mut seen_body = false;
    let mut in_noscript = false;
    let mut hits = 0;
    while pos < s.len() {
        let tail = &s[pos..];
        if tail.starts_with("<!--") {
            let Some(n) = tail.find("-->") else {
                return false;
            };
            pos += n + 3;
            continue;
        }
        if tail.starts_with('<') {
            let Some(end) = tag_end(tail) else {
                return false;
            };
            let tag = tail[1..end].split_ascii_whitespace().next().unwrap_or("");
            if in_noscript
                && !matches!(
                    tag,
                    "meta" | "meta/" | "link" | "link/" | "style" | "/noscript"
                )
            {
                return false;
            }
            if input == ShellInput::RenderedPrefix
                && !seen_head
                && !matches!(tag, "!doctype" | "html" | "head")
            {
                return false;
            }
            if tag == "head" {
                if seen_head || seen_body {
                    return false;
                }
                seen_head = true;
                inside = true
            } else if matches!(tag, "/head" | "body" | "/html") {
                seen_body |= tag == "body";
                inside = false
            } else if input == ShellInput::RenderedPrefix && matches!(tag, "noscript" | "/noscript")
            {
                // With scripting disabled, the browser parses head metadata inside noscript.
                in_noscript = tag == "noscript";
                pos += end + 1;
                continue;
            } else if matches!(tag, "title" | "style" | "script" | "template" | "noscript") {
                let closing = format!("</{tag}>");
                let Some(n) = tail[end + 1..].find(&closing) else {
                    return false;
                };
                pos += end + 1 + n + closing.len();
                continue;
            }
            if inside
                && !matches!(
                    tag,
                    "head" | "meta" | "link" | "base" | "meta/" | "link/" | "base/"
                )
            {
                return false;
            }
            pos += end + 1;
        } else {
            let n = tail.find('<').unwrap_or(tail.len());
            if input == ShellInput::RenderedPrefix {
                if !tail[..n].bytes().all(|b| b.is_ascii_whitespace()) {
                    return false;
                }
            } else if inside {
                hits += crate::parser::head_count(&source[pos..pos + n])
            }
            pos += n
        }
    }
    match input {
        ShellInput::Template => hits == 1 && !inside,
        ShellInput::RenderedPrefix => inside && !in_noscript,
    }
}
fn tag_end(tail: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in tail.bytes().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None
            }
        } else if b == b'\'' || b == b'"' {
            quote = Some(b)
        } else if b == b'>' {
            return Some(i);
        }
    }
    None
}

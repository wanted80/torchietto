use super::*;
#[test]
fn equivalent_spellings_share_only_the_comparison_key() {
    for (a, b) in [
        ("tags/Café", "tags/CAFE\u{301}"),
        ("a\u{301}\u{327}", "a\u{327}\u{301}"),
        ("가각", "가각"),
        ("\u{301}\u{327}/D", "\u{327}\u{301}/d"),
        ("ABC", "abc"),
    ] {
        assert_eq!(comparison_key(a), comparison_key(b));
    }
    assert_ne!(comparison_key("café"), comparison_key("cafe"));
}

#[test]
fn all_hangul_syllables_match_their_decomposed_path() {
    // Enumerate the modern leading, medial and trailing Jamo in Unicode order.
    let mut syllables = ('\u{ac00}'..='\u{d7a3}').map(|c| format!("tags/{c}/"));
    for first in '\u{1100}'..='\u{1112}' {
        for vowel in '\u{1161}'..='\u{1175}' {
            for last in std::iter::once(None).chain(('\u{11a8}'..='\u{11c2}').map(Some)) {
                let mut path = format!("tags/{first}{vowel}");
                path.extend(last);
                path.push('/');
                assert_eq!(syllables.next().map(|s| comparison_key(&s)), Some(path));
            }
        }
    }
    assert!(syllables.next().is_none());
}

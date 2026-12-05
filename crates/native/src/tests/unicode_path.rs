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

#![allow(
    clippy::expect_used,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
#[test]
fn markdown_budget_accepts_the_limit_and_names_the_document_that_exceeds_it() -> Result<()> {
    let mut budget = MarkdownBudget::default();
    let error = budget
        .parse("oversized.md", &"x".repeat(262_145), 0)
        .expect_err("oversized body");
    assert!(error.contains("oversized.md") && error.contains("256 KiB"));
    let error = budget
        .parse("article.md", "```", 3)
        .expect_err("unclosed fence");
    assert!(error.contains("article.md: line 4"));
    for (bytes, nodes, message) in [
        (33_554_431, 0, "Markdown budget"),
        (0, 199_998, "node budget"),
    ] {
        let mut budget = MarkdownBudget { bytes, nodes };
        budget.parse("one.md", "x", 0)?;
        let error = budget
            .parse("two.md", "y", 0)
            .expect_err("fixture must be rejected");
        assert!(error.contains("two.md") && error.contains(message));
    }
    Ok(())
}

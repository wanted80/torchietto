//! Focused mutation gate. Each test must pass before its corresponding edit and fail afterwards.
#[path = "../tools/workspace.rs"]
mod workspace;
use std::{fs, path::Path, process::Command};
use workspace::{TempDir, copy_tree};

#[test]
#[ignore = "rebuilds deliberately modified sources in an isolated workspace"]
fn focused_tests_detect_application_regressions() -> std::io::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = TempDir::new()?;
    let root = &scratch.path;
    for dir in [
        "crates",
        "src",
        "benches",
        "tools",
        "tests",
        "demo/content",
        "demo/site",
        ".github",
        "examples",
        ".devcontainer",
        ".cargo",
        "vendor",
    ] {
        copy_tree(&source.join(dir), &root.join(dir))?;
    }
    for file in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        fs::copy(source.join(file), root.join(file))?;
    }
    let model = &["--lib", "-p", "torchietto-model"][..];
    let theme = &["--lib", "-p", "torchietto-theme"][..];
    let native = &["--lib", "-p", "torchietto-native"][..];
    let cli = &["--test", "contracts"][..];
    let mut cases = vec![
        (
            cli,
            "crates/native/src/authoring.rs",
            "skipped.push(k.into())",
            "created.push(k.into())",
            "cli::terminal_workflow_and_usage_errors",
        ),
        (
            cli,
            "crates/native/src/terminal.rs",
            r#"concat!("Torchietto ", env!("CARGO_PKG_VERSION"))"#,
            r#""Torchietto""#,
            "cli::terminal_workflow_and_usage_errors",
        ),
        (
            cli,
            "crates/native/src/cli/arguments.rs",
            "effective = true",
            "effective = false",
            "inspection_and_theme_inheritance",
        ),
        (
            cli,
            "crates/native/src/cli/dispatch.rs",
            r#"format!("site/theme/{key}")"#,
            r#"format!("site/{key}")"#,
            "inspection_and_theme_inheritance",
        ),
        (
            cli,
            "crates/native/src/preview.rs",
            "state.site = Arc::new(site);",
            "drop(site);",
            "preview::private_preview_serves_the_last_valid_snapshot_and_recovers",
        ),
        (
            native,
            "crates/native/src/authoring.rs",
            "let _ = fs::remove_dir_all(p);",
            "let _ = p;",
            "cli::tests::interrupted_markdown_draft_rolls_back_the_directory",
        ),
        (
            cli,
            "crates/native/src/image.rs",
            "(be32(&d[16..20]), be32(&d[20..24]))",
            "(be32(&d[20..24]), be32(&d[16..20]))",
            "covers::cover_headers_supply_the_published_intrinsic_dimensions",
        ),
        (
            native,
            "crates/native/src/fsutil.rs",
            "let _ = fs::remove_file(&p);",
            "let _ = &p;",
            "fsutil::tests::bounded_reads_and_failed_writes_keep_files_consistent",
        ),
        (
            native,
            "crates/native/src/preview/http.rs",
            "n.fetch_sub(1, Ordering::Relaxed);",
            "n.fetch_add(1, Ordering::Relaxed);",
            "preview::http::tests::event_streams_send_heartbeats_and_enforce_capacity",
        ),
        (
            native,
            "crates/native/src/catalog.rs",
            "self.nodes > 200_000",
            "self.nodes >= 200_000",
            "catalog::tests::markdown_budget_accepts_the_limit_and_names_the_document_that_exceeds_it",
        ),
        (
            native,
            "crates/native/src/assets.rs",
            "digest(FNV_OFFSET, &bytes) != *expected",
            "digest(FNV_OFFSET, &bytes) == *expected",
            "assets::tests::asset_reads_verify_the_size_digest_and_output_writer",
        ),
        (
            model,
            "crates/model/src/lib.rs",
            "year.is_multiple_of(400)",
            "year.is_multiple_of(100)",
            "tests::validates_dates_and_routes",
        ),
        (
            theme,
            "crates/theme/src/html.rs",
            r#"out.push_str("&lt;")"#,
            "out.push('<')",
            "html::tests::escapes_author_text_in_text_and_attributes",
        ),
        (
            native,
            "crates/native/src/publication/activation.rs",
            "at(backup, rename(backup, output))?",
            "let _ = backup;",
            "publication::tests::failed_activation_restores_previous_publication",
        ),
        (
            cli,
            "crates/native/src/catalog.rs",
            "f.eq_ignore_ascii_case(source_name)",
            "f.as_str() == source_name",
            "regressions::rejects_case_aliases_of_required_sources_before_publication",
        ),
        (
            cli,
            "crates/model/src/lib.rs",
            r#"scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")"#,
            "rest.len() <= url.len()",
            "regressions::documents_keep_their_item_links_in_archives_and_on_the_homepage",
        ),
        (
            cli,
            "crates/native/src/publication/validation.rs",
            "crate::unicode_path::comparison_key(component_path)",
            "component_path.to_lowercase()",
            "regressions::rejects_canonically_equivalent_routes_and_asset_directories",
        ),
        (
            cli,
            "crates/native/src/css.rs",
            "self.resource(name, &reference).map_err(error)?;",
            "let _ = reference;",
            "regressions::validates_quoted_image_candidates_in_the_declaring_stylesheet",
        ),
        (
            native,
            "crates/native/src/preview.rs",
            r#""site/config.toml","#,
            r#""site","#,
            "preview::tests::watcher_ignores_tooling_and_tracks_optional_inputs",
        ),
        (
            cli,
            "crates/native/src/asset_build.rs",
            "&blob.digest().to_le_bytes()",
            "&0u64.to_le_bytes()",
            "assets::native_asset_build_tracks_dependencies_and_preserves_a_valid_build",
        ),
        (
            native,
            "crates/native/src/fingerprint.rs",
            "0x165667919e3779f9",
            "0x165667919e3779f1",
            "fingerprint::tests::matches_reference_at_size_boundaries",
        ),
    ];
    if cfg!(unix) {
        for workflow in [".github/workflows/pages.yml", "examples/github-pages.yml"] {
            cases.push((
                &["--test", "release"],
                workflow,
                r#""$CANDIDATE" == "$head_sha""#,
                r#""$CANDIDATE" != "$head_sha""#,
                "pages_deploys_only_the_current_successful_revision",
            ));
        }
    }
    for (suite, file, before, replacement, test) in cases {
        let path = root.join(file);
        let original = fs::read_to_string(&path)?;
        assert_eq!(
            original.matches(before).count(),
            1,
            "{file}: expected one mutation point"
        );
        let run = || {
            Command::new(env!("CARGO"))
                .current_dir(root)
                .env("CARGO_TARGET_DIR", root.join("target"))
                .args(["test", "--locked", "--offline"])
                .args(suite)
                .args([test, "--", "--exact"])
                .output()
        };
        let baseline = run()?;
        assert!(
            baseline.status.success()
                && String::from_utf8_lossy(&baseline.stdout)
                    .contains(&format!("test {test} ... ok")),
            "baseline {test}: {baseline:?}"
        );
        fs::write(&path, original.replace(before, replacement))?;
        let mutated = run()?;
        assert!(
            !mutated.status.success()
                && String::from_utf8_lossy(&mutated.stdout)
                    .contains(&format!("test {test} ... FAILED")),
            "expected the named assertion to fail for {file}: {mutated:?}"
        );
        fs::write(&path, original)?;
        println!("Detected mutation in {file} with {test}");
    }
    if cfg!(target_os = "linux") {
        let path = root.join("tools/xtask/coverage.rs");
        let original = fs::read_to_string(&path)?;
        let pattern = "preview-%p-%m%c.profraw";
        assert_eq!(original.matches(pattern).count(), 1);
        let run = || {
            Command::new(env!("CARGO"))
                .current_dir(root)
                .env("CARGO_TARGET_DIR", root.join("target"))
                .args(["xtask", "coverage"])
                .output()
        };
        let baseline = run()?;
        assert!(
            baseline.status.success(),
            "coverage baseline: {}",
            String::from_utf8_lossy(&baseline.stderr)
        );
        fs::write(&path, original.replace(pattern, "preview-%p-%m.profraw"))?;
        let mutant = run()?;
        let error = String::from_utf8_lossy(&mutant.stderr);
        assert!(
            !mutant.status.success()
                && (error.contains("preview subprocess recorded no counters")
                    || error.contains("no executed lines recorded for preview/")),
            "preview coverage mutation: {error}"
        );
        println!("Detected loss of counters from the terminated preview subprocess");
        fs::write(&path, original)?;
        let model = root.join("crates/model/src/lib.rs");
        let original = fs::read_to_string(&model)?;
        let declaration = "pub fn valid_date(s: &str) -> bool {";
        assert_eq!(original.matches(declaration).count(), 1);
        fs::write(
            model,
            original.replace(
                declaration,
                &format!(
                    "{declaration}\n    if s == \"1777-01-01\" {{\n        return true;\n    }}"
                ),
            ),
        )?;
        let mutant = run()?;
        assert!(
            !mutant.status.success()
                && String::from_utf8_lossy(&mutant.stderr)
                    .contains("Rust line coverage requires every executable line"),
            "uncovered line was accepted: {mutant:?}"
        );
        println!("Detected an untested executable line in the model");
    }
    Ok(())
}

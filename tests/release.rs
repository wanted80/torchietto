//! Release and distribution contracts.
#[path = "../crates/native/src/tests/tempdir.rs"]
mod tempdir;

#[test]
#[ignore = "packages all crates against the public registry index"]
fn packaged_cli_builds_a_new_site() -> Result<(), Box<dyn std::error::Error>> {
    use std::{fs, path::Path, process::Command};

    let scratch = tempdir::TempDir::new()?;
    let target = scratch.path.join("target");
    // Outside the checkout, Cargo can resolve the staged crates against the public index.
    let status = Command::new(env!("CARGO"))
        .current_dir(&scratch.path)
        .args([
            "package",
            "--workspace",
            "--locked",
            "--allow-dirty",
            "--registry",
            "crates-io",
        ])
        .arg("--manifest-path")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .status()?;
    assert!(status.success(), "Cargo package verification failed");

    let cli = target
        .join("debug")
        .join(format!("torchietto{}", std::env::consts::EXE_SUFFIX));
    let site = scratch.path.join("site");
    fs::create_dir(&site)?;
    for args in [&["init"][..], &["new", "page", "about"]] {
        assert!(
            Command::new(&cli)
                .current_dir(&site)
                .args(args)
                .status()?
                .success()
        );
    }
    assert!(site.join("site/config.toml").is_file());
    assert!(
        site.join(".agents/skills/torchietto-authoring/SKILL.md")
            .is_file()
    );
    fs::write(
        site.join("content/pages/about/page.md"),
        "# About\n\nMy first site.",
    )?;
    assert!(
        Command::new(cli)
            .current_dir(&site)
            .arg("build")
            .status()?
            .success()
    );
    assert!(fs::read_to_string(site.join("public/about/index.html"))?.contains("My first site."));
    assert!(
        site.join("public/assets/site/fonts/torchietto-logo/torchietto-logo.woff2")
            .is_file()
    );
    Ok(())
}

#[test]
fn release_retries_keep_the_tagged_toolchain_when_upstream_stable_moves() {
    let pin = env!("CARGO_PKG_RUST_VERSION");
    assert!(
        include_str!("../rust-toolchain.toml")
            .lines()
            .any(|line| line == format!("channel = \"{pin}\""))
    );
    let container = include_str!("../.devcontainer/Dockerfile");
    let base = container.lines().next().unwrap_or_default();
    assert!(base.starts_with("FROM rust:") && base.contains("@sha256:"));
    assert!(
        container.contains(&format!("RUN rustup toolchain install {pin} --default ")),
        "the development image must default to the release compiler"
    );
    assert!(
        !container.contains("ENV RUSTUP_TOOLCHAIN"),
        "a runtime override would ignore the checked-out rust-toolchain.toml"
    );

    let stable_manifest = "channel-rust-stable.toml";
    let release = include_str!("../.github/workflows/release.yml");
    assert!(!release.contains(stable_manifest));
    let quality = include_str!("../.github/workflows/quality.yml");
    let checks: Vec<_> = quality
        .split("\n      - ")
        .filter(|step| step.contains(stable_manifest))
        .collect();
    assert_eq!(checks.len(), 1);
    assert!(checks[0].contains("if: github.event_name == 'pull_request'"));
}

#[test]
#[cfg(unix)]
fn pages_deploys_only_the_current_successful_revision() -> Result<(), Box<dyn std::error::Error>> {
    for (workflow, candidate) in [
        (
            include_str!("../.github/workflows/pages.yml"),
            "github.event.workflow_run.head_sha",
        ),
        (include_str!("../examples/github-pages.yml"), "github.sha"),
    ] {
        let (_, deploy) = workflow
            .split_once("\n  deploy:")
            .ok_or("missing deploy job")?;
        let (guard, action) = deploy
            .split_once("      - id: deploy")
            .ok_or("missing deploy step")?;
        assert!(guard.contains("group: github-pages"));
        assert!(guard.contains("contents: read"));
        assert!(guard.contains(&format!("CANDIDATE: ${{{{ {candidate} }}}}")));
        assert!(action.contains("if: steps.revision.outputs.current == 'true'"));
        let (_, script) = guard
            .split_once("        run: |\n")
            .ok_or("missing revision check")?;
        let script = format!(
            "set -e\ngh() {{ [[ \"$*\" = 'api repos/test/site/git/ref/heads/main --jq .object.sha' ]] && [[ -n \"$MAIN\" ]] && echo \"$MAIN\"; }}\n{script}"
        );
        for (head, success, result) in [
            ("new", true, "current=true"),
            ("newer", true, ""),
            ("", false, ""),
        ] {
            let run = std::process::Command::new("bash")
                .args(["-c", &script])
                .env("MAIN", head)
                .env("CANDIDATE", "new")
                .env("GITHUB_REPOSITORY", "test/site")
                .env("GITHUB_OUTPUT", "/dev/stdout")
                .output()?;
            assert_eq!(run.status.success(), success);
            assert_eq!(std::str::from_utf8(&run.stdout)?.trim(), result);
        }
    }
    Ok(())
}

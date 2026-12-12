#![allow(
    clippy::panic,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
use super::{
    activation::{activate, stage_publication},
    views::date_label,
};
use std::{fs, mem::DropGuard};
#[test]
fn failed_activation_restores_previous_publication() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("torchietto-rollback-{}", std::process::id()));
    fs::create_dir(&root)?;
    let _cleanup = DropGuard::new(&root, |p| {
        let _ = fs::remove_dir_all(p);
    });
    let stage = root.join("stage");
    let output = root.join("public");
    let old = root.join("previous");
    fs::create_dir(&output)?;
    fs::write(output.join("index.html"), "previous")?;
    fs::create_dir(&stage)?;
    let result = activate(
        &stage,
        &output,
        &old,
        &|a, b| {
            if a == stage {
                Err(std::io::Error::other("simulated rename failure"))
            } else {
                fs::rename(a, b)
            }
        },
        &|p| fs::remove_dir_all(p),
    );
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(output.join("index.html"))?, "previous");
    assert!(!old.exists());
    fs::write(stage.join("index.html"), "new")?;
    let warning = activate(&stage, &output, &old, &|a, b| fs::rename(a, b), &|_| {
        Err(std::io::Error::other("backup busy"))
    })
    .map_err(std::io::Error::other)?;
    assert!(warning.is_some_and(|s| s.contains("backup busy")));
    assert_eq!(fs::read_to_string(output.join("index.html"))?, "new");
    assert_eq!(fs::read_to_string(old.join("index.html"))?, "previous");
    Ok(())
}

#[test]
fn inserting_outputs_checks_collisions_names_and_combined_size() -> Result<()> {
    let mut outputs = Outputs::default();
    let file = || Blob::Bundled(b"abc");
    outputs.insert("file".into(), file())?;
    assert!(
        outputs
            .insert("file".into(), file())
            .is_err_and(|error| error.message().contains("collision"))
    );
    assert!(
        outputs
            .insert("con".into(), file())
            .is_err_and(|error| error.message().contains("nonportable"))
    );
    assert_eq!(outputs.bytes, 3);
    outputs.bytes = 1_073_741_821;
    outputs.insert("fits".into(), file())?;
    assert!(
        outputs
            .insert("too-large".into(), file())
            .is_err_and(|error| error.message().contains("1 GiB"))
    );
    assert_eq!(date_label("2020-03"), "");
    Ok(())
}

#[test]
fn failed_initial_activation_does_not_create_a_publication() -> std::io::Result<()> {
    let dir = crate::workspace::TempDir::new()?;
    let public = dir.path.join("public");
    let result = activate(
        &dir.path.join("missing-stage"),
        &public,
        &dir.path.join("backup"),
        &|a, b| fs::rename(a, b),
        &|_| panic!("unexpected backup"),
    );
    assert!(result.is_err_and(|error| error.message().contains("missing-stage")));
    assert!(!public.exists());
    Ok(())
}

#[test]
fn rejects_staging_paths_that_are_regular_files()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = crate::workspace::TempDir::new()?;
    crate::authoring::init(&dir.path)?;
    let site = validate(&dir.path)?;
    for name in [".torchietto-previous", ".torchietto-stage", "public"] {
        let path = dir.path.join(name);
        fs::write(&path, "keep")?;
        assert!(
            publish(&site).is_err_and(|error| error.contains("expected publication directory"))
        );
        assert_eq!(fs::read_to_string(&path)?, "keep");
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn publishing_a_validated_snapshot_succeeds_when_backup_cleanup_fails()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::workspace::TempDir::new()?;
    crate::authoring::init(&dir.path)?;
    let site = validate(&dir.path)?;
    publish(&site)?;
    let old = dir.path.join("public/old");
    fs::create_dir(&old)?;
    fs::write(old.join("file"), "old")?;
    fs::set_permissions(&old, fs::Permissions::from_mode(0o000))?;
    publish(&site)?;
    let backup = dir.path.join(".torchietto-previous/old");
    if backup.exists() {
        fs::set_permissions(&backup, fs::Permissions::from_mode(0o700))?;
    }
    assert!(dir.path.join("public/index.html").is_file());
    Ok(())
}

#[test]
fn staging_recovers_leftover_files_and_cleans_up_failed_activation()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = crate::workspace::TempDir::new()?;
    crate::authoring::init(&dir.path)?;
    let site = validate(&dir.path)?;
    publish(&site)?;
    for name in [".torchietto-previous", ".torchietto-stage"] {
        fs::create_dir(dir.path.join(name))?;
    }
    assert!(stage_publication(&site, |_, _, _| Err("interrupted".into())).is_err());
    assert!(dir.path.join("public/index.html").exists());
    assert!(!dir.path.join(".torchietto-stage").exists());
    for (date, label) in [("2026-03-01", "March 1, 2026"), ("2026-03", ""), ("", "")] {
        assert_eq!(date_label(date), label);
    }
    Ok(())
}

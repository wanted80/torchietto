#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
use crate::workspace::TempDir;
#[test]
fn temp_file_retries_collisions_and_leaves_existing_files_intact() -> io::Result<()> {
    let dir = TempDir::new()?;
    let occupied = dir.path.join("torchietto-preview-first");
    std::fs::write(&occupied, "keep")?;
    let mut names = ["first", "second"].into_iter();
    let (_file, id) = private_file_in(&dir.path, &mut || {
        names.next().expect("valid test fixture").into()
    })?;
    assert_eq!(id, "second");
    assert_eq!(std::fs::read_to_string(&occupied)?, "keep");
    assert!(private_file_in(&occupied, &mut || "id".into()).is_err());
    Ok(())
}
#[test]
fn failed_snapshot_writes_report_the_file_and_skip_activation() -> io::Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path.join("data");
    File::create(&path)?;
    let sources = BTreeMap::from([("page.html".into(), Blob::Bytes(b"<body>Hello".to_vec()))]);
    let failure = Snapshot::from_files(
        String::new(),
        sources,
        Ok((File::open(&path)?, "id".into())),
    );
    assert!(
        failure
            .err()
            .expect("valid test fixture")
            .message()
            .contains("preview snapshot page.html")
    );
    assert!(
        Snapshot::from_files(
            String::new(),
            BTreeMap::new(),
            Err(io::Error::other("no storage"))
        )
        .err()
        .expect("valid test fixture")
        .message()
        .contains("no storage")
    );
    let snap = Snapshot::from_files(String::new(), BTreeMap::new(), private_file())
        .expect("valid test fixture");
    let _ = std::panic::catch_unwind(|| {
        let _guard = snap.data.lock().expect("valid test fixture");
        panic!("interrupted read");
    });
    assert!(
        snap.send(0..1, &mut Vec::new())
            .expect_err("fixture must be rejected")
            .to_string()
            .contains("poisoned")
    );
    Ok(())
}

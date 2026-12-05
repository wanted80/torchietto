use super::*;
use crate::workspace::TempDir;

#[test]
fn bounded_reads_and_failed_writes_keep_files_consistent()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let root = &dir.path;
    let file = root.join("document");
    assert!(path(root, "../document").is_err());
    exclusive(root, "document", b"first")?;
    assert!(path(root, "document/nested").is_err());
    assert!(exclusive(root, "document", b"second").is_err());
    assert!(read(&file, 4).is_err());
    assert!(read_bounded(&file, &b"growing"[..], 6).is_err());
    assert_eq!(
        read_bounded(&file, &b"growing"[..], usize::MAX)?,
        b"growing"
    );
    assert!(
        create_with(root, "partial", |f| {
            f.write_all(b"partial")?;
            Err(io::Error::other("write interrupted"))
        })
        .is_err()
    );
    assert!(!root.join("partial").exists());
    assert_eq!(read(&file, 5)?, b"first");
    assert!(scan_tree(root, 0).is_err());
    fs::create_dir_all(root.join("nested/".repeat(17)))?;
    assert!(walk(root).is_err_and(|error| error.contains("excessive directory nesting")));
    Ok(())
}

#[cfg(unix)]
#[test]
fn directories_reject_symlinks_and_non_utf8_names()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    use std::{
        ffi::OsStr,
        os::unix::{ffi::OsStrExt, fs::symlink},
    };
    let dir = TempDir::new()?;
    let root = &dir.path;
    symlink("missing", root.join("link"))?;
    assert!(path(root, "link").is_err_and(|error| error.contains("symbolic links")));
    assert!(entries(root).is_err_and(|error| error.contains("regular file")));
    fs::remove_file(root.join("link"))?;
    fs::write(root.join(OsStr::from_bytes(b"bad\xff")), b"")?;
    assert!(entries(root).is_err_and(|error| error.contains("non-UTF-8")));
    Ok(())
}

#[test]
fn retrying_an_interrupted_creation_keeps_only_the_finished_file()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    for interrupted in [true, false] {
        let result = create_with(&dir.path, "sub/file", |f| {
            f.write_all(b"first")?;
            if interrupted {
                Err(io::Error::other("interrupted"))
            } else {
                f.write_all(b" second")
            }
        });
        assert_eq!(result.is_err(), interrupted);
        assert_eq!(dir.path.join("sub/file").exists(), !interrupted);
    }
    assert_eq!(fs::read(dir.path.join("sub/file"))?, b"first second");
    Ok(())
}

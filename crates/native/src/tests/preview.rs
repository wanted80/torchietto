#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
use std::fs;
use std::mem::DropGuard;

#[test]
fn watcher_ignores_tooling_and_tracks_optional_inputs() -> Result<()> {
    let root = std::env::temp_dir().join(format!("torchietto-watch-inputs-{}", std::process::id()));
    at(&root, fs::create_dir(&root))?;
    let _cleanup = DropGuard::new(&root, |p| {
        let _ = fs::remove_dir_all(p);
    });
    crate::authoring::init(&root)?;
    let original = stamp(&root)?;
    let misplaced = root.join("content/posts");
    at(&misplaced, fs::create_dir(&misplaced))?;
    assert!(stamp(&root).is_err_and(|e| e.message().contains("content/posts")));
    at(&misplaced, fs::remove_dir(&misplaced))?;
    assert_eq!(stamp(&root)?, original);
    let bin = root.join("site/node_modules/.bin");
    at(&bin, fs::create_dir_all(&bin))?;
    #[cfg(unix)]
    at(
        &bin,
        std::os::unix::fs::symlink("../../site.css", bin.join("tool")),
    )?;
    assert_eq!(stamp(&root)?, original);
    let script = root.join("site/site.js");
    at(&script, fs::write(&script, "export {};"))?;
    assert_ne!(stamp(&root)?, original);
    at(&script, fs::remove_file(&script))?;
    assert_eq!(stamp(&root)?, original);
    Ok(())
}

#[test]
fn watcher_detects_edits_across_individually_valid_asset_trees() -> Result<()> {
    let root = std::env::temp_dir().join(format!("torchietto-watch-{}", std::process::id()));
    at(&root, fs::create_dir(&root))?;
    let _cleanup = DropGuard::new(&root, |p| {
        let _ = fs::remove_dir_all(p);
    });
    crate::authoring::init(&root)?;
    for dir in ["site/assets", "site/theme/assets"] {
        let dir = root.join(dir);
        at(&dir, fs::create_dir_all(&dir))?;
        for i in 0..3001 {
            let file = dir.join(format!("asset-{i}"));
            at(&file, fs::write(&file, []))?;
        }
    }
    let initial = stamp(&root)?;
    let file = root.join("site/assets/asset-3000");
    at(&file, fs::write(&file, "edited"))?;
    assert_ne!(stamp(&root)?, initial);
    Ok(())
}

pub(super) fn fixture() -> Arc<Preview> {
    let dir = crate::workspace::TempDir::new().expect("valid test fixture");
    crate::authoring::init(&dir.path).expect("valid test fixture");
    let site = Snapshot::freeze(validate_site(&dir.path).expect("valid test fixture"))
        .expect("valid test fixture");
    Arc::new(Preview {
        state: Mutex::new(State {
            site: Arc::new(site),
            revision: 1,
            error: None,
        }),
        changed: Condvar::new(),
        connections: AtomicUsize::new(0),
        event_streams: AtomicUsize::new(0),
    })
}
pub(super) fn sockets() -> io::Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let client = TcpStream::connect(listener.local_addr()?)?;
    client.set_read_timeout(Some(Duration::from_secs(2)))?;
    Ok((client, listener.accept()?.0))
}
#[test]
fn watcher_retries_interleaved_edits_and_suppresses_duplicate_errors() {
    let preview = fixture();
    let mut watch = Watcher {
        observed: Ok(1),
        pending: false,
    };
    let failed = || Err("incomplete document".into());
    assert!(!watch.settled(Ok(1)));
    assert!(!watch.settled(Ok(2)));
    assert!(watch.settled(Ok(2)));
    watch.complete(&preview, Ok(3), failed());
    assert_eq!(preview.state.lock().expect("preview state").revision, 1);
    assert!(watch.settled(Ok(3)));
    watch.complete(&preview, Ok(3), failed());
    assert_eq!(preview.state.lock().expect("preview state").revision, 2);
    assert!(!watch.settled(Ok(4)));
    assert!(watch.settled(Ok(4)));
    watch.complete(&preview, Ok(4), failed());
    assert_eq!(preview.state.lock().expect("preview state").revision, 2);
    let dir = crate::workspace::TempDir::new().expect("temporary authoring site");
    crate::authoring::init(&dir.path).expect("initialize site");
    watch.complete(
        &preview,
        Ok(4),
        validate_site(&dir.path).and_then(Snapshot::freeze),
    );
    assert!(preview.state.lock().expect("preview state").error.is_none());
}
#[test]
fn connection_limits_and_start_failures_release_slots() -> io::Result<()> {
    use std::io::Read;
    let preview = fixture();
    let (mut client, server) = sockets()?;
    preview
        .connections
        .store(MAX_CONNECTIONS, Ordering::Relaxed);
    accept_connections(&mut [Ok(server)].into_iter(), &preview, &mut |_, _| {
        panic!("over capacity")
    })
    .expect("valid test fixture");
    let mut reply = String::new();
    client.read_to_string(&mut reply)?;
    assert!(reply.contains("503 Service Unavailable"));
    preview.connections.store(0, Ordering::Relaxed);
    let (_client, server) = sockets()?;
    accept_connections(&mut [Ok(server)].into_iter(), &preview, &mut |_, _| {
        spawn_result::<()>("http", Err(io::Error::other("no threads")))
    })
    .expect("valid test fixture");
    assert_eq!(preview.connections.load(Ordering::Relaxed), 0);
    assert!(
        accept_connections(
            &mut [Err(io::Error::other("closed"))].into_iter(),
            &preview,
            &mut |_, _| panic!()
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn unavailable_listen_address_is_reported() -> io::Result<()> {
    let occupied = TcpListener::bind("127.0.0.1:0")?;
    let port = occupied.local_addr()?.port();
    assert!(
        run(Path::new("."), "127.0.0.1", port)
            .is_err_and(|e| e.message().contains(&format!("127.0.0.1:{port}")))
    );
    Ok(())
}

#[test]
fn finished_request_releases_its_connection_reservation() -> io::Result<()> {
    let preview = fixture();
    let (_client, server) = sockets()?;
    accept_connections(&mut [Ok(server)].into_iter(), &preview, &mut |_, slot| {
        assert_eq!(slot.0.connections.load(Ordering::Relaxed), 1);
        Ok(())
    })
    .expect("accept incoming request");
    assert_eq!(preview.connections.load(Ordering::Relaxed), 0);
    Ok(())
}

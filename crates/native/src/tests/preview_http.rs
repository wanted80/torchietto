#![allow(
    clippy::expect_used,
    reason = "Test fixtures and simulated failures have explicit expected outcomes."
)]
use super::*;
use crate::preview::tests::{fixture, sockets};
use std::net::Shutdown;
#[test]
fn serves_control_files_missing_pages_and_protocol_errors() -> io::Result<()> {
    let preview = fixture();
    for (request, status, content) in [
        ("GET / HTTP/1.1\r\n", "400 Bad Request", ""),
        (
            "POST / HTTP/1.1\r\n\r\n",
            "405 Method Not Allowed",
            "Allow: GET, HEAD",
        ),
        (
            "HEAD /.torchietto-events HTTP/1.1\r\n\r\n",
            "200 OK",
            "text/event-stream",
        ),
        (
            "GET /.torchietto-preview.js HTTP/1.1\r\n\r\n",
            "200 OK",
            "text/javascript",
        ),
        (
            "GET /.torchietto-preview.css HTTP/1.1\r\n\r\n",
            "200 OK",
            "text/css",
        ),
        (
            "HEAD /.torchietto-preview.js HTTP/1.1\r\n\r\n",
            "200 OK",
            "text/javascript",
        ),
        (
            "GET /missing HTTP/1.1\r\n\r\n",
            "404 Not Found",
            "Page not found",
        ),
    ] {
        let (mut client, server) = sockets()?;
        client.write_all(request.as_bytes())?;
        client.shutdown(Shutdown::Write)?;
        serve(server, &preview)?;
        let mut reply = String::new();
        client.read_to_string(&mut reply)?;
        assert!(
            reply.contains(status) && reply.contains(content),
            "{request}: {reply}"
        );
        if request.starts_with("HEAD") {
            assert!(reply.ends_with("\r\n\r\n"));
        }
    }
    Ok(())
}
#[test]
fn serves_supported_media_types() {
    for (ext, kind) in [
        ("css", "text/css"),
        ("json", "application/json"),
        ("map", "application/json"),
        ("wasm", "application/wasm"),
        ("avif", "image/avif"),
        ("gif", "image/gif"),
        ("woff", "font/woff"),
        ("svg", "image/svg+xml"),
        ("SVG", "image/svg+xml"),
        ("png", "image/png"),
        ("jpg", "image/jpeg"),
        ("webp", "image/webp"),
        ("woff2", "font/woff2"),
        ("bin", "application/octet-stream"),
    ] {
        assert_eq!(mime(&format!("asset.{ext}")), kind);
    }
}
#[test]
fn event_streams_send_heartbeats_and_enforce_capacity() -> io::Result<()> {
    let preview = fixture();
    let (mut client, server) = sockets()?;
    preview
        .event_streams
        .store(MAX_EVENT_STREAMS, Ordering::Relaxed);
    events(server, &preview, Duration::ZERO)?;
    let mut reply = String::new();
    client.read_to_string(&mut reply)?;
    assert!(reply.contains("503 Service Unavailable"));
    preview.event_streams.store(0, Ordering::Relaxed);
    let (client, server) = sockets()?;
    std::thread::scope(|scope| -> io::Result<()> {
        let worker = scope.spawn(|| events(server, &preview, Duration::from_millis(5)));
        let mut reader = BufReader::new(client);
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line)? > 0);
            if line == ": heartbeat\n" {
                break;
            }
        }
        reader.get_ref().shutdown(Shutdown::Both)?;
        drop(reader);
        assert!(worker.join().expect("valid test fixture").is_err());
        Ok(())
    })?;
    assert_eq!(preview.event_streams.load(Ordering::Relaxed), 0);
    Ok(())
}

#[test]
fn missing_fallback_page_is_reported_as_a_snapshot_error() -> io::Result<()> {
    let temp = crate::workspace::TempDir::new()?;
    let preview = fixture();
    preview.state.lock().expect("valid test fixture").site = Arc::new(
        crate::preview::snapshot::Snapshot::from_files(
            String::new(),
            Default::default(),
            Ok((
                std::fs::File::create(temp.path.join("empty"))?,
                "empty".into(),
            )),
        )
        .expect("valid test fixture"),
    );
    let (mut client, server) = sockets()?;
    client.write_all(b"GET /absent HTTP/1.1\r\n\r\n")?;
    assert!(
        serve(server, &preview)
            .expect_err("fixture must be rejected")
            .to_string()
            .contains("missing 404")
    );
    Ok(())
}

#[test]
fn static_routes_and_methods_select_the_correct_response_body() -> io::Result<()> {
    let preview = fixture();
    for (method, path, expected) in [
        ("HEAD", "/", ""),
        ("GET", "/", "<html"),
        ("GET", "/.torchietto-version", ""),
        ("GET", "/favicon.ico", ""),
    ] {
        let (mut client, server) = sockets()?;
        write!(
            client,
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\n\r\n"
        )?;
        serve(server, &preview)?;
        let mut bytes = Vec::new();
        client.read_to_end(&mut bytes)?;
        let reply = String::from_utf8_lossy(&bytes);
        assert!(reply.starts_with("HTTP/1.1 200"));
        assert!(reply.contains(expected));
    }
    for (file, ty) in [
        ("index.html", "text/html; charset=utf-8"),
        ("script.js", "text/javascript"),
        ("favicon.ico", "image/x-icon"),
        ("robots.txt", "text/plain; charset=utf-8"),
    ] {
        assert_eq!(mime(file), ty);
    }
    preview
        .event_streams
        .store(MAX_EVENT_STREAMS, Ordering::Relaxed);
    let (mut client, server) = sockets()?;
    client.write_all(b"GET /.torchietto-events HTTP/1.1\r\n\r\n")?;
    serve(server, &preview)?;
    let mut reply = String::new();
    client.read_to_string(&mut reply)?;
    assert!(reply.contains("503 Service Unavailable"));
    Ok(())
}

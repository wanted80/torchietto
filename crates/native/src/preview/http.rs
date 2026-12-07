use super::{MAX_EVENT_STREAMS, Preview};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    mem::DropGuard,
    net::TcpStream,
    path::Path,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use torchietto_model::safe_file;

fn headers(stream: &mut TcpStream, status: &str, mime: &str, length: u64) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: {mime}\r\nContent-Length: {length}\r\n\r\n"
    )
}

pub(super) fn busy(stream: &mut TcpStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
}

fn events(mut stream: TcpStream, preview: &Preview, heartbeat: Duration) -> io::Result<()> {
    let count = preview.event_streams.fetch_add(1, Ordering::Relaxed);
    let _slot = DropGuard::new(&preview.event_streams, |n| {
        n.fetch_sub(1, Ordering::Relaxed);
    });
    if count >= MAX_EVENT_STREAMS {
        busy(&mut stream);
        return Ok(());
    }
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\nConnection: close\r\n\r\nretry: 1000\n\n")?;
    let mut revision = 0;
    loop {
        let message = {
            let state = preview.state.lock().map_err(super::lock_error)?;
            let (state, _) = preview
                .changed
                .wait_timeout_while(state, heartbeat, |s| s.revision == revision)
                .map_err(super::lock_error)?;
            if revision == state.revision {
                None
            } else {
                revision = state.revision;
                Some(state.message())
            }
        };
        if let Some(message) = message {
            write!(stream, "data: {message}\n\n")?;
        } else {
            stream.write_all(b": heartbeat\n\n")?;
        }
        stream.flush()?;
    }
}

fn mime(name: &str) -> &'static str {
    match Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" | "map" => "application/json",
        "wasm" => "application/wasm",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "woff" => "font/woff",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub(super) fn serve(mut stream: TcpStream, preview: &Preview) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new((&stream).take(8192));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut header = Vec::new();
    loop {
        header.clear();
        if reader.read_until(b'\n', &mut header)? == 0 {
            return headers(&mut stream, "400 Bad Request", "text/plain", 0);
        }
        if header == b"\r\n" || header == b"\n" {
            break;
        }
    }
    let mut fields = request.split_whitespace();
    let method = fields.next().unwrap_or("");
    let uri = fields
        .next()
        .and_then(|s| s.split('?').next())
        .unwrap_or("");
    if !matches!(method, "GET" | "HEAD") {
        return stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nAllow: GET, HEAD\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    }
    if uri == "/.torchietto-events" {
        return if method == "HEAD" {
            headers(&mut stream, "200 OK", "text/event-stream", 0)
        } else {
            events(stream, preview, Duration::from_secs(10))
        };
    }

    let site = Arc::clone(&preview.state.lock().map_err(super::lock_error)?.site);
    let logical = site.logical_path(uri);
    let control: Option<(&str, &[u8])> = match logical.as_deref() {
        Some("/.torchietto-version") => Some(("text/plain", site.id.as_bytes())),
        _ if uri == "/.torchietto-preview.js"
            || logical.as_deref() == Some("/.torchietto-preview.js") =>
        {
            Some(("text/javascript", include_bytes!("../preview.js")))
        }
        _ if uri == "/.torchietto-preview.css" => {
            Some(("text/css", include_bytes!("../preview.css")))
        }
        _ => None,
    };
    if let Some((mime, bytes)) = control {
        headers(&mut stream, "200 OK", mime, bytes.len() as u64)?;
        if method == "GET" {
            stream.write_all(bytes)?;
        }
        return Ok(());
    }

    let mut name = logical
        .as_deref()
        .unwrap_or("")
        .trim_start_matches('/')
        .to_owned();
    if name.is_empty() || name.ends_with('/') {
        name.push_str("index.html");
    }
    let (status, range) = if logical.is_some()
        && safe_file(&name)
        && let Some(range) = site.range(&name)
    {
        ("200 OK", range)
    } else {
        name = "404.html".into();
        (
            "404 Not Found",
            site.range(&name)
                .ok_or_else(|| io::Error::other("missing 404 page"))?,
        )
    };
    headers(&mut stream, status, mime(&name), range.end - range.start)?;
    if method == "GET" {
        site.send(range, &mut stream)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/preview_http.rs"]
mod tests;

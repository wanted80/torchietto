use super::support::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    mem::DropGuard,
    net::{SocketAddr, TcpStream},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use torchietto_model::json::{self, Json};

const TIMEOUT: Duration = Duration::from_secs(10);

fn request(addr: SocketAddr, method: &str, path: &str) -> (String, BufReader<TcpStream>) {
    let mut stream =
        TcpStream::connect_timeout(&addr, TIMEOUT).expect("connect to the local preview");
    stream
        .set_read_timeout(Some(TIMEOUT))
        .expect("configure preview response timeout");
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .expect("send preview request");
    let mut reader = BufReader::new(stream);
    let mut headers = String::new();
    loop {
        let start = headers.len();
        assert_ne!(
            reader
                .read_line(&mut headers)
                .expect("read preview response headers"),
            0,
            "incomplete headers: {headers}"
        );
        if &headers[start..] == "\r\n" {
            break;
        }
    }
    assert!(
        headers.starts_with("HTTP/1.1 200 "),
        "{method} {path}: {headers}"
    );
    (headers, reader)
}

fn body(mut reader: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .expect("read preview response body");
    bytes
}

fn next_event(stream: &mut impl BufRead) -> Json {
    for line in stream.lines() {
        let line = line.expect("read preview event line");
        if let Some(data) = line.strip_prefix("data: ") {
            return json::parse(data).expect("valid preview event JSON");
        }
    }
    panic!("preview event stream closed");
}

#[test]
fn private_preview_serves_the_last_valid_snapshot_and_recovers() {
    let site = Site::journal();
    let source = "site/assets/tide-readings.txt";
    let asset = "/notes/assets/site/tide-readings.txt";
    let original = "morning tide\n".repeat(8192);
    site.write(source, &original);
    let before = snapshot(site.root());
    let mut command = Command::new(BIN);
    // The test terminates a long-lived server. Persist its counters while it runs.
    if let Some(profile) = std::env::var_os("TORCHIETTO_PREVIEW_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let child = command
        .current_dir(site.root())
        .args(["preview", "--port=0"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("start preview");
    let mut server = DropGuard::new(child, |mut child| {
        let _ = child.kill();
        let _ = child.wait();
    });
    let stdout = server.stdout.take().expect("piped preview stdout");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut lines = BufReader::new(stdout).lines();
        let _ = sender.send(lines.next().transpose());
        // Keep the pipe open for rebuild messages.
        for line in lines {
            if line.is_err() {
                break;
            }
        }
    });
    let line = receiver
        .recv_timeout(TIMEOUT)
        .expect("preview startup within timeout")
        .expect("read preview startup line")
        .expect("preview startup URL");
    let addr: SocketAddr = line
        .strip_prefix("Preview at http://")
        .expect("HTTP preview origin")
        .strip_suffix("/notes/")
        .expect("configured preview subpath")
        .parse()
        .expect("socket address with assigned port");
    let get = |path| body(request(addr, "GET", path).1);
    let get_text = |path| String::from_utf8(get(path)).expect("UTF-8 preview response");
    let (headers, icon) = request(addr, "GET", "/notes/favicon.ico");
    assert!(headers.contains("Content-Type: image/x-icon\r\n"));
    let bundled_icon = include_bytes!("../../crates/native/resources/theme/favicon.ico");
    assert_eq!(body(icon), bundled_icon.as_slice());
    let (headers, mut stream) = request(addr, "GET", "/.torchietto-events");
    assert!(headers.contains("Content-Type: text/event-stream\r\n"));
    let initial = next_event(&mut stream);
    assert_eq!(field(&initial, &["error"]), &Json::Null);
    assert_eq!(text(&initial, &["base"]), "/notes");
    assert_eq!(
        get_text("/notes/.torchietto-version"),
        text(&initial, &["version"])
    );
    assert!(get_text("/notes/articles/").contains("Tides &lt;today&gt;"));
    assert_eq!(snapshot(site.root()), before);
    let public = site.root().join("public");
    assert!(!public.exists());
    assert_eq!(get(asset), original.as_bytes());

    let card = format!("site/theme/{CARD}");
    site.write(&card, "{{bad_field}}");
    site.write(source, "evening tide");
    let failed = next_event(&mut stream);
    assert_eq!(field(&failed, &["version"]), field(&initial, &["version"]));
    assert!(text(&failed, &["error"]).contains("article-card.html:1"));
    assert!(get_text("/notes/articles/").contains("Tides &lt;today&gt;"));
    assert_eq!(get(asset), original.as_bytes());
    assert_eq!(
        next_event(&mut request(addr, "GET", "/.torchietto-events").1),
        failed
    );
    site.write(&card, "{{! scope item}}<li>Updated card {{title}}</li>");
    let recovered = next_event(&mut stream);
    assert_ne!(
        field(&recovered, &["version"]),
        field(&initial, &["version"])
    );
    assert_eq!(field(&recovered, &["error"]), &Json::Null);
    assert!(get_text("/notes/articles/").contains("Updated card"));
    assert_eq!(get(asset), b"evening tide");

    site.write("site/src/main.mjs", "export const greeting = 'hello';");
    next_event(&mut stream);
    let html = get_text("/notes/");
    let module = html
        .split_once("<script type=\"module\" src=\"")
        .expect("module script in preview HTML")
        .1
        .split('"')
        .next()
        .expect("module URL");
    let (headers, head) = request(addr, "HEAD", module);
    assert!(headers.contains("Content-Type: text/javascript\r\n"));
    assert!(headers.contains(&format!("Content-Length: {}\r\n", get(module).len())));
    assert!(body(head).is_empty());
    assert!(!public.exists());
    site.cli(&["build"]);
    let published = snapshot(&public);
    assert!(
        !site
            .read("public/index.html")
            .contains(".torchietto-preview")
    );
    site.write_body("content/pages/about/page.md", "# Updated page");
    next_event(&mut stream);
    assert!(get_text("/notes/about/").contains("Updated page"));
    assert_eq!(snapshot(&public), published);
}

use super::support::*;

#[test]
fn native_asset_build_tracks_dependencies_and_preserves_a_valid_build() {
    let site = Site::journal();
    let main = "site/src/main.css";
    let card = "site/src/styles/card.css";
    site.write(main, "@import \"./styles/card.css\";\nmain { color: red; }");
    site.write(card, r#"@import url(nested/print.css); .card { background: URL("../media/caf%C3%A9%20mark.svg?v=2#logo"); }"#);
    site.write(
        "site/src/styles/nested/print.css",
        r#"/* @import "absent.css"; */ @media print {p::before {content: "url(missing)";}}"#,
    );
    site.write("site/src/media/café mark.svg", "<svg/>");
    site.write("site/src/main.mjs", "import './lib/ready.mjs';");
    site.write("site/src/lib/ready.mjs", "export const ready = true;");
    site.write(
        "site/theme/templates/pages.html",
        r#"<img src="{{asset "src/media/café mark.svg"}}">"#,
    );
    let public = site.root().join("public");
    let before = snapshot(site.root());
    let urls = || site.cli(&["inspect", "assets", "--effective"]);
    let first = urls();
    site.cli(&["validate"]);
    assert_eq!(snapshot(site.root()), before);
    site.cli(&["build"]);

    let css_url = text(&first, &["urls", "src/main.css"]);
    let digest = css_url
        .strip_prefix("/notes/assets/build/")
        .expect("compiled asset under the deployment path")
        .strip_suffix("/main.css")
        .expect("fingerprinted CSS entry");
    assert_fingerprint(digest);
    let read_asset = |url: &str| {
        site.read(&format!(
            "public/{}",
            url.strip_prefix("/notes/")
                .expect("asset under the deployment path")
        ))
    };
    let css = read_asset(css_url);
    assert!(!css.contains("nested/print.css"));
    assert!(css.contains("content: \"url(missing)\""));
    assert!(css.contains(r#"url("media/caf%C3%A9%20mark.svg?v=2#logo")"#));
    let module = text(&first, &["urls", "src/main.mjs"]);
    assert!(
        site.read("public/index.html")
            .contains(&format!("<script type=\"module\" src=\"{module}\">"))
    );
    let media = text(&first, &["urls", "src/media/café mark.svg"]);
    assert!(
        site.read("public/pages/index.html")
            .contains(&format!("src=\"{media}\""))
    );
    let built = snapshot(&public);
    site.cli(&["build"]);
    assert_eq!(snapshot(&public), built);

    for (reference, message) in [
        (
            "../missing.svg",
            "site/src/styles/card.css:2: missing asset",
        ),
        ("../../secret.txt", "escapes site/src"),
    ] {
        site.write(
            card,
            format!("/* card */\n.a {{ background: url({reference}); }}"),
        );
        assert!(site.error(&["build"]).contains(message));
        assert_eq!(snapshot(&public), built);
    }
    site.write(card, "@import \"../main.css\";");
    assert!(site.error(&["validate"]).contains("CSS import cycle"));
    site.write(card, "@media print {p { color: blue; }}");
    site.write(main, "@import \"styles/card.css\" layer(cards) print;");
    site.cli(&["build"]);
    let second = urls();
    let updated = text(&second, &["urls", "src/main.css"]);
    assert_ne!(updated, css_url);
    assert!(read_asset(updated).contains("@import \"styles/card.css\" layer(cards) print;"));
    assert!(
        !public
            .join(
                css_url
                    .strip_prefix("/notes/")
                    .expect("old asset under the deployment path")
            )
            .exists()
    );
    site.write(main, "@import \"styles/card.css\";");
    site.write(
        card,
        r#".card { background-image: image-set("../media/caf%C3%A9%20mark.svg" 1x); }"#,
    );
    site.cli(&["build"]);
    let before_edit = urls();
    assert!(
        read_asset(text(&before_edit, &["urls", "src/main.css"]))
            .contains("@import \"styles/card.css\"")
    );
    site.write("site/src/lib/ready.mjs", "export const ready = null;");
    assert_ne!(
        text(&urls(), &["urls", "src/main.mjs"]),
        text(&before_edit, &["urls", "src/main.mjs"])
    );
}

#[test]
fn invalid_author_assets_identify_the_file_and_size_limit() {
    let site = Site::journal();
    assert!(
        site.error(&["inspect", "theme", "--template=missing"])
            .contains("unknown theme file")
    );
    for (name, data, error) in [
        ("site/theme/extra.js", &b"x"[..], "expected a template"),
        (
            "site/theme/partials/invalid.html",
            &b"\xff"[..],
            "invalid.html",
        ),
        ("site/src/.hidden", &b"x"[..], "hidden files"),
    ] {
        site.write(name, data);
        assert!(site.error(&["validate"]).contains(error), "{name}");
        std::fs::remove_file(site.root().join(name)).expect("valid test fixture");
    }
    for i in 0..8 {
        site.write(
            &format!("site/theme/partials/large-{i}.html"),
            vec![b'x'; 131072],
        );
    }
    assert!(site.error(&["validate"]).contains("templates exceed"));
}

#[test]
fn invalid_utf8_in_entry_assets_names_the_source() {
    let site = Site::journal();
    for (name, message) in [
        ("site/site.css", "site.css:"),
        ("site/src/main.css", "site/src/main.css:"),
    ] {
        site.write(name, [0xff]);
        assert!(site.error(&["validate"]).contains(message));
        std::fs::remove_file(site.root().join(name)).expect("remove invalid entry");
    }
}

#[test]
fn public_asset_roots_reject_working_files_before_replacing_output() {
    let site = Site::journal();
    site.cli(&["build"]);
    let public = site.root().join("public");
    let before = snapshot(&public);
    for dir in ["site/assets", "site/theme/assets", "site/src"] {
        for name in ["notes.BAK", "file.js~", "#draft#", ".private/note.txt"] {
            let path = format!("{dir}/{name}");
            site.write(&path, "work in progress");
            assert!(site.error(&["build"]).contains(&path));
            assert_eq!(snapshot(&public), before);
            std::fs::remove_file(site.root().join(path)).expect("remove fixture");
        }
    }
}

#[cfg(unix)]
#[test]
fn named_pipes_are_rejected_without_waiting_for_a_writer() -> std::io::Result<()> {
    use std::{
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    for path in ["site/config.toml", "site/site.js"] {
        let site = Site::journal();
        let file = site.root().join(path);
        if file.exists() {
            std::fs::remove_file(&file)?;
        }
        assert!(Command::new("mkfifo").arg(&file).status()?.success());
        let mut child = Command::new(BIN)
            .current_dir(site.root())
            .args(["validate", "--json"])
            .stdout(Stdio::piped())
            .spawn()?;
        let start = Instant::now();
        while child.try_wait()?.is_none() {
            if start.elapsed() > Duration::from_secs(5) {
                child.kill()?;
                child.wait()?;
                panic!("validation blocked opening {path}");
            }
            thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output()?;
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stdout).contains("expected a regular file"));
    }
    Ok(())
}

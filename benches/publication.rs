//! Measure end-to-end CLI builds on a fresh copy of the bundled demo.
#[path = "../tools/workspace.rs"]
mod workspace;
use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use workspace::{TempDir, copy_tree};

fn build(root: &Path) -> io::Result<Duration> {
    let start = Instant::now();
    run(root, &["build"])?;
    Ok(start.elapsed())
}

fn run(root: &Path, args: &[&str]) -> io::Result<()> {
    let status = Command::new(env!("CARGO_BIN_EXE_torchietto"))
        .current_dir(root)
        .args(args)
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("{args:?}: {status}")));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let mut clean = [Duration::ZERO; 7];
    let mut edited = clean;
    for (first, second) in clean.iter_mut().zip(&mut edited) {
        let site = TempDir::new()?;
        for dir in ["site", "content"] {
            copy_tree(&demo.join(dir), &site.path.join(dir))?;
        }
        *first = build(&site.path)?;
        let card = "partials/article-card.html";
        run(&site.path, &["theme", "export", card])?;
        let path = site.path.join("site/theme").join(card);
        let source = fs::read_to_string(&path)?;
        assert!(source.contains("<article>"));
        fs::write(
            path,
            source.replace("<article>", "<article class=\"bench-card\">"),
        )?;
        *second = build(&site.path)?;
    }
    clean.sort();
    edited.sort();
    println!(
        r#"{{"clean_build_ms":{:.3},"theme_edit_rebuild_ms":{:.3}}}"#,
        clean[3].as_secs_f64() * 1000.0,
        edited[3].as_secs_f64() * 1000.0
    );
    Ok(())
}

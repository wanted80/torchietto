//! Measure end-to-end CLI builds for the demo and a full-size generated catalog.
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

/// Measure the process separately from fixture creation. Linux exposes a
/// per-process high water mark until the child exits.
fn large_build(root: &Path) -> io::Result<(Duration, Option<u64>)> {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_torchietto"))
        .current_dir(root)
        .arg("build")
        .stdout(Stdio::null())
        .spawn()?;
    let status_path = format!("/proc/{}/status", child.id());
    let mut peak = None;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cfg!(target_os = "linux")
            && let Ok(stats) = fs::read_to_string(&status_path)
        {
            let high = stats.lines().find_map(|line| {
                line.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            });
            peak = peak.max(high);
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    if !status.success() {
        return Err(io::Error::other(format!("large build: {status}")));
    }
    Ok((start.elapsed(), peak))
}

fn large_catalog() -> io::Result<TempDir> {
    let site = TempDir::new()?;
    run(&site.path, &["init"])?;
    for index in 0..50 {
        let dir = site.path.join(format!("content/pages/page-{index}"));
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("page.md"),
            format!("# Page {index}\n\nRead the [archive](/articles/).\n"),
        )?;
    }
    let body = "A *coastal **observation*** with [notes](/page-0/) and a reading from the pier. "
        .repeat(24);
    for index in 0..1000 {
        let dir = site.path.join(format!(
            "content/articles/2026/01/{:02}/entry-{index}",
            index % 28 + 1
        ));
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("article.md"),
            format!(
                "+++\ntags = ['Harbour {}', 'Tides {}']\n+++\n# Entry {index}\n\n## Measurements\n\n{body}\n",
                index % 20,
                index % 13
            ),
        )?;
    }
    Ok(site)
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
    let mut full = [Duration::ZERO; 3];
    let mut peak = None;
    for elapsed in &mut full {
        let site = large_catalog()?;
        let (duration, high) = large_build(&site.path)?;
        *elapsed = duration;
        peak = peak.max(high);
    }
    full.sort();
    let peak = peak.map_or_else(|| "null".to_owned(), |kib| kib.to_string());
    println!(
        r#"{{"clean_build_ms":{:.3},"theme_edit_rebuild_ms":{:.3},"large_catalog_ms":{:.3},"large_peak_rss_kib":{peak}}}"#,
        clean[3].as_secs_f64() * 1000.0,
        edited[3].as_secs_f64() * 1000.0,
        full[1].as_secs_f64() * 1000.0
    );
    Ok(())
}

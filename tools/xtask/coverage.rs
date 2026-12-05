use super::{Result, output, workspace::TempDir};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use torchietto_model::json::{self, Json};

pub(crate) fn run(root: &Path) -> Result<()> {
    let rustc = env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
    let sysroot = output(Command::new(&rustc).args(["--print", "sysroot"]))?;
    let version = output(Command::new(rustc).arg("-vV"))?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("missing rustc host")?;
    let llvm = Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host)
        .join("bin");
    let scratch = TempDir::new()?;
    let profiles = scratch.path.join("profiles");
    fs::create_dir(&profiles)?;
    let target = root.join("target/coverage");
    let cargo = || {
        let mut cmd = Command::new(env!("CARGO"));
        cmd.current_dir(root)
            .args([
                "test",
                "--workspace",
                "--locked",
                "--offline",
                "--all-features",
                "--tests",
            ])
            .env("CARGO_TARGET_DIR", &target)
            .env(
                "RUSTFLAGS",
                "-C instrument-coverage -C llvm-args=-runtime-counter-relocation",
            )
            .env("LLVM_PROFILE_FILE", profiles.join("%p-%m.profraw"))
            .env(
                "TORCHIETTO_PREVIEW_PROFILE_FILE",
                profiles.join("preview-%p-%m%c.profraw"),
            );
        cmd
    };

    let artifacts = output(cargo().args(["--no-run", "--message-format=json"]))?;
    let mut objects = BTreeSet::new();
    for line in artifacts.lines() {
        let message = json::parse(line)?;
        if message.get("reason")?.text()? == "compiler-artifact"
            && let Json::Text(file) = message.get("executable")?
        {
            objects.insert(PathBuf::from(file));
        }
    }
    if objects.is_empty() {
        return Err("Cargo reported no coverage executables".into());
    }
    let status = cargo().status()?;
    if !status.success() {
        return Err(format!("instrumented tests failed: {status}").into());
    }
    let merged = scratch.path.join("merged.profdata");
    output(
        Command::new(llvm.join("llvm-profdata"))
            .args(["merge", "-sparse"])
            .arg(&profiles)
            .arg("-o")
            .arg(&merged),
    )?;
    let cov = |action, profile: &Path| {
        let mut cmd = Command::new(llvm.join("llvm-cov"));
        cmd.arg(action);
        for object in &objects {
            cmd.arg("-object").arg(object);
        }
        cmd.arg("-instr-profile").arg(profile).args([
            "-ignore-filename-regex",
            "(^|/)(tests|benches|tools|target|vendor)/|/rustc/|/cargo/registry/",
        ]);
        cmd
    };
    fs::write(target.join("lines.txt"), output(&mut cov("show", &merged))?)?;
    fs::write(
        target.join("coverage.lcov"),
        output(cov("export", &merged).arg("-format=lcov"))?,
    )?;
    let report = output(&mut cov("report", &merged))?;
    print!("{report}");
    fs::write(target.join("report.txt"), &report)?;
    // Unit tests can hit these modules even if the killed preview subprocess
    // loses all its counters. Check that child's own profiles independently.
    let preview_profile = scratch.path.join("preview.profdata");
    let mut merge = Command::new(llvm.join("llvm-profdata"));
    merge.args(["merge", "-sparse", "-o"]).arg(&preview_profile);
    let mut recorded = false;
    for entry in fs::read_dir(&profiles)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with("preview-")
            && entry.metadata()?.len() > 0
        {
            recorded = true;
            merge.arg(entry.path());
        }
    }
    if !recorded {
        return Err("preview subprocess recorded no counters".into());
    }
    output(&mut merge)?;
    let summary = |profile: &Path| -> Result<Json> {
        Ok(json::parse(&output(
            cov("export", profile).arg("-summary-only"),
        )?)?)
    };
    let preview = summary(&preview_profile)?;
    let preview = dataset(&preview)?.get("files")?.list()?;
    for module in ["preview/http.rs", "preview/snapshot.rs"] {
        let file = preview
            .iter()
            .find(|f| {
                f.get("filename")
                    .and_then(Json::text)
                    .is_ok_and(|name| name.ends_with(module))
            })
            .ok_or_else(|| format!("missing coverage data for {module}"))?;
        if file
            .get("summary")?
            .get("lines")?
            .get("covered")?
            .natural()?
            == 0
        {
            return Err(format!("no executed lines recorded for {module}").into());
        }
    }
    let summary = summary(&merged)?;
    let app = dataset(&summary)?;
    let lines = app.get("totals")?.get("lines")?;
    let count = lines.get("count")?.natural()?;
    let covered = lines.get("covered")?.natural()?;
    if count == 0 || covered != count {
        return Err(format!("Rust line coverage requires every executable line: {covered}/{count}. See target/coverage/report.txt and lines.txt").into());
    }
    Ok(())
}
fn dataset(export: &Json) -> Result<&Json> {
    let [data] = export.get("data")?.list()? else {
        return Err("expected one LLVM coverage dataset".into());
    };
    Ok(data)
}

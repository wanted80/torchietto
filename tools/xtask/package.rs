use super::{
    Result, output,
    workspace::{TempDir, copy_tree},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use torchietto_model::json::{self, Json};

const TARGETS: [&str; 6] = [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
];

fn copy_file(source: &Path, destination: &Path) -> Result<()> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, destination)?;
    Ok(())
}

fn sha256(file: &Path) -> Result<String> {
    let digest = if cfg!(target_os = "windows") {
        output(
            Command::new("certutil.exe")
                .arg("-hashfile")
                .arg(file)
                .arg("SHA256"),
        )?
    } else if cfg!(target_os = "macos") {
        output(Command::new("shasum").args(["-a", "256"]).arg(file))?
    } else {
        output(Command::new("sha256sum").arg(file))?
    };
    digest
        .split_whitespace()
        .find(|field| field.len() == 64 && field.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| format!("no SHA-256 digest in {digest}").into())
}

fn tar() -> Command {
    // Windows ships bsdtar with ZIP support. Git Bash can put GNU tar earlier on PATH.
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("SystemRoot") {
        return Command::new(Path::new(&windows).join("System32/tar.exe"));
    }
    Command::new("tar")
}

fn smoke_test(install: &Path, binary: &str, tag: &str, runner: Option<&str>) -> Result<()> {
    let executable = install.join(binary);
    let execute = |cwd: &Path, args: &[&str]| -> Result<Json> {
        let mut command = if let Some(program) = runner {
            let mut command = Command::new(program);
            command.arg(&executable);
            command
        } else {
            Command::new(&executable)
        };
        let stdout = output(command.current_dir(cwd).args(args).arg("--json"))?;
        Ok(json::parse(&stdout)?)
    };
    let site = install.join("site-workspace");
    fs::create_dir(&site)?;
    let version = execute(&site, &["--version"])?;
    if Some(version.get("torchietto_version")?.text()?) != tag.strip_prefix('v') {
        return Err("installed version differs from release tag".into());
    }
    if execute(&site, &["inspect", "theme"])?
        .get("templates")?
        .list()?
        .is_empty()
        || execute(&site, &["init"])?
            .get("created")?
            .list()?
            .is_empty()
        || execute(&site, &["validate"])?.get("valid")? != &Json::Bool(true)
    {
        return Err("installed binary failed to inspect, initialize or validate a site".into());
    }
    execute(&site, &["build"])?;
    if !site.join("public/index.html").is_file() {
        return Err("missing generated home page".into());
    }
    let demo = install.join("demo");
    let result = execute(&demo, &["build"])?;
    if result.get("counts")?.get("articles")?.natural()? != 8 {
        return Err("incomplete demo publication".into());
    }
    for entry in fs::read_dir(demo.join("public/assets/build"))? {
        if entry?.path().join("main.css").is_file() {
            return Ok(());
        }
    }
    Err("missing compiled demo stylesheet".into())
}

pub(crate) fn run(
    root: &Path,
    target: &str,
    tag: Option<&str>,
    runner: Option<&str>,
) -> Result<()> {
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let tag = tag.filter(|tag| !tag.is_empty()).unwrap_or(&version);
    if tag != version || !TARGETS.contains(&target) {
        return Err(format!("invalid release tag or target: {tag} {target}").into());
    }
    let windows = target.ends_with("windows-msvc");
    let binary = if windows {
        "torchietto.exe"
    } else {
        "torchietto"
    };
    let metadata = output(Command::new(env!("CARGO")).current_dir(root).args([
        "metadata",
        "--locked",
        "--offline",
        "--format-version=1",
        "--no-deps",
    ]))?;
    let target_dir = PathBuf::from(json::parse(&metadata)?.get("target_directory")?.text()?);
    let release = target_dir.join(target).join("release").join(binary);
    if target.ends_with("linux-musl")
        && output(Command::new("readelf").arg("-l").arg(&release))?.contains("INTERP")
    {
        return Err("Linux release requires a static executable".into());
    }
    let scratch = TempDir::new()?;
    let stage = scratch.path.join("stage");
    copy_file(&release, &stage.join(binary))?;
    for name in [
        "LICENSE",
        "README.md",
        "logo.svg",
        "INSTALL.md",
        "CONTRIBUTING.md",
        "SECURITY.md",
        "examples/github-pages.yml",
    ] {
        copy_file(&root.join(name), &stage.join(name))?;
    }
    let native = root.join("crates/native");
    for name in [
        "resources/theme/favicon.svg",
        "resources/theme/favicon.ico",
        "licenses/xxHash.txt",
        "licenses/Unicode.txt",
    ] {
        copy_file(&native.join(name), &stage.join(name))?;
    }
    copy_file(
        &native.join("resources/theme/assets/fonts/atkinson-hyperlegible-next/OFL.txt"),
        &stage.join("licenses/Atkinson-OFL.txt"),
    )?;
    for parser_crate in [
        "toml",
        "toml_datetime",
        "toml_parser",
        "winnow",
        "serde_spanned",
    ] {
        copy_file(
            &root.join("vendor").join(parser_crate).join("LICENSE-MIT"),
            &stage.join(format!("licenses/{parser_crate}-MIT.txt")),
        )?;
    }
    for dir in ["demo/site", "demo/content"] {
        copy_tree(&root.join(dir), &stage.join(dir))?;
    }
    let extension = if windows { "zip" } else { "tar.gz" };
    let name = format!("torchietto-{tag}-{target}.{extension}");
    let archive = scratch.path.join(&name);
    let mut entries = fs::read_dir(&stage)?
        .map(|entry| entry.map(|file| file.file_name()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    output(
        tar()
            .current_dir(&stage)
            .arg(if windows { "-acf" } else { "-czf" })
            .arg(&archive)
            .args(entries),
    )?;
    let digest = sha256(&archive)?;
    let install = scratch.path.join("install");
    fs::create_dir(&install)?;
    let downloaded = install.join(&name);
    fs::copy(&archive, &downloaded)?;
    if sha256(&downloaded)? != digest {
        return Err("copied archive checksum mismatch".into());
    }
    output(tar().current_dir(&install).arg("-xf").arg(&downloaded))?;
    smoke_test(&install, binary, tag, runner)?;
    let archives = target_dir.join("archives");
    copy_file(&archive, &archives.join(&name))?;
    fs::write(
        archives.join(format!("{name}.sha256")),
        format!("{digest}  {name}\n"),
    )?;
    println!("Verified {name} {digest}");
    Ok(())
}

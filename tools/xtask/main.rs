//! Contributor commands that coordinate Cargo, LLVM and the host's release utilities.
mod coverage;
mod package;
#[path = "../workspace.rs"]
mod workspace;

use std::{env, error::Error, path::Path, process::Command};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn output(command: &mut Command) -> Result<String> {
    let result = command.output().map_err(|e| format!("{command:?}: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "{command:?}: {}\n{}{}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(result.stdout)?)
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "coverage" => coverage::run(root),
        [cmd, target, rest @ ..] if cmd == "package" => {
            let (tag, runner) = match rest {
                [] => (None, None),
                [tag] => (Some(tag.as_str()), None),
                [tag, option, runner] if option == "--runner" => {
                    (Some(tag.as_str()), Some(runner.as_str()))
                }
                _ => {
                    return Err("usage: cargo xtask package TARGET [TAG [--runner PROGRAM]]".into());
                }
            };
            package::run(root, target, tag, runner)
        }
        _ => Err("usage: cargo xtask coverage | package TARGET [TAG [--runner PROGRAM]]".into()),
    }
}

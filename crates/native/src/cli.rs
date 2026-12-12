//! Run one CLI invocation, translating usage and publishing errors into exit statuses.
mod arguments;
mod dispatch;
mod report;

use crate::{diagnostic::Diagnostic, terminal};
use report::{report, report_output_error};
use std::path::Path;

#[derive(Debug)]
struct Failure(u8, Diagnostic);
impl From<String> for Failure {
    fn from(s: String) -> Self {
        Self(1, s.into())
    }
}
impl From<Diagnostic> for Failure {
    fn from(error: Diagnostic) -> Self {
        Self(1, error)
    }
}
fn usage(s: &str) -> Failure {
    Failure(2, s.into())
}
/// Run a command with native operating-system arguments, excluding the program name.
pub fn cli_os(args: Vec<std::ffi::OsString>) -> u8 {
    let json = args.iter().any(|arg| arg == "--json");
    match args
        .into_iter()
        .map(std::ffi::OsString::into_string)
        .collect::<std::result::Result<_, _>>()
    {
        Ok(args) => cli(args),
        Err(_) => report(
            "",
            json,
            Err(usage("command arguments must be valid UTF-8")),
        ),
    }
}

/// Run a command in the current directory and return its process exit status.
pub fn cli(args: Vec<String>) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    if !json {
        match terminal::help(&args) {
            Ok(true) => return 0,
            Ok(false) => {}
            Err(error) => return report_output_error(error),
        }
    }
    let cmd = args.first().map_or("", String::as_str);
    let result =
        arguments::parse(&args, json).and_then(|command| dispatch::run(Path::new("."), command));
    report(cmd, json, result)
}

#[cfg(test)]
#[path = "tests/cli.rs"]
mod tests;

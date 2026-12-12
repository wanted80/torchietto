//! Run the Torchietto command-line publisher.
use std::process::ExitCode;
fn main() -> ExitCode {
    ExitCode::from(torchietto_native::cli_os(
        std::env::args_os().skip(1).collect(),
    ))
}

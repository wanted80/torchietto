//! Run the Torchietto command-line publisher.
use std::process::ExitCode;
fn main() -> ExitCode {
    ExitCode::from(torchietto_native::cli(std::env::args().skip(1).collect()))
}

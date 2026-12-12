//! Native authoring, validation, publication and preview.
mod asset_build;
mod assets;
mod authoring;
mod catalog;
mod cli;
mod css;
mod diagnostic;
mod fingerprint;
mod frontmatter;
mod fsutil;
mod image;
mod inspection;
pub use cli::{cli, cli_os};
mod preview;
mod publication;
mod terminal;
mod unicode_path;
pub use publication::{Publication, publish, validate};
include!(concat!(env!("OUT_DIR"), "/resources.rs"));
#[cfg(test)]
#[path = "tests/tempdir.rs"]
mod workspace;

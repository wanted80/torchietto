# Working on Torchietto

Torchietto is a native Rust publisher. Use the development container for builds, formatting, linting, and tests. The compiler version comes from `rust-toolchain.toml`. Keep that pin aligned with CI and release builds.

Read the [Rust contributor skill](.agents/skills/rust-best-practices/SKILL.md) and its relevant chapters when writing or reviewing Rust. Keep its revision in [skills-lock.json](skills-lock.json). Use the [Torchietto Rust style skill](.agents/skills/torchietto-rust-style/SKILL.md) alongside it for guidance from Google's Rust Style Guide.

The separate `torchietto-authoring` skill ships with initialized sites and explains how to write content and customize themes.

## Engine boundaries

- Keep the content model and theme renderer portable with `core` and `alloc`. Put filesystem, network, and process operations in the native layer. Keep the executable entry point small.
- Ship one executable with the toml crate as the sole direct third-party dependency for TOML site settings and front matter. Keep its locked source vendored for offline builds. Use safe Rust, validated domain types, and explicit errors. Include the input path and line in diagnostics when available.
- Escape author text at the rendering boundary. Only engine rendering operations can produce trusted HTML. Publish only validated content and preserve the last successful output if a rebuild fails.
- Develop Torchietto as a standalone publisher. Exercise rendering, validation, and agent inspection through the project’s own CLI and browser tests.

## Verification

Run the workspace checks inside the development container.

```sh
cargo fmt --all --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo build --release --locked --offline
```

Use Rust integration tests for architecture, CLI behavior, and release checks. Use Python Playwright for browser tests. Use isolated temporary workspaces for publication tests. Exercise malformed input, Unicode paths, and recovery after interrupted writes. Keep commits focused and use Conventional Commits.

## Git

- Commits should be atomic: include only one coherent change or fix, and do not mix unrelated work.
- Commit messages should be succinct and describe the change being made.
- Use Conventional Commits: `<type>(<optional scope>): <description>`.

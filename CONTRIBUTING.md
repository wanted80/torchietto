# Contributing to Torchietto

## Development environment

Open this checkout in a Dev Container or use the Compose definition under `.devcontainer/`. From the project root on Linux or macOS:

```sh
export TORCHIETTO_UID=$(id -u) TORCHIETTO_GID=$(id -g)
docker compose -f .devcontainer/compose.yaml run --build --rm dev bash
```

Inside the container, build the executable and try it against the demo.

```sh
cargo build --release --locked --offline
(cd demo && ../target/release/torchietto validate && ../target/release/torchietto build)
```

The authoring workflow uses the native executable. Container configuration belongs under `.devcontainer/`.

## Architecture and verification

The root executable delegates to `crates/native` for process, filesystem and network operations. `crates/model` handles Markdown, slugs, routes and the JSON used by tooling. `crates/theme` compiles templates and renders escaped output. Both portable libraries build for bare metal with `core` and `alloc`. The native build script embeds the starter workspace and default theme. The native layer reads site settings and Markdown front matter directly with the same `toml` crate that Cargo uses, with only parsing enabled. Its locked dependencies in `vendor/` support offline builds.

Inside `crates/native/src/`, `cli.rs` coordinates one invocation. `cli/arguments.rs` parses a typed command, `cli/dispatch.rs` runs it and `cli/report.rs` formats the result. `authoring.rs` creates workspaces and drafts. `catalog/` separates discovery, site configuration, metadata and link data. `publication/` builds template views, renders pages, validates paths and references, and activates staged output. The preview server freezes a validated publication into a private file.

In `crates/theme/src/`, `parser.rs` constructs template nodes and `compiler.rs` checks them against `schema.rs`. The compiler counts the longest include chain, including shared partials. The limit is 32 templates including the entry point. `render.rs` expands the checked templates. `shell.rs` validates where `head` appears before and after expansion.

Use `ContentKind` when passing an article or page through routing and rendering. For diagnostics, use the detailed parsing and rendering entry points. `SourceError` keeps the optional source line and message separate. `TemplateError` also identifies the failing template. Attach workspace paths in the native layer and retain any more specific location supplied by an included template or referenced file.

### Markdown parsing

The original and extended grammars share delimiter pairing in `crates/model/src/markdown/styles.rs`, inline scanning in `inline.rs` and metadata traversal in `walk.rs`. Keep grammar-specific behavior such as images, escapes and reference definitions in `extended.rs` and its submodules. Extended block parsing collects definitions before resolving inline references. Each expanded destination and title consumes the document's attribute budget, which is committed only on success.

Keep byte offsets relative to the current UTF-8 slice and line numbers relative to the original file, including front matter. The comments beside each pass describe delimiter precedence, limits and lookup costs. For shared syntax, test both models in `crates/model/src/tests/markdown.rs` and compare titles, paragraphs, node counts and link locations. Cover intentional differences and malformed input in the grammar tests.

### Verification

Dependabot checks direct and transitive Cargo dependencies weekly. On a Cargo update PR, run `cargo vendor --locked vendor` in the development container and commit the refreshed `vendor/` directory on the same branch. CI builds that snapshot offline.

Run the workspace checks in [AGENTS.md](AGENTS.md). `cargo test --workspace` checks Cargo’s resolved build, development and runtime dependencies, runs the CLI against isolated sites, and exercises the type boundaries with compile-fail tests. The CLI and browser suites share the journal in `tests/fixtures/journal/`.

```sh
cargo check --locked --offline -p torchietto-model -p torchietto-theme --target thumbv7em-none-eabi
cargo test --release --locked --offline --test contracts
cargo test --locked --offline --test mutations -- --ignored --nocapture
cargo xtask coverage
cargo bench --locked --offline --bench publication
```

The mutation check inserts faults into a temporary checkout. Each named regression must pass before its edit and fail afterward. The Linux suite also verifies that losing preview counters or adding an uncovered executable line fails the coverage gate.

`cargo xtask coverage` requires 100% executable Rust line coverage for the CLI, model, renderer and native publisher on the development container’s Linux target. It merges unit and integration test profiles and separately checks the counters from the terminated preview server. Read `target/coverage/report.txt` for the per-file totals, `lines.txt` for individual lines and `coverage.lcov` for tooling.

The benchmark reports medians over seven clean builds and seven one-file theme edits on the demo. It also builds three fresh sites with 1,000 articles, 50 pages and 33 tags each. `large_catalog_ms` excludes fixture generation. `large_peak_rss_kib` reports the largest Linux `VmHWM` sample across those builds, or `null` when unavailable. The 2 ms sampling interval can miss the final peak. Compare runs on the same machine and filesystem.

## Browser regressions

From the repository root, build and run the complete browser suite in its development container. Chromium also reruns the navigation and theme-preference tests against two altered copies of the published script.

```sh
docker compose -f .devcontainer/compose.yaml run --build --rm browser-tests
```

The suite builds temporary sites using the release executable and serves their published output under `/notes/` on loopback. Python Playwright drives Chromium, Firefox, and WebKit serially. Each scenario gets a fresh browser context. External requests, page errors, and HTTP errors fail the test.

The navigation cases exercise keyboard and touch input, modal focus and scroll restoration, JavaScript-disabled navigation, and the 1024-pixel breakpoint. The presentation cases measure rendered contrast and focus visibility, author overrides, print styles, translucency and opaque fallbacks, and motion preferences. They also load the site's compiled CSS, images, and dynamic modules. Native reduced-transparency emulation uses Chromium's DevTools Protocol. Firefox and WebKit report that one case as skipped.

CI runs the same `tests/browser/run.py` entry point and installs its Python binding from `.devcontainer/browser-requirements.txt`. In a prepared development environment, append `--engine firefox` to `python tests/browser/run.py target/release/torchietto` to investigate one browser.

## Pull requests and releases

On pull requests and pushes to `main`, the required Apple Silicon check cross-compiles the executable and tests on Intel macOS and verifies the binary architecture. The Intel job exercises the native macOS archive. Run **Quality** manually for a native Apple Silicon test and archive. Tagged releases always build, install and test all six archives on native runners.

Use focused Conventional Commits. Explain the affected author workflow and include the relevant fixture or verification result in your pull request. Consult the pinned contributor skill before changing Rust code.

Release Please maintains the release PR on `main` using `RELEASE_PLEASE_TOKEN` and manifest mode. For the first release, include the following trailer after a blank line in a Conventional Commit on `main`. The pinned Rust release strategy otherwise starts at `0.1.0`.

```text
Release-As: 1.0.0
```

Once `v1.0.0` is tagged, Release Please calculates subsequent versions from commits. Merging a release PR creates a tagged draft. The reusable binaries workflow checks that the draft is mutable, verifies the exact tagged commit, and builds archives on x86-64 and ARM64 runners for Linux, macOS, and Windows. Each runner extracts the archive into a fresh directory, checks its version and checksum, and uses the installed executable to initialize, validate, and build a site. Publication follows successful quality, browser and archive jobs. A failed draft can be retried by dispatching the binaries workflow with its tag.

To exercise an archive locally, build the release for its target and run `cargo xtask package TARGET`. This uses the host archiver and SHA-256 utility and smoke-tests the extracted executable and bundled demo. The contributor commands live under `tools/xtask/`.

### Publish the Cargo packages

The CLI, model, theme and native publisher ship as four crates. The starter and theme assets live in `crates/native/resources/`. Run the same package and starter-site check as CI from the workspace:

```sh
cargo test --locked --test release packaged_cli_builds_a_new_site -- --ignored --nocapture
```

For a release, run the dry run below from the checkout's parent directory with the project's pinned toolchain. This lets Cargo use the crates.io index for publication while the checkout uses `vendor/` for development.

```sh
cargo publish --manifest-path torchietto/Cargo.toml --workspace --locked --registry crates-io --dry-run
```

The binaries workflow starts **Publish to crates.io** after the GitHub release is public and immutable. Cargo publishes the tagged workspace in dependency order. To publish an existing release or retry an interrupted upload, run **Publish to crates.io** on `main` with its tag. The workflow skips versions whose published checksums match the tagged packages. Users install the CLI with `cargo install torchietto --locked`.

Store the crates.io token as the `CARGO_REGISTRY_TOKEN` secret in the `crates-io` GitHub environment. The first upload uses `publish-new` to register the four workspace crates. Subsequent versions use `publish-update`. When the token expires or rotates, update that environment secret.

Before merging a release PR compare `rust-toolchain.toml` with upstream stable. Refresh the compiler version in the workspace manifests and the pinned image and digest under `.devcontainer/` together, then rerun the gates. Quality checks the upstream stable manifest when a pull request changes the release manifest. Release builds and retries use the compiler pinned in the tagged revision.

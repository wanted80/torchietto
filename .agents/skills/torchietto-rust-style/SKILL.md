---
name: torchietto-rust-style
description: Apply Google's Rust Style Guide alongside the pinned Rust contributor skill when writing or reviewing Rust in Torchietto.
---

# Torchietto Rust style

Read the sections relevant to the code you are writing or reviewing. The guide's general Rust guidance applies here. Its Chromium and Fuchsia sections describe conventions for those projects. [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html)

Use the guide's API design, ownership, and naming guidance when changing public crate interfaces. For private CLI and engine code, prefer signatures and implementations that fit the current callers without extra abstraction.

Follow Torchietto's crate boundaries, dependency limits, and development-container workflow. [Workspace rules](../../../AGENTS.md)

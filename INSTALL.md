# Install and run Torchietto

## Install with Cargo

Install the CLI from crates.io with Rust 1.100.1 or later.

```sh
cargo install torchietto --locked
```

The executable includes the starter site, default templates, styles, scripts, and fonts. From an empty directory, run `torchietto init` to create a site.

## Install a prebuilt binary

Choose the archive for your operating system and CPU from the project's releases. Linux uses static musl builds. macOS ships separate Intel and Apple Silicon archives. Windows ships x86-64 and ARM64 zip files. Each archive includes the executable, installation instructions, license notices, a buildable demo site, and an example GitHub Pages workflow.

Download the adjacent `.sha256` file for the same archive. In the download directory, run `sha256sum -c <archive>.sha256` on Linux or `shasum -a 256 -c <archive>.sha256` on macOS. In PowerShell, compare `(Get-FileHash <archive> -Algorithm SHA256).Hash` with the first field of the checksum file. Extract the archive and place `torchietto` or `torchietto.exe` on your PATH. Run `torchietto --version`.

## Set up Torchietto in GitHub Actions

Add the setup action after checkout and before your build steps. Replace `<release-commit-sha>` with the full commit SHA of a release that includes the setup action. Replace `vX.Y.Z` in the comment with that release's tag. [Torchietto releases](https://github.com/wanted80/torchietto/releases)

```yaml
- name: Set up Torchietto
  id: torchietto
  uses: wanted80/torchietto@<release-commit-sha> # vX.Y.Z
- run: torchietto validate
- run: torchietto build
```

The action selects the binary for the runner, verifies the release archive's SHA-256 checksum, and adds the extracted executable to `PATH` for subsequent steps. It supports Linux, macOS, and Windows runners on x86-64 and ARM64. For self-hosted runners, make Python 3 available on `PATH`. The installed version is available as `${{ steps.torchietto.outputs.version }}`.

To receive upgrade pull requests, enable the `github-actions` ecosystem in `.github/dependabot.yml`. If your repository already tracks GitHub Actions through Dependabot, its existing configuration covers this reference.

```yaml
version: 2
updates:
  - package-ecosystem: github-actions
    directory: "/"
    schedule:
      interval: weekly
```

## First site

Run `torchietto init` in your site's source directory. It creates `content/articles/`, `content/pages/`, and a starter `site/config.toml`. Existing files are preserved. Set your identity and deployment URL, then create and complete a page. See the [README walkthrough](README.md#quick-start).

## Preview and hosting

`torchietto preview` serves on loopback at port 8080 by default. Keep the configured subpath when opening the printed URL. Choose a different port with `--port=8081` or let the operating system pick one with `--port=0`. Inside the development container, listen on `--host=0.0.0.0` and use the Compose port mapping.

Preview serves a private snapshot. Each valid edit reloads the open page. An invalid edit displays its diagnostic in the browser and terminal while the last valid snapshot stays available. Run `torchietto build` when you want to write `public/` for deployment.

A build validates the site before writing a separate staging directory. A failed validation or staging write leaves the previous publication in place. During activation, Torchietto renames the old output to `.torchietto-previous` and moves the staged tree to `public/`. Readers can briefly see a missing directory between those renames. Deploy after the build succeeds.

If the process stops between renames, the next `torchietto build` restores the previous tree before validation. Leave `.torchietto-previous` and `.torchietto-stage` in place for recovery. This handles interrupted builds. Power loss, disk failure and external changes to the output can still cause data loss. Keep your sources backed up.

Copy [the Pages example](examples/github-pages.yml) into your content repository as `.github/workflows/pages.yml`. It installs the version in `TORCHIETTO_VERSION` from crates.io with locked dependencies. To upgrade, set it to the published version you want. To use the setup action with this example, replace the `Install Torchietto from crates.io` step with the setup step above.

Set `site/config.toml`'s URL to your Pages origin plus repository path, or to your custom domain. Select GitHub Actions as the Pages source. Pull requests validate and build. The deploy job checks that its commit is still at the tip of `main` before publishing `public/`. Source visibility and Pages visibility are configured separately on GitHub.

For any other static host, publish the contents of `public/` and configure its custom error page as `404.html`. The default HTML includes a restrictive CSP. To let the host supply that policy, set `csp = false` at the top level of `site/config.toml` and configure the response headers on the host.

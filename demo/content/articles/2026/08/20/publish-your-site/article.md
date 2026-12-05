+++
title = "Publish your site from your own repository"
description = "A complete GitHub Actions example for public or private source, project URLs, and custom domains."
date = 2026-08-20
tags = ["Publishing", "Native CLI", "GitHub Actions"]
+++

# Build once and serve static files

Set the final HTTPS URL in `site/config.toml`. A GitHub project site includes the repository name in that URL. A custom domain can use the origin alone.

```sh
torchietto validate
torchietto build
```

Deploy the contents of `public/`. The example [GitHub Pages workflow](https://github.com/wanted80/torchietto/blob/main/examples/github-pages.yml) installs a pinned version of Torchietto from crates.io, builds pull requests, and deploys changes to main. Enable GitHub Actions as your Pages source. Other static hosts can serve the same directory.

Keep your writing, configuration, theme overrides, and attachments in Git so you can reproduce the site with the same executable.

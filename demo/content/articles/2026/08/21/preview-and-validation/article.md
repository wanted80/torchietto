+++
title = "Preview and validation"
description = "Use live reload, understand useful validation errors, and publish without losing the last valid build."
date = 2026-08-21
tags = ["Native CLI", "Publishing"]
+++

# Read changes locally

Run `torchietto preview` from your source directory. Use the printed URL, including your configured repository subpath. The preview watches Markdown, metadata, site configuration, assets, and theme files. Each valid edit reloads the browser. If validation fails, the browser and terminal show the error and the last valid page stays open. Fix the source and save to resume. Preview serves a private snapshot. Run `torchietto build` to update `public/` when you are ready to publish.

```sh
torchietto preview --host=127.0.0.1 --port=8081
```

To reproduce an error without starting the server, run `torchietto validate`. Check the first reported file, fix the error, and validate again. Use `--json` on validate or build for automation. Next, [publish your site](/articles/publish-your-site/).

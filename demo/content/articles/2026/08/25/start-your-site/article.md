+++
title = "Start your own site"
description = "Create a content repository, write your first page, and build with the native executable."
date = 2026-08-25
tags = ["Getting started", "Native CLI"]
+++

# Start with an empty directory

Download the native executable for your platform and verify the release checksum. Place the executable on your PATH. From the directory where you want to keep your site, run:

```sh
torchietto init
torchietto new page about
```

Write a paragraph under the heading in `content/pages/about/page.md`. To put the page in navigation, set `menu_order = 1` in its TOML front matter.

```sh
torchietto validate
torchietto preview
```

Open the printed address to read your page. Initialization preserves existing files, so you can run it again after upgrading. Next, [write an article](/articles/writing-content/).

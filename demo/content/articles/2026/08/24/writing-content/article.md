+++
title = "Write pages and articles"
description = "Understand content directories, metadata, Markdown, tags, covers, and links."
date = 2026-08-24
tags = ["Writing", "Getting started"]
+++

# Publish a page or a dated article

Pages live under `content/pages/<slug>/`. Write the page and its optional TOML front matter in `page.md`. Articles use a calendar date in the source path and keep the same public URL if you change their date.

```sh
torchietto new article garden-notes --date=2026-08-26
```

Write in `article.md`. The first heading supplies the title and the opening paragraph supplies the description. To set tags, use TOML front matter.

```markdown
+++
tags = ["Gardening", "Caffè"]
+++

# Garden notes

The first tomatoes ripened this morning.
```

Start your Markdown headings at level one. Use flat lists, links with descriptive text, inline code, fenced code blocks, emphasis, strong text and thematic breaks. Link a local file with a relative path. The [welcome article](/articles/welcome/) includes downloadable attachments.

For a cover, add exactly one of `cover.png`, `cover.jpg`, or `cover.webp` and set `cover = true`. Torchietto reads its dimensions from the image. Add `alt` for a meaningful image description. Run `torchietto validate` before you publish.

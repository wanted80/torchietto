+++
title = "Write pages and articles"
description = "Write articles and pages with metadata, images, quotes, checklists, and tables."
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

## Format the body

Start your Markdown headings at level one. Use descriptive link text, inline or fenced code, emphasis, strong text, and thematic breaks. Prefix each line of a blockquote with `>`. End a line with a backslash or two spaces to force a line break.

> A site is ready when the text reads well, the links resolve, and the images load.\
> Preview it at a narrow width before publishing.

Indent a nested list to the start of its parent item's text. Start checklist items with `- [ ]` or `- [x]`.

- [x] Draft the article.
  - Add the title and opening paragraph.
  - Keep attachments in the article directory.
- [ ] Run `torchietto validate` and preview the page.

Use pipe tables to compare short values. Put colons in the dash separator row to align a column.

| Content | Source file | Public URL |
| :--- | :--- | :--- |
| Page | `page.md` | `/about/` |
| Article | `article.md` | `/articles/welcome/` |

## Embed and link images

Embed a local attachment with `![Description of the image](diagram.svg)`. Use empty brackets for a decorative image and `%20` for spaces in the filename. Give an image its own paragraph to display it in a frame. Define a reusable destination with `[diagram]: path/to/diagram.svg`, then use `![Description][diagram]` wherever you need it.

[![Source files pass through validation and become a static website][diagram]][welcome]

For a cover, add exactly one of `cover.png`, `cover.jpg`, or `cover.webp` and set `cover = true`. Torchietto reads its dimensions from the image. Add `alt` for a meaningful image description. Run `torchietto validate` before you publish.

[diagram]: /articles/welcome/illustration.svg "From source to static website"
[welcome]: /articles/welcome/

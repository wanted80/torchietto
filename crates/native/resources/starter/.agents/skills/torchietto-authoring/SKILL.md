---
name: torchietto-authoring
description: Create and edit content, site configuration, and theme overrides in a Torchietto author workspace. Use for publishing a site with the installed native CLI.
---

Run `torchietto inspect capabilities --json` to discover commands. Read `inspect config --json` or `inspect content --json` before changing source formats. Run `new page <slug>` or `new article <slug> --date=YYYY-MM-DD`, then edit the single Markdown draft. Put TOML fields between `+++` lines at the top. A leading heading and opening paragraph can supply the title and description. Site settings live in `site/config.toml`. Keep relative attachments with their item. Embed images with `![Description](images/chart.svg)` and use empty brackets for decorative images.

Check `slug.reserved`, `slug.max_length` and `limits` in content inspection. Article slugs must be unique across dates. Keep hidden files, editor backups and private notes outside published directories. A missing empty collection is fine after a fresh checkout. For a profile link, choose a supported icon from `profile_icons` in config inspection.

Use `>` on each blockquote line and a trailing backslash for a hard line break. Indent nested list items to their parent's text and use `- [ ]` or `- [x]` for tasks. Pipe tables use a header row and a dash separator row. Reuse link and image URLs with definitions such as `[chart]: images/chart.svg` and a reference such as `![Harbor chart][chart]`.

For article-card changes, inspect the effective contract and export the bundled file.

```sh
torchietto inspect theme --effective --template=partials/article-card.html --json
torchietto theme export partials/article-card.html
```

Edit `site/theme/partials/article-card.html`. If the file already exists, edit that override directly. Keep fields in their declared scope and use `{{asset "assets/name.svg"}}` for theme assets. Use `site/site.css` for smaller styling changes. For one item's layout, select its template with the metadata field `layout`.

For a multi-file frontend, put browser-ready source under `site/src/`. The optional entries are `main.css` and `main.mjs`. Use relative CSS imports, asset URLs, and ES module filenames. Run `torchietto inspect assets --effective --json` to discover their versioned URLs and use `{{asset "src/images/mark.svg"}}` in templates. Exercise JavaScript imports in a browser during preview.

Run `torchietto validate` and `torchietto preview` to check the affected routes, then `torchietto build` to produce the static site. For automation, run `torchietto validate --json` or `torchietto build --json`. Use `error.path`, `error.line` and `error.detail` when available. Fall back to `error.message`.

<p align="center"><img src="logo.svg" alt="" width="128" height="128"></p>

# Torchietto

Torchietto is a native static site publisher for personal notebooks, project updates, and single-author websites. Write in Markdown, keep your source in Git, and publish the resulting files to any static host.

The newest article appears in full on the homepage. Readers can browse dated articles, permanent pages, and Unicode tag archives. Local attachments travel with their article. The bundled theme includes responsive navigation, light and dark modes, and print styles. Every build generates canonical URLs, social metadata, a themed 404 page, and a metadata-only `llms.txt`.

## Quick start

Choose an installation method in [Install and run Torchietto](INSTALL.md). Then run these commands in a new site directory. For automated builds, the setup action installs the release pinned by your workflow. [GitHub Actions setup guide](INSTALL.md#set-up-torchietto-in-github-actions)

Run `torchietto --help` to see the available commands or `torchietto preview --help` for preview options.

```sh
torchietto init
torchietto new page about
```

In `content/pages/about/page.md`, write your opening paragraph under the starter heading. To include the page in navigation, set `menu_order` in its optional TOML front matter.

```markdown
+++
menu_order = 1
+++

# About

I write this notebook from the coast.
```

Set your site's title, author, and absolute HTTPS URL in `site/config.toml`. A repository site can use a URL such as `https://example.org/notebook`. Torchietto uses its path for navigation, canonical links, and theme assets.

```sh
torchietto validate
torchietto preview
```

Open the address printed by preview. Saving valid changes to content, assets, or the theme reloads the browser automatically. If an edit fails, the browser shows the error over the last valid preview. Preview serves private snapshots. Run `torchietto build` to generate `public/` and upload its contents to your static host. See the [installation guide](INSTALL.md) and [GitHub Pages workflow](examples/github-pages.yml).

## Articles and pages

```sh
torchietto new article first-post --date=2026-08-26
```

The draft lives under `content/articles/2026/08/26/first-post/` and publishes at `/articles/first-post/`. Edit the single `article.md` file. Front matter starts and ends with a line containing `+++`. For example:

```markdown
+++
date = 2026-08-26
tags = ["Field notes", "Coast"]
+++

# Notes from the pier

The night tide left a ribbon of eelgrass across the steps.
```

Page sources belong in `content/pages/<slug>/page.md`. Article sources belong in `content/articles/YYYY/MM/DD/<slug>/article.md`. A Git checkout can omit either empty collection. Use these exact lowercase directory names. Other directories directly under `content/` fail validation. Loose Markdown files at collection or date levels fail validation, except for `README.md`.

Use lowercase ASCII letters and digits separated by single hyphens, up to 255 characters per slug. The routes `articles`, `assets`, `pages` and `tags` are reserved, along with Windows device names such as `con` and `lpt1`. Article URLs omit the date, so `new article` checks for the same slug across all dates before creating a draft. Concurrent article creation and publication share the workspace lock `.torchietto-publish.lock`.

The leading `#` heading supplies the title. The first top-level paragraph with text supplies the description, shortened to 320 characters when necessary. Torchietto uses the first paragraph with text in a quote or list if the body has no top-level paragraph with text. Explicit `title` and `description` strings override these defaults. With an explicit title, Markdown headings belong to the body. An article defaults to its directory date and an empty tag list. For a cover, add one `cover.jpg`, `cover.png`, or `cover.webp`, set `cover = true`, and optionally add `alt`. Keep other attachments beside the source and link to them with relative Markdown links.

To show an “On this page” menu on pages and articles with body headings, set `heading_menu = "right"` or `"left"` at the top level of `site/config.toml`, before `[home]`. On wide desktops the menu sits in the chosen margin, about 40% down the screen, and stays visible while you scroll through the article. The highlighted line leads to the section you are reading. The menu hides on touch-first devices and whenever the margin is too narrow. Set `heading_menu = "off"` or omit it to disable the menu. Section links use the heading text and keep working when you disable the menu or insert an unrelated heading.

Embed an image with `![Chart of the harbor](images/harbor.svg)`. Use empty brackets for a decorative image and percent-encode spaces in filenames as `%20`. Add an optional title with `![Chart of the harbor](images/harbor.svg "Harbor tides")`. Validation checks local image paths. Use a single slash between path segments. An HTTPS profile may include a handle such as `https://social.example/@author`.

The default content security policy allows local images. To load external images, add each HTTPS origin once under `[csp]` in `site/config.toml`.

```toml
[csp]
img-src = ["https://images.example.com"]
```

Every attachment in an article or page directory is public, including unlinked files. Validation rejects special files, hidden paths and editor backups (`*~`, `*.bak`, and `#…#`). Keep these outside item directories, `site/src/`, `site/assets/` and `site/theme/`.

Use headings from `#` through `###`, fenced and inline code, emphasis, strong text, strikethrough, and thematic breaks. Nest emphasis with `*a **strong** word*` or `**an *emphasized* word**`. Inferred titles, summaries and section labels use the plain text. Start at heading level one and keep subsequent heading levels contiguous. Prefix quote lines with `>` and end a line with two spaces or a backslash for a hard break within a paragraph.

Indent nested lists to the start of their parent item’s text. Use `- [ ]` and `- [x]` for read-only checklists. Write pipe tables with a header and a dash separator row, using colons such as `:---:` and `---:` to align columns. The header sets the maximum number of cells per row. Reuse URLs with `[Label][name]` and `![Description][name]`, followed by a definition such as `[name]: images/harbor.svg` on its own line. The bundled theme frames images that sit on a paragraph of their own.

Author text is HTML-escaped. Page URLs use their slug at the site root. Navigation follows `menu_order`. Article archives sort newest first and tag labels retain their spelling.

## Change an article card

The executable contains the whole default theme. For colors, typography, and spacing, edit `site/site.css`. Use `site/site.js` for site-specific behavior that runs after HTML parsing. To change markup, export just the file you need.

Set `--font-wordmark` in `@layer overrides` to change the header's site-name font. The starter `site/site.css` includes the `Torchietto Logo` font face with `font-display: block`. To serve a different WOFF2 through the same preload, place it at `site/assets/fonts/torchietto-logo/torchietto-logo.woff2`.

```sh
torchietto inspect theme --effective --template=partials/article-card.html --json
torchietto theme export partials/article-card.html
```

Edit `site/theme/partials/article-card.html`. For example, put the description above the date or add a class to the heading. Keep the `{{! scope item}}` declaration so the compiler can check fields such as `{{title}}` and `{{description}}`. Run `torchietto validate` and `torchietto preview`, then visit the article archive. Other theme files continue to come from the executable.

Use `{{#each articles}}…{{/each}}` for a collection, `{{#if date}}…{{/if}}` for a condition, and `{{asset "assets/mark.svg"}}` for a theme asset. A per-item `layout` in metadata selects a file such as `templates/essay.html`. To replace the document shell, export `layout.html` and keep one unconditional `{{head}}` inside its HTML head.

## Build browser assets

For a small change, keep using `site/site.css` or `site/site.js`. For a site with several stylesheets, browser modules, fonts, or images, put the public source files under `site/src/`. Torchietto picks up two optional entry files, `main.css` and `main.mjs`, during `validate`, `preview`, and `build`. The installed executable handles the build offline. You only need the entries your site uses.

```text
site/src/
  main.css
  styles/cards.css
  images/mark.svg
  main.mjs
  navigation.mjs
```

In `main.css`, write `@import "./styles/cards.css";`. In `styles/cards.css`, a declaration such as `background-image: url("../images/mark.svg")` resolves relative to that stylesheet. Torchietto checks local references, inlines ordinary local imports in order, rebases their URLs, and minifies the entry. Qualified imports such as `@import "./print.css" print;` retain the browser's cascade semantics. External URLs are never fetched during the build.

In `main.mjs`, write `import "./navigation.mjs";`. The browser runs standard ES modules, including dynamic imports and `new URL("./images/mark.svg", import.meta.url)`. Supply browser-ready JavaScript with explicit relative filenames. The browser resolves module specifiers at load time.

All files in `site/src/` ship together under `assets/build/<fingerprint>/`. Editing any one changes the URL of the whole group, including the entry referenced by HTML. This keeps modules and styles paired with the right dependency versions. From a template, use `{{asset "src/images/mark.svg"}}`. Run `torchietto inspect assets --effective --json` to see the URLs for your configured deployment path. Keep downloads that need a permanent URL under `site/assets/`.

## Work with a coding agent

`torchietto init` installs repository instructions and the `torchietto-authoring` skill. An agent can discover supported fields, commands, and theme files before editing.

```sh
torchietto inspect capabilities --json
torchietto inspect config --json
torchietto inspect content --json
torchietto inspect theme --json
torchietto inspect assets --json
torchietto build --json
```

The JSON schema identifier is `torchietto.agent/v1`. Exit statuses are 0 for success, 1 for an operation failure, and 2 for invalid usage. Inspection works outside a site. Add `--effective` to inspect a site's overrides.

`inspect content --json` lists numeric `limits` and the full `slug.reserved` list. `inspect config --json` lists the available `profile_icons`. Failed commands return `error.code` and `error.message`. When a source is known, `error.path` identifies it and `error.detail` gives the problem without the location prefix. `error.line` is one-based when present. For example, an invalid value inside a multiline CSP array points to the offending origin.

## Demo and development

The [demo](demo/) is a complete Torchietto site. Its articles walk through writing, theme customization, preview, and deployment. To try it locally, run `torchietto preview` from the `demo/` directory.

The engine uses Rust 2024 and the standard library. Development uses Docker. For setup, architecture, and release checks, see [Contributing](CONTRIBUTING.md). The project carries forward the [MIT license](LICENSE) and the bundled fonts' licenses. See the [security policy](SECURITY.md) for private reporting.

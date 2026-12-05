+++
title = "Make the theme yours"
description = "Customize typography, colors, and glass surfaces through the stable CSS contract."
date = 2026-08-22
tags = ["Customization", "CSS"]
+++

# Change one article card

Inspect the file before editing it. The output shows its scope, source, and whether your site already overrides it.

```sh
torchietto inspect theme --effective --template=partials/article-card.html --json
torchietto theme export partials/article-card.html
```

In `site/theme/partials/article-card.html`, move the description above the date. Keep the scope comment at the top. On an existing override, edit the local file directly. Open the articles archive after running:

```sh
torchietto validate
torchietto preview
```

For a color change, set a CSS token in `site/site.css`, inside `@layer overrides`. For a different outer shell export `layout.html`. Keep `{{head}}` inside its head element. To change one article, create a template under `site/theme/templates/` and select it with `layout = "templates/essay.html"` in that article's metadata.

Use the same inspection command without a file filter to see all available fields, template files, CSS hooks, and bundled assets.

## Split your styles into files

The demo's `site/src/main.css` imports `styles/typography.css`. Edit the font settings in that file and run `torchietto inspect assets --effective --json` to find the new entry URL. In a larger stylesheet, use a relative `url()` for a local font or image. Torchietto resolves it from the stylesheet where it was written.

To add browser modules, create `site/src/main.mjs` and import the other files by relative path, including the extension. Preview loads the module under the same base path as the published site.

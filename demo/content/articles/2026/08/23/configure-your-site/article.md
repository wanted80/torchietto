+++
title = "Configure your site"
description = "Set your identity, deployment URL, homepage collections, navigation, and footer links."
date = 2026-08-23
tags = ["Customization", "Getting started"]
+++

# Give the site its identity

Edit `site/config.toml`. Set `title` for the homepage, `sitename` for the header, `author`, `description`, and a language tag such as `en`. The HTTPS `url` supplies the canonical origin and deployment path. Omit the trailing slash. A project site could use `https://example.org/notebook`.

```toml
[home]
articles = 10
tags = 21

[[profiles]]
label = "GitHub"
url = "https://github.com/wanted80"
icon = "github"
```

Put these tables after the site identity fields. Use `home` to limit the secondary homepage collections and `profiles` for footer links. Give up to four pages distinct positive `menu_order` values. Inspect the complete starter configuration with `torchietto inspect config --json`. Continue with [theme customization](/articles/customize-the-theme/).

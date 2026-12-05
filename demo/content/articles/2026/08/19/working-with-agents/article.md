+++
title = "Work with a coding agent"
description = "Let an agent discover the installed contracts, edit your source, and verify the result."
date = 2026-08-19
tags = ["Agents", "Writing"]
+++

# Give an agent a publishing task

Initialize the site and let the agent read `AGENTS.md` and the bundled `torchietto-authoring` skill. Ask it to turn notes into an article with a specific publication date, add a page to navigation, or edit the archive card.

```sh
torchietto inspect capabilities --json
torchietto inspect content --json
torchietto inspect theme --effective --json
```

These commands describe the installed executable. The agent can inspect one file, export it into the site, and validate the edit. The command's exit status and structured JSON error identify failed operations. Review the rendered result in preview before publishing. See the [worked card example](/articles/customize-the-theme/).

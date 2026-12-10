"""Build the fixtures with Torchietto and serve each output at its configured /notes/ path."""
from contextlib import contextmanager, ExitStack
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from time import sleep
import unittest
from urllib.parse import urlsplit

from playwright.sync_api import expect

from workspace import FIXTURES, create_site

SCHEMES = ("light", "dark")
SCREENS = (390, 1280)
LONG_SITENAME = "CoastalJournal" * 10
MARKDOWN_EXAMPLE = r"""
[![Tide chart][chart]][journal]

> Record the time at the north pier.\
> Add the tide height when the reading settles.

- [x] Record the high tide
  - Check the [station notes][journal].
- [ ] Record the low tide

| Station | Reading | Time | Height |
| :--- | :--- | :---: | ---: |
| North Pier | High tide | 06:12 | 2.4 m |
| Outer Harbour | Low tide | 12:28 | 0.6 m |

![Publication flow](flow(1).svg)

4. Prepare the report
5. [x] Review the report
6. Publish the report

| A1 | B2 | C3 | D4 | E5 | F6 | G7 | H8 | I9 | J10 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 |

[chart]: cover.webp "Chart of the tide"
[journal]: /about/
"""


class StaticHost(SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.headers.get("X-Test-Slow-CSS") and self.path.endswith(".css"):
            sleep(0.2)
        if self.headers.get("X-Test-Slow-Cover") and self.path.endswith("/cover.webp"):
            sleep(0.4)
        super().do_GET()

    def log_message(self, *_):
        pass


def build_site(binary, workspace, variant):
    def cli(*args):
        subprocess.run([binary, *args], cwd=workspace, check=True, stdout=subprocess.DEVNULL)

    create_site(binary, workspace)
    artwork = FIXTURES.parents[1] / "demo/content/articles/2026/08/26/welcome/illustration.svg"
    # Exercise real scrolling and code-block styles on both the homepage and About.
    for markdown in (workspace / "content").rglob("*.md"):
        with markdown.open("a", encoding="utf-8") as file:
            if markdown.name == "article.md":
                shutil.copyfile(artwork, markdown.parent / "flow(1).svg")
                file.write("\n\n" + MARKDOWN_EXAMPLE)
            file.write("\n\n```rust\nlet n = 1;\n```\n" + "\n\nA paragraph with [a link](/about/)." * 40)

    site = workspace / "site"
    css = FIXTURES / "browser" / f"{variant}.css"
    if css.exists():
        shutil.copyfile(css, site / "site.css")
    if variant in ("left", "right", "wide-shell"):
        side = "left" if variant == "left" else "right"
        path = site / "config.toml"
        path.write_text(f'heading_menu = "{side}"\n' + path.read_text(encoding="utf-8"), encoding="utf-8")
        for markdown in (workspace / "content").rglob("*.md"):
            with markdown.open("a", encoding="utf-8") as file:
                file.write("\n\n# Observations\n\n" + "First readings.\n\n" * 12)
                file.write("## North pier\n\n" + "More readings.\n\n" * 40)
                file.write("## South pier\n\nEvening readings.\n\n")
                file.write("## Harbour entrance\n\nEvening tide.\n\n")
                file.write("## Summary\n\nEnd of the report.\n")
    if variant == "right":
        soundings = workspace / "content/pages/soundings/page.md"
        soundings.parent.mkdir()
        soundings.write_text("# Soundings\n\nReadings by station.\n\n" + "".join(
            f"## Marée {station}\n\n" + "Water level at the station.\n\n" * 10
            for station in range(1, 21)
        ), encoding="utf-8")
    if variant == "long-wordmark":
        path = site / "config.toml"
        config = path.read_text(encoding="utf-8").replace(
            'sitename = "Coastal Journal"', f'sitename = "{LONG_SITENAME}"'
        )
        path.write_text(config, encoding="utf-8")
    # The deferred author script records the value before DOMContentLoaded.
    (site / "site.js").write_text("""
        window.initialTheme = {
            state: document.readyState,
            color: document.querySelector('meta[name=theme-color]').content,
            background: getComputedStyle(document.body).backgroundColor
        };
    """, encoding="utf-8")
    if variant == "assets":
        cli("theme", "export", "partials/article-card.html")
        card = site / "theme/partials/article-card.html"
        card.write_text(card.read_text().replace("<article>", '<article class="custom-card">'))
        src = site / "src"
        (src / "styles").mkdir(parents=True)
        (src / "images").mkdir()
        (src / "images/card.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>')
        (src / "styles/card.css").write_text('.custom-card {border-top: 3px solid red; background-image:url(../images/card.svg)}')
        (src / "main.css").write_text('@import "./styles/card.css";')
        (src / "main.mjs").write_text('import("./ready.mjs").then(({ready}) => {document.body.dataset.module = ready;});')
        (src / "ready.mjs").write_text('export const ready = "loaded";')
    cli("build")


@contextmanager
def publications(binary):
    with TemporaryDirectory() as tmp, ExitStack() as cleanup:
        sites = {}
        variants = ["default", "left", "right", "assets", "long-wordmark", *(p.stem for p in sorted((FIXTURES / "browser").glob("*.css")))]
        for variant in variants:
            root = Path(tmp) / variant
            workspace = root / "source"
            build_site(binary, workspace, variant)
            served = root / "host"
            served.mkdir()
            (workspace / "public").rename(served / "notes")
            server = ThreadingHTTPServer(("127.0.0.1", 0), partial(StaticHost, directory=str(served)))
            thread = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
            thread.start()
            cleanup.callback(server.server_close)
            cleanup.callback(thread.join)
            cleanup.callback(server.shutdown)
            sites[variant] = f"http://127.0.0.1:{server.server_port}/notes/"
        yield sites, Path(tmp) / "default/host/notes"


class BrowserCase(unittest.TestCase):
    @contextmanager
    def open_site(self, variant="default", *, route="./", width=1280, height=800,
                  theme="light", motion="reduce", touch=False, javascript=True, slow_css=False):
        base = self.sites[variant]
        context = self.browser.new_context(
            base_url=base, viewport={"width": width, "height": height},
            has_touch=touch, color_scheme=theme, reduced_motion=motion,
            java_script_enabled=javascript,
            extra_http_headers={"X-Test-Slow-CSS": "1"} if slow_css else None,
        )
        errors = []

        def local_only(request):
            if urlsplit(request.request.url).netloc == urlsplit(base).netloc:
                request.continue_()
            else:
                errors.append(f"Unexpected external request: {request.request.url}")
                request.abort()

        try:
            context.route("**/*", local_only)
            page = context.new_page()
            page.set_default_timeout(5000)
            page.on("pageerror", lambda exc: errors.append(str(exc)))
            page.on("response", lambda r: errors.append(f"{r.status} {r.url}") if r.status >= 400 else None)
            page.goto(route)
            yield page
            self.assertEqual(errors, [])
        finally:
            context.close()


def scroll(page, distance=400):
    page.evaluate("y => scrollTo(0, y)", distance)
    expect(page.locator(".site-header[data-scrolled]")).to_have_count(1)


def settle(page):
    page.evaluate("() => Promise.allSettled(document.getAnimations().map(a => a.finished))")


def release_pointer(page):
    page.mouse.move(0, 0)
    page.mouse.up()

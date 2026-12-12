"""Exercise the browser's real live-reload connection, diagnostics and route restoration."""
from pathlib import Path
import tempfile

from playwright.sync_api import expect

from browser_support import BrowserCase
from preview_server import preview_server
from workspace import create_site


class PreviewReload(BrowserCase):
    def test_preview_loads_an_svg_with_an_uppercase_extension(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            create_site(self.binary, root)
            about = root / "content/pages/about"
            (about / "harbor.SVG").write_text(
                '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="24">'
                '<rect width="32" height="24"/></svg>',
                encoding="utf-8",
            )
            (about / "files").mkdir()
            (about / "files/café.svg").write_bytes((about / "harbor.SVG").read_bytes())
            with (about / "page.md").open("a", encoding="utf-8") as source:
                source.write("\n\n![Harbor chart](harbor.SVG)\n\n![Pier](files/caf%C3%A9.svg)\n")
            with preview_server(self.binary, root) as base, self.browser.new_context() as context:
                page = context.new_page()
                page.goto(base + "about/")
                image = page.get_by_role("img", name="Harbor chart", exact=True)
                expect(image).to_have_attribute("src", "/notes/about/harbor.SVG")
                self.assertEqual(image.evaluate("img => img.naturalWidth"), 32)
                pier = page.get_by_role("img", name="Pier", exact=True)
                self.assertEqual(pier.evaluate("img => img.naturalWidth"), 32)
                source = about / "page.md"
                source.write_text(source.read_text(encoding="utf-8").replace("files/", "files//"), encoding="utf-8")
                expect(page.get_by_role("alert")).to_contain_text("empty internal path segment")
                self.assertEqual(pier.evaluate("img => img.naturalWidth"), 32)

    def test_private_preview_recovers_and_tracks_the_deployment_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            create_site(self.binary, root)
            cfg = root / "site/config.toml"
            with preview_server(self.binary, root) as base, self.browser.new_context() as context:
                page = context.new_page()
                page.goto(base + "about/?draft=1#heading")
                expect(page.locator("main h1")).to_have_text("About")
                policy = page.locator('head > meta[http-equiv="Content-Security-Policy"]')
                expect(policy).to_have_count(1)
                layout = root / "site/theme/layout.html"
                layout.parent.mkdir(parents=True, exist_ok=True)
                layout.write_text("<head>{{site.title}}{{head}}</head><body>{{body}}</body>", encoding="utf-8")
                expect(page.get_by_role("alert")).to_contain_text("inside <head>")
                expect(policy).to_have_count(1)
                layout.unlink()
                expect(page.get_by_role("alert")).to_have_count(0)
                page.evaluate("window.originalDocument = true")
                override = root / "site/theme/templates/page.html"
                override.parent.mkdir(parents=True)
                override.write_text("{{missing_field}}", encoding="utf-8")
                notice = page.get_by_role("alert")
                expect(notice).to_contain_text("page.html:1:")
                expect(page.locator("main h1")).to_have_text("About")
                self.assertTrue(page.evaluate("window.originalDocument"))
                notice.get_by_role("button", name="Dismiss").click()
                expect(notice).to_be_hidden()
                override.write_text("<h1>Repaired page</h1>", encoding="utf-8")
                expect(page.locator("main h1")).to_have_text("Repaired page")
                self.assertIsNone(page.evaluate("window.originalDocument"))
                expect(page.get_by_role("alert")).to_have_count(0)
                cfg.write_text(cfg.read_text().replace('url = "https://example.org/notes"',
                                                       'url = "https://example.org/notebook"'))
                expect(page).to_have_url(base.removesuffix("notes/") + "notebook/about/?draft=1#heading")
                expect(page.locator("main h1")).to_have_text("Repaired page")
                self.assertFalse((root / "public").exists())

    def test_long_heading_menu_preserves_deep_links_without_javascript(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            create_site(self.binary, root)
            cfg = root / "site/config.toml"
            cfg.write_text('heading_menu = "right"\n' + cfg.read_text(encoding="utf-8"), encoding="utf-8")
            sections = "\n\n".join(f"## Station {i}\n\nReading {i}." for i in range(300))
            (root / "content/pages/about/page.md").write_text(
                "# *Our **coast***\n\n**Wind *and* tide**.\n\n" + sections + "\n\n## ☀️\n\n## ❤️",
                encoding="utf-8",
            )
            with preview_server(self.binary, root) as base, self.browser.new_context(
                java_script_enabled=False, viewport={"width": 1600, "height": 900}
            ) as context:
                page = context.new_page()
                page.goto(base + "about/#page-about--station-270")
                expect(page.locator("main h1")).to_have_text("Our coast")
                expect(page.locator('meta[name="description"]')).to_have_attribute("content", "Wind and tide.")
                expect(page.locator(".heading-menu a")).to_have_count(302)
                expect(page.locator("#page-about--station-270")).to_be_in_viewport()
                page.locator('.heading-menu a[href="#page-about--_2600_fe0f"]').click()
                expect(page.locator("#page-about--_2600_fe0f")).to_be_in_viewport()
                expect(page.locator("#page-about--_2764_fe0f")).to_have_text("❤️")

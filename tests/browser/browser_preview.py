"""Exercise the browser's real live-reload connection, diagnostics and route restoration."""
from pathlib import Path
import tempfile

from playwright.sync_api import expect

from browser_support import BrowserCase
from preview_server import preview_server
from workspace import create_site


class PreviewReload(BrowserCase):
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

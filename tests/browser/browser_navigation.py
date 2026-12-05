"""Exercise keyboard, touch and focus behavior in the published navigation."""
from playwright.sync_api import expect

from browser_support import BrowserCase, SCREENS, scroll, settle


class Navigation(BrowserCase):
    def assert_closed(self, page):
        expect(page.locator("dialog[open], :popover-open, html[data-navigation-modal]")).to_have_count(0)
        expect(page.locator("body > .site-header")).to_have_count(1)
        expect(page.locator(".menu-toggle")).to_have_attribute("aria-expanded", "false")
        expect(page.locator(".menu-toggle")).to_have_accessible_name("Open navigation")

    def test_keyboard_focus_and_scroll_at_breakpoint(self):
        for width in (390, 768, 1024, 1025, 1440):
            with self.subTest(width=width), self.open_site(width=width, height=700) as page:
                toggle = page.locator(".menu-toggle")
                links = page.locator(".menu-link")
                scroll(page, 350)
                toggle.click()
                expect(toggle).to_have_accessible_name("Close navigation")
                expect(toggle).to_have_attribute("aria-expanded", "true")
                expect(links.first).to_be_focused()
                expect(page.locator("dialog:modal")).to_have_count(int(width <= 1024))
                expect(page.locator("nav:popover-open")).to_have_count(int(width > 1024))
                expect(links).to_have_count(4)
                for key, index in (("ArrowDown", 1), ("End", 3), ("ArrowDown", 0), ("ArrowUp", 3), ("Home", 0)):
                    page.keyboard.press(key)
                    expect(links.nth(index)).to_be_focused()
                if width <= 1024:
                    expect(page.locator("dialog .site-header")).to_have_count(1)
                    self.assertLess(page.locator("dialog").evaluate("el => Math.abs(el.getBoundingClientRect().height - innerHeight)"), 1)
                    page.locator(".site-main a").first.focus()
                    expect(page.locator("dialog :focus")).to_have_count(1)
                    page.locator(".theme-toggle").click()
                    expect(page.locator("dialog:modal")).to_have_count(1)
                    links.last.focus()
                    page.keyboard.press("Tab")
                    expect(toggle).to_be_focused()
                    page.keyboard.press("Shift+Tab")
                    expect(links.last).to_be_focused()
                page.keyboard.press("Escape")
                expect(toggle).to_be_focused()
                self.assert_closed(page)
                self.assertEqual(page.evaluate("scrollY"), 350)

    def test_interrupted_animation_and_page_restoration(self):
        with self.open_site(width=390, motion="no-preference") as page:
            page.locator(".menu-toggle").evaluate("b => { b.click(); b.click(); b.click(); }")
            expect(page.locator("dialog:modal")).to_have_count(1)
            page.evaluate("""() => {
                for (const event of ['pagehide', 'pageshow'])
                    dispatchEvent(new PageTransitionEvent(event, {persisted: true}));
            }""")
            self.assert_closed(page)
            expect(page.locator(".site-header")).to_have_count(1)
            expect(page.locator("#site-navigation")).to_have_count(1)
            page.locator(".menu-toggle").click()
            page.get_by_role("navigation", name="Primary").get_by_role("link", name="About", exact=True).click()
            expect(page).to_have_url(self.sites["default"] + "about/")
            self.assert_closed(page)

    def test_native_navigation_without_javascript(self):
        for width in SCREENS:
            with self.subTest(width=width), self.open_site(width=width, javascript=False) as page:
                page.locator(".menu-toggle").click()
                page.get_by_role("navigation", name="Primary").get_by_role("link", name="About", exact=True).click()
                expect(page).to_have_url(self.sites["default"] + "about/")
                expect(page.locator("main h1")).to_have_text("About")

    def test_resizing_across_breakpoint_closes_both_menus(self):
        with self.open_site(width=1024, motion="no-preference") as page:
            for width in (1025, 1024):
                page.locator(".menu-toggle").click()
                expect(page.locator("dialog:modal, nav:popover-open")).to_have_count(1)
                page.set_viewport_size({"width": width, "height": 700})
                self.assert_closed(page)

    def test_short_screen_long_labels_and_animated_close(self):
        with self.open_site(width=600, height=280, motion="no-preference") as page:
            page.locator(".menu-link").first.evaluate('el => el.textContent = "Long navigation label ".repeat(15)')
            page.locator(".menu-toggle").click()
            self.assertTrue(page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
            nav = page.locator(".site-navigation")
            self.assertTrue(nav.evaluate("el => el.scrollHeight > el.clientHeight"))
            page.locator(".menu-link").last.focus()
            self.assertGreater(nav.evaluate("el => el.scrollTop"), 0)
            page.locator(".menu-toggle").click()
            self.assert_closed(page)
            expect(page.locator(".menu-toggle")).to_be_focused()

    def test_desktop_outside_dismiss_preserves_focus(self):
        with self.open_site() as page:
            page.locator(".menu-toggle").click()
            expect(page.locator(".menu-link").first).to_be_focused()
            outside = page.locator(".theme-toggle")
            outside.focus()
            outside.click()
            self.assert_closed(page)
            expect(outside).to_be_focused()

    def test_menu_strokes_and_native_motion_preference(self):
        for width in SCREENS:
            for reduced in (True, False):
                with self.subTest(width=width, reduced=reduced), self.open_site(
                    width=width, motion="reduce" if reduced else "no-preference"
                ) as page:
                    animated = page.evaluate("""async () => {
                        const bar = document.querySelector(".menu-bar-top");
                        getComputedStyle(bar).transform;
                        document.querySelector(".menu-toggle").click();
                        const animations = bar.getAnimations();
                        await Promise.all(animations.map(a => a.finished));
                        return animations.length > 0;
                    }""")
                    self.assertEqual(animated, not reduced)
                    self.assertGreater(page.locator(".menu-bar-top").evaluate("el => new DOMMatrix(getComputedStyle(el).transform).b"), 0.7)
                    expect(page.locator(".menu-bar-middle")).to_have_css("opacity", "0")
                    page.locator(".menu-toggle").click()
                    settle(page)
                    expect(page.locator(".menu-bar-middle")).to_have_css("opacity", "1")
                    self.assert_closed(page)

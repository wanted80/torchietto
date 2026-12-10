"""Exercise keyboard, touch and focus behavior in the published navigation."""
from playwright.sync_api import expect

from browser_support import BrowserCase, SCREENS, scroll, settle


class Navigation(BrowserCase):
    def test_heading_menu_sticks_above_the_desktop_midpoint(self):
        for side, route in (("left", "about/"), ("right", "articles/tide-tables/")):
            with self.subTest(side=side), self.open_site(side, route=route, javascript=False) as page:
                menu = page.get_by_role("navigation", name="On this page")
                link = menu.get_by_role("link", name="North pier")
                expect(link).to_be_visible()
                expect(menu.locator("summary, button")).to_have_count(0)
                panel = menu.bounding_box()
                self.assertAlmostEqual(panel["y"], page.viewport_size["height"] * 0.4, delta=1)
                if side == "right":
                    cover = page.locator(".article-figure").bounding_box()
                    self.assertLess(panel["y"], cover["y"] + cover["height"])
                for direction in ("ltr", "rtl"):
                    with self.subTest(direction=direction):
                        page.evaluate("dir => document.documentElement.dir = dir", direction)
                        main = page.locator("main").bounding_box()
                        panel = menu.bounding_box()
                        expect(menu).to_be_in_viewport(ratio=1)
                        if side == "left":
                            self.assertLess(panel["x"] + panel["width"], main["x"])
                        else:
                            self.assertGreater(panel["x"], main["x"] + main["width"])

                page.evaluate("scrollBy(0, 700)")
                expect(menu).to_be_in_viewport()
                self.assertAlmostEqual(menu.bounding_box()["y"], panel["y"], delta=1)
                page.set_viewport_size({"width": 1280, "height": 600})
                self.assertAlmostEqual(menu.bounding_box()["y"], 240, delta=1)
                fragment = link.get_attribute("href")
                link.press("Enter")
                expect(page).to_have_url(self.sites[side] + route + fragment)
                heading = page.locator(fragment)
                expect(heading).to_be_focused()
                self.assertGreaterEqual(heading.bounding_box()["y"], page.locator(".site-header").bounding_box()["height"])
                page.emulate_media(media="print")
                expect(menu).to_be_hidden()

    def test_heading_menu_marks_the_current_section_while_scrolling(self):
        for side, route in (("left", "about/"), ("right", "articles/tide-tables/")):
            with self.subTest(side=side), self.open_site(side, route=route) as page:
                menu = page.get_by_role("navigation", name="On this page")
                current = menu.locator('[aria-current="location"]')
                expect(current).to_have_count(0)  # The first heading is still below the fold.
                north = menu.get_by_role("link", name="North pier")
                fragment = north.get_attribute("href")
                north.press("Enter")
                expect(current).to_have_text("North pier")
                expect(page.locator(fragment)).to_be_focused()

                page.evaluate("scrollBy(0, 300)")
                expect(current).to_have_text("North pier")
                page.evaluate("scrollTo(0, document.documentElement.scrollHeight)")
                expect(current).to_have_text("Summary")

                first = menu.get_by_role("link", name="Observations").get_attribute("href")
                page.locator(first).evaluate("heading => heading.scrollIntoView()")
                expect(current).to_have_text("Observations")
                expect(page).to_have_url(self.sites[side] + route + fragment)

                page.set_viewport_size({"width": 390, "height": 700})
                page.locator(fragment).evaluate("heading => heading.scrollIntoView()")
                page.set_viewport_size({"width": 1280, "height": 800})
                page.locator(fragment).evaluate("heading => heading.scrollIntoView()")
                expect(current).to_have_text("North pier")

    def test_heading_menu_colors_the_path_and_keeps_the_label_clear_of_the_branch(self):
        with self.open_site("right", route="articles/tide-tables/") as page:
            menu = page.get_by_role("navigation", name="On this page")
            for label, preceding in (("South pier", ["Observations", "North pier"]),
                                     ("North pier", ["Observations"])):
                link = menu.get_by_role("link", name=label)
                link.press("Enter")
                expect(link).to_have_attribute("aria-current", "location")
                accent = link.evaluate("a => getComputedStyle(a).color")
                path = menu.locator("li:not(:last-child)").evaluate_all("""(rows, accent) =>
                    rows.filter(row => getComputedStyle(row, "::before").borderInlineStartColor === accent)
                        .map(row => row.textContent.trim())""", accent)
                self.assertEqual(path, preceding)
                connector, branch_end = link.evaluate("""a => {
                    const row = a.parentElement;
                    const branch = getComputedStyle(row, "::after");
                    return [branch.borderBlockEndColor,
                            row.getBoundingClientRect().left + parseFloat(branch.left) + parseFloat(branch.width)];
                }""")
                self.assertEqual(connector, accent)
                self.assertGreater(link.bounding_box()["x"], branch_end)
                self.assertLess(link.bounding_box()["width"], menu.bounding_box()["width"])

    def test_heading_menu_preserves_a_direct_fragment_while_scroll_settles(self):
        route = "about/#page-about--south-pier"
        with self.open_site("right", route=route, width=1440, height=900) as page:
            current = page.get_by_role("navigation", name="On this page").locator('[aria-current="location"]')
            expect(current).to_have_text("South pier")
            # Reproduce the one-pixel adjustment Firefox can make after pageshow.
            page.evaluate("""async () => {
                scrollBy(0, -1);
                await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
            }""")
            expect(current).to_have_text("South pier")
            page.locator("#page-about--north-pier").evaluate("heading => heading.scrollIntoView()")
            expect(current).to_have_text("North pier")
            page.evaluate("scrollTo(0, document.documentElement.scrollHeight)")
            expect(current).to_have_text("Summary")

    def test_refresh_highlights_only_the_restored_section(self):
        article = "articles/tide-tables/"
        selector = '.heading-menu a[aria-current="location"]'
        for scenario, fragment, label in (
            ("linked heading", "#article-tide-tables--south-pier", "South pier"),
            ("scrolled away from link", "#article-tide-tables--north-pier", "Observations"),
            ("no fragment", "", "Summary"),
        ):
            with self.subTest(scenario=scenario), self.open_site("right", route=article) as page:
                if fragment:
                    page.locator(f'.heading-menu a[href="{fragment}"]').click()
                if scenario == "scrolled away from link":
                    expect(page.locator(selector)).to_have_text("North pier")
                    page.evaluate("scrollBy(0, -180)")
                elif not fragment:
                    first = page.get_by_role("heading", name="Observations").bounding_box()
                    page.set_viewport_size({"width": 1280, "height": round(first["y"] + first["height"] + 100)})
                    expect(page.locator(selector)).to_have_text("Observations")
                    page.evaluate("scrollTo(0, document.documentElement.scrollHeight)")
                expect(page.locator(selector)).to_have_text(label)
                previous_y = page.evaluate("scrollY")
                page.add_init_script("""(() => {
                    window.highlights = [];
                    new MutationObserver(records => {
                        for (const {target} of records) {
                            if (target.matches('.heading-menu a[aria-current="location"]')) {
                                highlights.push(target.textContent);
                            }
                        }
                    }).observe(document, {subtree: true, attributes: true, attributeFilter: ['aria-current']});
                })()""")

                # Let the menu render before pageshow, just as it can with a slow article cover.
                page.set_extra_http_headers({"X-Test-Slow-Cover": "1"})
                page.reload()
                page.evaluate("document.fonts.ready")
                page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")
                restored_y = page.evaluate("scrollY")
                if not fragment and restored_y == 0:
                    label = "Observations"
                elif scenario == "scrolled away from link" and abs(restored_y - previous_y) > 2:
                    # Some browsers reopen the URL's anchor instead of restoring the saved offset.
                    target = page.locator(fragment)
                    margin = target.evaluate("h => parseFloat(getComputedStyle(h).scrollMarginBlockStart)")
                    self.assertAlmostEqual(target.bounding_box()["y"], margin, delta=2)
                    label = "North pier"
                expect(page.locator(selector)).to_have_text(label)
                self.assertEqual(page.evaluate("highlights"), [label])

    def test_scrolling_through_the_footer_sections_marks_each_heading_in_order(self):
        with self.open_site("right", route="articles/tide-tables/", height=1080) as page:
            menu = page.get_by_role("navigation", name="On this page")
            # These headings are close enough to the footer that their native jumps all clamp.
            south = menu.get_by_role("link", name="South pier")
            south.click()
            current = menu.locator('[aria-current="location"]')
            expect(current).to_have_text("South pier")
            limit = page.evaluate("document.documentElement.scrollHeight - innerHeight")
            self.assertAlmostEqual(page.evaluate("scrollY"), limit, delta=1)
            start = limit - 1080
            seen = page.evaluate("""async ([start, end]) => {
                const seen = [];
                for (let y = start; y <= end; y = Math.min(y + 16, end)) {
                    scrollTo(0, y);
                    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
                    const label = document.querySelector('.heading-menu [aria-current="location"]').textContent;
                    if (seen.at(-1) !== label) seen.push(label);
                    if (y === end) break;
                }
                return seen;
            }""", [start, limit])
            self.assertEqual(seen, ["North pier", "South pier", "Harbour entrance", "Summary"])

    def test_heading_menu_tracks_anchor_jumps_when_the_whole_page_fits(self):
        with self.open_site("left", route="about/", height=12000) as page:
            menu = page.get_by_role("navigation", name="On this page")
            for label in ("Summary", "North pier", "Observations"):
                menu.get_by_role("link", name=label).press("Enter")
                expect(menu.locator('[aria-current="location"]')).to_have_text(label)
                self.assertEqual(page.evaluate("scrollY"), 0)

    def test_heading_menu_hidden_on_narrow_screens_and_touch_tablets(self):
        for width, touch in ((390, True), (1024, False), (1366, True)):
            with self.subTest(width=width), self.open_site("right", route="about/", width=width, touch=touch) as page:
                expect(page.locator(".heading-menu")).to_be_hidden()
                expect(page.get_by_role("navigation", name="On this page")).to_have_count(0)
                self.assertEqual(page.evaluate("document.documentElement.scrollWidth"), width)

    def test_heading_menu_requires_a_readable_gutter(self):
        with self.open_site("wide-shell", route="about/", javascript=False) as page:
            menu = page.get_by_role("navigation", name="On this page")
            expect(menu).to_have_count(0)
            self.assertEqual(page.evaluate("document.documentElement.scrollWidth"), 1280)
            page.set_viewport_size({"width": 1680, "height": 800})
            expect(menu).to_be_visible()
            self.assertGreaterEqual(menu.bounding_box()["width"], 160)

    def test_heading_menu_keeps_the_current_link_visible_after_a_resize(self):
        with self.open_site("right", route="soundings/#page-soundings--mar%C3%A9e-17", height=900) as page:
            menu = page.get_by_role("navigation", name="On this page")
            current = menu.locator('[aria-current="location"]')
            expect(current).to_have_text("Marée 17")
            expect(current).to_be_in_viewport(ratio=1)
            page.set_viewport_size({"width": 1280, "height": 450})
            expect(current).to_be_in_viewport(ratio=1)
            expect(current).to_have_text("Marée 17")

    def test_prose_and_cover_remain_direct_children_with_the_menu_disabled(self):
        for route, container in (("articles/tide-tables/", ".content-article"), ("about/", ".content-page")):
            with self.subTest(route=route), self.open_site(route=route) as page:
                expect(page.locator(".heading-menu-gutter")).to_have_count(0)
                expect(page.locator(f"{container} > .prose")).to_have_count(1)
                if container == ".content-article":
                    expect(page.locator(f"{container} > .article-figure")).to_have_count(1)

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

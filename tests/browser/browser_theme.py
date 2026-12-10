"""Rendered style, accessibility, media, and asset contracts for the bundled theme."""
from itertools import product
import re

from playwright.sync_api import expect

from browser_support import BrowserCase, LONG_SITENAME, SCHEMES, SCREENS, release_pointer, scroll, settle

LINK = ".menu-link:not([aria-current])"
CURRENT = ".menu-link[aria-current=page]"
GLASS = "saturate(1.4) blur(16px)"


def computed(page, selector, prop):
    return page.locator(selector).first.evaluate("(el, prop) => getComputedStyle(el).getPropertyValue(prop)", prop)


def channels(color):
    numbers = [float(n) for n in re.findall(r"[-+]?(?:\d*\.)?\d+(?:e[-+]?\d+)?", color)]
    scale = 1 if color.startswith("color(srgb ") else 255
    return [n / scale for n in numbers[:3]], numbers[3] if len(numbers) == 4 else 1


def hex_channels(hex_value):
    return [int(hex_value[i:i+2], 16) for i in (0, 2, 4)]


def rgb(hex_value):
    return "rgb(%d, %d, %d)" % tuple(hex_channels(hex_value))


def composite(color, background):
    components, alpha = channels(color)
    return [c * alpha + bg * (1 - alpha) for c, bg in zip(components, background, strict=True)]


def luminance(components):
    linear = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in components]
    return sum(v * w for v, w in zip(linear, (0.2126, 0.7152, 0.0722), strict=True))


class Theme(BrowserCase):
    def test_heading_menu_branch_weights_follow_the_current_entry(self):
        for theme in SCHEMES:
            with self.subTest(theme=theme), self.open_site("right", route="about/", theme=theme) as page:
                menu = page.get_by_role("navigation", name="On this page")
                background, _ = channels(computed(page, "html", "background-color"))

                def branch(label):
                    return menu.get_by_role("link", name=label).evaluate("""link => {
                        const style = getComputedStyle(link.parentElement, "::after");
                        return [style.borderBlockEndWidth, style.borderBlockEndColor];
                    }""")

                neutral_width, neutral_color = branch("Summary")
                self.assertEqual(neutral_width, "1px")
                for earlier, selected, upcoming in (("North pier", "South pier", "Harbour entrance"),
                                                     ("Observations", "North pier", "South pier")):
                    link = menu.get_by_role("link", name=selected)
                    link.click()
                    expect(link).to_have_attribute("aria-current", "location")
                    accent = link.evaluate("a => getComputedStyle(a).color")
                    self.assertEqual(branch(selected), ["2px", accent])
                    self.assertEqual(branch(upcoming), ["1px", neutral_color])
                    width, color = branch(earlier)
                    self.assertEqual(width, "2px")
                    for actual, ink, bg in zip(channels(color)[0], channels(accent)[0], background, strict=True):
                        self.assertAlmostEqual(actual, 0.6 * ink + 0.4 * bg, delta=1 / 255)

    def assert_fill(self, page, selector, hex_value, alpha):
        color = computed(page, selector, "background-color")
        self.assertTrue(color.startswith("color(srgb "), f"{selector}: {color}")
        actual, opacity = channels(color)
        for channel, expected in zip(actual, hex_channels(hex_value), strict=True):
            self.assertAlmostEqual(channel, expected / 255, delta=0.000001, msg=f"{selector}: {color}")
        self.assertAlmostEqual(opacity, alpha, delta=0.000001)

    def assert_contrast(self, page, selector, minimum=4.5, *, prop="color", surface=None, backdrop=1):
        fill = composite(computed(page, surface or selector, "background-color"), [backdrop] * 3)
        ink = composite(computed(page, selector, prop), fill)
        low, high = sorted([luminance(ink), luminance(fill)])
        self.assertGreaterEqual((high + 0.05) / (low + 0.05), minimum, f"{selector} {prop}")

    def test_bundled_wordmark_fits_narrow_header(self):
        with self.open_site(width=390) as page:
            wordmark = page.locator(".site-wordmark")
            expect(wordmark).to_have_css("font-size", "16px")
            expect(wordmark).to_have_css("overflow-y", "visible")
            family = computed(page, ".site-wordmark", "font-family").split(",")[0].strip('"')
            self.assertEqual(family, "Torchietto Logo")
            preload = page.locator(
                'head link[rel="preload"][as="font"][type="font/woff2"][crossorigin]'
                '[href$="/torchietto-logo.woff2"]'
            )
            expect(preload).to_have_attribute(
                "href", "/notes/assets/site/fonts/torchietto-logo/torchietto-logo.woff2"
            )
            self.assertTrue(page.evaluate("""async family => {
                await document.fonts.ready;
                return [...document.fonts].some(font =>
                    font.family.replaceAll('"', '') === family &&
                    font.status === 'loaded' && font.display === 'block'
                );
            }""", family))
            wordmark.evaluate("element => { element.textContent = 'Torchietto' }")
            for width in (320, 359):
                page.set_viewport_size({"width": width, "height": 800})
                self.assertTrue(wordmark.evaluate("""element => {
                    const text = document.createRange();
                    text.selectNodeContents(element);
                    return text.getBoundingClientRect().width <= element.getBoundingClientRect().width + 0.02;
                }"""), f"wordmark clipped at {width}px")

    def test_site_css_can_override_wordmark_font(self):
        with self.open_site("wordmark", route="about/") as page:
            family = computed(page, ".site-wordmark", "font-family")
            self.assertEqual(
                [name.strip().strip('"') for name in family.split(",")],
                ["Torchietto Logo", "serif"],
            )
            self.assertTrue(page.evaluate("""async () => {
                await document.fonts.ready;
                return [...document.fonts].some(font =>
                    font.family.replaceAll('"', '') === 'Torchietto Logo' &&
                    font.status === 'loaded' && font.display === 'swap'
                );
            }"""))

    def test_long_wordmark_clips_on_one_line_and_keeps_full_accessible_name(self):
        for width in (320, 1280):
            with self.subTest(width=width), self.open_site("long-wordmark", width=width) as page:
                expect(page.locator(".site-brand")).to_have_accessible_name(f"{LONG_SITENAME} — Home")
                wordmark = page.locator(".site-wordmark")
                expect(wordmark).to_have_css("overflow-x", "clip")
                size = wordmark.evaluate("""async element => {
                    await document.fonts.ready;
                    const lineHeight = parseFloat(getComputedStyle(element).lineHeight);
                    const wordmark = element.getBoundingClientRect();
                    const text = document.createRange();
                    text.selectNodeContents(element);
                    const menu = document.querySelector('.menu-toggle').getBoundingClientRect();
                    const theme = document.querySelector('.theme-toggle').getBoundingClientRect();
                    return {
                        lines: wordmark.height / lineHeight,
                        overflows: text.getBoundingClientRect().width > wordmark.width,
                        betweenControls: wordmark.left >= menu.right && wordmark.right <= theme.left,
                    };
                }""")
                self.assertAlmostEqual(size["lines"], 1, delta=0.02)
                self.assertTrue(size["overflows"])
                self.assertTrue(size["betweenControls"])
                self.assertTrue(page.evaluate("document.documentElement.scrollWidth <= innerWidth"))

    def test_asset_entries_and_theme_override(self):
        for variant in ("default", "assets"):
            with self.subTest(variant=variant), self.open_site(variant) as page:
                expect(page.locator("main .featured-article h2")).to_have_text("Tides <today>")
                self.assertEqual(page.locator(".article-figure img").evaluate("img => img.complete && img.naturalWidth"), 1280)
                page.goto("articles/")
                expect(page.locator(".article-list h2")).to_have_text("Tides <today>")
                if variant == "assets":
                    card = page.locator(".custom-card")
                    expect(card).to_have_count(1)
                    expect(card).to_have_css("border-top-width", "3px")
                    expect(page.locator("body")).to_have_attribute("data-module", "loaded")
                    self.assertIn("/notes/assets/build/", computed(page, ".custom-card", "background-image"))
                    page.wait_for_function("performance.getEntriesByType('resource').some(r => r.name.endsWith('/images/card.svg'))")

    def test_markdown_image_loads_and_fits_the_prose_on_both_routes(self):
        for route in ("./", "articles/tide-tables/"):
            with self.subTest(route=route), self.open_site(route=route, width=390) as page:
                image = page.get_by_role("img", name="Tide chart", exact=True)
                expect(image).to_have_attribute("src", "/notes/articles/tide-tables/cover.webp")
                link = page.get_by_role("link", name="Tide chart", exact=True)
                expect(link).to_have_attribute("href", "/notes/about/")
                frame = page.locator("figure.prose-media", has=image)
                expect(frame).to_have_css("border-radius", "12px")
                link.focus()
                expect(frame).to_have_css("outline-style", "solid")
                self.assertEqual(image.evaluate("img => img.complete && img.naturalWidth"), 1280)
                self.assertTrue(image.evaluate(
                    "img => img.getBoundingClientRect().width <= img.closest('.prose').clientWidth"
                ))

    def test_markdown_components_reflow_and_keep_their_semantics_in_both_themes(self):
        for width, theme in product(SCREENS, SCHEMES):
            with self.subTest(width=width, theme=theme), self.open_site(width=width, theme=theme) as page:
                quote = page.locator(".prose blockquote")
                expect(quote.locator("br")).to_have_count(1)
                expect(quote).to_have_css("border-inline-start-style", "solid")
                checks = page.locator(".prose ul").first.get_by_role("checkbox")
                expect(checks.first).to_be_disabled()
                expect(checks.first).to_be_checked()
                expect(checks.last).not_to_be_checked()
                expect(page.locator(".prose li ul")).to_contain_text("Check the station notes.")

                table = page.locator(".prose-table").first
                expect(table.get_by_role("columnheader")).to_have_count(4)
                expect(table.get_by_role("cell", name="2.4 m")).to_have_css("text-align", "right")
                expect(table).to_have_css("border-radius", "12px")
                expect(table).to_have_attribute("tabindex", "0")
                self.assertEqual(table.evaluate("el => el.scrollWidth > el.clientWidth"), width == 390)
                diagram = page.get_by_role("img", name="Publication flow", exact=True)
                expect(diagram).to_be_visible()
                self.assertGreater(diagram.evaluate("img => img.getBoundingClientRect().width"), 250)
                self.assertTrue(page.evaluate("document.documentElement.scrollWidth <= innerWidth"))

    def test_ordered_tasks_keep_native_list_numbering(self):
        with self.open_site() as page:
            ordered = page.locator(".prose ol")
            expect(ordered).to_have_attribute("start", "4")
            task = ordered.locator("li.prose-task")
            expect(task).to_have_css("display", "list-item")
            expect(task).to_have_css("list-style-type", "decimal")
            expect(task.get_by_role("checkbox")).to_be_checked()

    def test_wide_markdown_tables_fit_the_printable_column(self):
        with self.open_site(width=900) as page:
            table = page.locator(".prose-table").last
            expect(table.get_by_role("columnheader")).to_have_count(10)
            self.assertTrue(table.evaluate("el => el.scrollWidth > el.clientWidth"))
            page.emulate_media(media="print")
            expect(table).to_have_css("overflow-x", "visible")
            self.assertTrue(table.evaluate("""el =>
                el.querySelector('table').getBoundingClientRect().width <= el.clientWidth + 1
            """))

    def test_forced_colors_use_native_task_checkboxes(self):
        if self.browser.browser_type.name != "chromium":
            self.skipTest("Forced colors are verified with Chromium")
        with self.open_site() as page:
            page.emulate_media(forced_colors="active")
            checked = page.get_by_role("checkbox").first
            expect(checked).to_be_checked()
            expect(checked).to_have_css("appearance", "auto")
            self.assertEqual(checked.evaluate("el => getComputedStyle(el, '::before').content"), "none")

    def test_escaped_descendant_selectors(self):
        with self.open_site("escaped") as page:
            page.evaluate("""() => {
                const parent = document.createElement('div');
                parent.className = 'foo,';
                const child = document.createElement('span');
                child.className = 'bar'; child.id = 'descendant';
                parent.append(child);
                const sibling = document.createElement('div');
                sibling.className = 'foo, bar'; sibling.id = 'same-element';
                document.body.append(parent, sibling);
            }""")
            expect(page.locator("#descendant")).to_have_css("color", rgb("ff0000"))
            expect(page.locator("#same-element")).to_have_css("color", computed(page, "body", "color"))

    def test_custom_tokens_accessibility_touch_and_print(self):
        for width, theme in product(SCREENS, SCHEMES):
            mobile, light = width == 390, theme == "light"
            with self.subTest(width=width, theme=theme), self.open_site(
                "tokens", route="about/", width=width, touch=mobile, theme=theme
            ) as page:
                expect(page.locator("html")).to_have_attribute("data-theme", theme)
                expect(page.locator(".site-header")).to_have_css("background-color", rgb("fafafa" if light else "101010"))
                scroll(page)
                page.locator(".menu-toggle").click()
                expect(page.locator("dialog:modal")).to_have_count(int(mobile))
                expect(page.locator("nav:popover-open")).to_have_count(int(not mobile))
                for selector, day, night, alpha in [
                    (".site-header", "ddeeff", "223344", 0.5), (".site-navigation", "eeeeff", "112233", 1),
                    (".menu-toggle", "ccddee", "334455", 1), (LINK, "ddddff", "223355", 1)
                ]:
                    self.assert_fill(page, selector, day if light else night, alpha)
                on_accent = rgb("ffffff" if light else "000000")
                expect(page.locator(CURRENT)).to_have_css("color", on_accent)
                for selector in (".site-header", ".site-navigation", ".site-main"):
                    expect(page.locator(selector)).to_have_css("box-shadow", "none")
                for selector, radius in [
                    (".menu-toggle", "4px"), (LINK, "4px"), (".site-navigation", "20px"),
                    (".prose pre", "20px"), (".site-main", "0px" if mobile else "20px")
                ]:
                    expect(page.locator(selector).first).to_have_css("border-top-left-radius", radius)
                expect(page.locator(".site-header")).to_have_css("border-bottom-left-radius", "20px")
                expect(page.locator(".site-header")).to_have_css("transition-duration", "0s")
                self.assertTrue(page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
                for selector in (".site-main", LINK, CURRENT):
                    self.assert_contrast(page, selector)
                page.keyboard.press("Tab")
                link = page.locator(LINK).first
                link.focus()
                self.assertTrue(link.evaluate("el => el.matches(':focus-visible')"))
                self.assert_contrast(page, LINK, 3, prop="outline-color", surface=".site-navigation")
                expect(page.locator(".skip-link")).to_have_css("color", on_accent)
                link.hover()
                if mobile:
                    page.mouse.down()
                    self.assertTrue(link.evaluate("el => el.matches(':active')"))
                expect(link).to_have_css("background-color", rgb("003399" if light else "aaccff"))
                expect(link).to_have_css("color", on_accent)
                if mobile:
                    release_pointer(page)
                    link.evaluate("el => el.addEventListener('click', e => {e.preventDefault(); window.linkTapped = true}, {once:true})")
                    link.tap()
                    self.assertTrue(page.evaluate("window.linkTapped"))
                page.emulate_media(media="print")
                self.assertTrue(page.evaluate("matchMedia('print').matches"))
                expect(page.locator("body")).to_have_css("color", rgb("111111"))
                expect(page.locator(".site-navigation")).to_have_css("display", "none")
                expect(page.locator(".site-main")).to_have_css("box-shadow", "none")
                self.assertEqual(page.evaluate("getComputedStyle(document.body, '::selection').color"), rgb("ffffff"))
                page.emulate_media(media="screen")
                page.goto("./")
                expect(page.locator(".tag-count").first).to_have_css("color", on_accent)
                self.assertEqual(page.evaluate("getComputedStyle(document.body, '::selection').color"), on_accent)
                button = page.locator(".theme-toggle")
                button.hover()
                if mobile:
                    page.mouse.down()
                    self.assertTrue(button.evaluate("el => el.matches(':active')"))
                self.assert_fill(page, ".theme-toggle", "ccddee" if light else "334455", 1)
                expect(button).to_have_css("backdrop-filter", "none")
                if mobile:
                    release_pointer(page)
                    button.tap()
                    expect(page.locator("html")).to_have_attribute("data-theme", "dark" if light else "light")
                else:
                    tag = page.locator(".tag-grid a").first
                    tag.hover()
                    expect(tag).to_have_css("color", on_accent)
                    expect(tag.locator(".tag-count")).to_have_css("background-color", rgb("eeeeee" if light else "202020"))
                    self.assert_contrast(page, ".tag-grid a")

    def test_theme_selection_and_opaque_css_fallback(self):
        for variant, theme in product(("default", "glass"), SCHEMES):
            custom, light = variant == "glass", theme == "light"
            with self.subTest(variant=variant, theme=theme), self.open_site(variant, theme=theme, motion="no-preference") as page:
                background = rgb("f7f1e8" if light else "08090a")
                expect(page.locator("body")).to_have_css("background-color", background)
                expect(page.locator(".site-header")).to_have_css("transition-duration", "0.18s, 0.18s")
                scroll(page)
                page.locator(".menu-toggle").click()
                settle(page)
                header = ("ddeeff" if light else "223344") if custom else ("fffaf2" if light else "0e1114")
                navigation = ("ffffff" if light else "111827") if custom else header
                control = ("edf2fa" if light else "1b293e") if custom else ("eee3d8" if light else "171d22")
                self.assert_fill(page, ".site-header", header, 0.82)
                self.assert_fill(page, ".site-navigation", navigation, 0.82)
                self.assert_fill(page, LINK, control, 0.9)
                expect(page.locator(".site-navigation")).to_have_css("backdrop-filter", GLASS)
                for selector in (".menu-toggle", LINK):
                    expect(page.locator(selector).first).to_have_css("backdrop-filter", "none")
                for selector in (".site-header", ".site-navigation", ".site-main"):
                    self.assertEqual(computed(page, selector, "box-shadow") == "none", custom)
                page.locator(".theme-toggle").click()
                other = "dark" if light else "light"
                expect(page.locator("html")).to_have_attribute("data-theme", other)
                self.assertEqual(page.evaluate("localStorage.getItem('torchietto-theme')"), other)
                page.reload()
                expect(page.locator("html")).to_have_attribute("data-theme", other)
                page.locator("html").evaluate("el => el.removeAttribute('data-theme')")
                expect(page.locator("body")).to_have_css("background-color", background)
                scroll(page)
                page.locator(".menu-toggle").click()
                # Remove only the two installed @supports enhancements in memory.
                # This measures the opaque base rules without rewriting preferences.
                removed = page.evaluate("""() => {
                    const sheet = [...document.styleSheets].find(s => s.href?.includes('/theme.'));
                    function strip(group) {
                        let count = 0;
                        for (let i = group.cssRules.length - 1; i >= 0; i--) {
                            const rule = group.cssRules[i];
                            if (rule instanceof CSSSupportsRule && rule.conditionText.includes('backdrop-filter')) {
                                group.deleteRule(i); count++;
                            } else if (rule.cssRules) count += strip(rule);
                        }
                        return count;
                    }
                    return strip(sheet);
                }""")
                self.assertEqual(removed, 2)
                settle(page)
                for selector in (".site-header", ".site-navigation", ".menu-toggle", LINK):
                    expect(page.locator(selector).first).to_have_css("backdrop-filter", "none")
                expect(page.locator(".site-header")).to_have_css("background-color", rgb(header))
                expect(page.locator(".site-navigation")).to_have_css("background-color", rgb(navigation))
                if custom:
                    expect(page.locator(".menu-toggle")).to_have_css("background-color", rgb("ccddee" if light else "334455"))
                    expect(page.locator(LINK).first).to_have_css("background-color", rgb(control))
                for selector in (".site-header", ".site-navigation", ".site-main"):
                    self.assertEqual(computed(page, selector, "box-shadow") == "none", custom)

    def test_override_layer_wins_during_interaction(self):
        for width in SCREENS:
            mobile = width == 390
            with self.subTest(width=width), self.open_site("classes", width=width, touch=mobile) as page:
                scroll(page)
                page.locator(".menu-toggle").click()
                link = page.locator(".menu-link").first
                link.hover()
                if mobile:
                    page.mouse.down()
                    self.assertTrue(link.evaluate("el => el.matches(':active')"))
                for selector in (".site-header", ".site-navigation"):
                    expect(page.locator(selector)).to_have_css("background-color", rgb("14283c"))
                for selector in (".menu-toggle", ".menu-link"):
                    expect(page.locator(selector).first).to_have_css("background-color", rgb("46505a"))
                expect(page.locator(".site-main")).to_have_css("border-radius", "9px")
                expect(link).to_have_css("transition-duration", "0s")
                if mobile:
                    release_pointer(page)

    def test_browser_color_before_dom_content_loaded_and_after_reload(self):
        for variant, theme in product(("default", "color"), SCHEMES):
            with self.subTest(variant=variant, theme=theme), self.open_site(variant, theme=theme, slow_css=True) as page:
                light, dark = ("faf0e6", "0a141e") if variant == "color" else ("f7f1e8", "08090a")
                first, other = (rgb(light), rgb(dark)) if theme == "light" else (rgb(dark), rgb(light))
                def initial(color):
                    return {"state": "interactive", "color": color, "background": color}
                self.assertEqual(page.evaluate("window.initialTheme"), initial(first))
                expect(page.locator(".site-footer-row")).to_have_text("Generated and published with love by Torchietto.")
                expect(page.locator(".site-footer-heart")).to_have_attribute("aria-hidden", "true")
                page.locator(".theme-toggle").click()
                expect(page.locator("meta[name=theme-color]")).to_have_attribute("content", other)
                page.reload()
                self.assertEqual(page.evaluate("window.initialTheme"), initial(other))

    def test_native_reduced_transparency(self):
        if self.browser.browser_type.name != "chromium":
            self.skipTest("Native reduced-transparency emulation requires Chromium CDP")
        for width, theme in product(SCREENS, SCHEMES):
            with self.subTest(width=width, theme=theme), self.open_site(
                "transparency", width=width, theme=theme, touch=width == 390
            ) as page:
                scroll(page)
                page.locator(".menu-toggle").click()
                session = page.context.new_cdp_session(page)
                session.send("Emulation.setEmulatedMedia", {"media": "screen", "features": [
                    {"name":"prefers-reduced-transparency", "value":"reduce"},
                    {"name":"prefers-reduced-motion", "value":"reduce"},
                    {"name":"prefers-color-scheme", "value":theme},
                ]})
                self.assertTrue(page.evaluate("matchMedia('(prefers-reduced-transparency: reduce)').matches"))
                for selector, day, night in [
                    (".menu-toggle", "eee3d8", "171d22"), (LINK, "eee3d8", "171d22"),
                    (".site-header", "ddeeff", "223344"), (".site-navigation", "eeeeff", "112233")
                ]:
                    element = page.locator(selector).first
                    expect(element).to_have_css("backdrop-filter", "none")
                    expect(element).to_have_css("background-color", rgb(day if theme == "light" else night))

    def test_glass_contrast_over_extreme_backdrops(self):
        for width, theme in product(SCREENS, SCHEMES):
            with self.subTest(width=width, theme=theme), self.open_site(
                route="about/", width=width, theme=theme, touch=width == 390
            ) as page:
                scroll(page)
                page.locator(".menu-toggle").click()
                for selector in (".site-header", ".site-navigation"):
                    expect(page.locator(selector)).to_have_css("backdrop-filter", GLASS)
                for selector in (".menu-toggle", LINK):
                    self.assert_fill(page, selector, "eee3d8" if theme == "light" else "171d22", 0.9)
                for selector in (".menu-toggle", LINK, CURRENT):
                    expect(page.locator(selector).first).to_have_css("backdrop-filter", "none")
                    for backdrop in (0, 1):
                        self.assert_contrast(page, selector, backdrop=backdrop)

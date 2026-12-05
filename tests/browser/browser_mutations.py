"""Verify that passing browser tests detect edits to the script in the temporary publication."""
import unittest

from browser_navigation import Navigation
from browser_theme import Theme


def check_mutations(browser, sites, published):
    script, = (published / "assets").glob("theme.*.js")
    original = script.read_bytes()
    cases = (
        (Navigation, "test_keyboard_focus_and_scroll_at_breakpoint",
         b'button.setAttribute("aria-expanded", String(open))',
         b'button.setAttribute("aria-expanded", "false")', "aria-expanded"),
        (Theme, "test_theme_selection_and_opaque_css_fallback",
         b"storage.setItem(storageKey, theme)", b"storage.removeItem(storageKey)", "localStorage"),
    )
    for suite, name, before, replacement, assertion in cases:
        if original.count(before) != 1:
            raise AssertionError(f"{name}: expected one mutation point in {script.name}")
        test = suite(name)
        test.browser = browser
        test.sites = sites
        result = unittest.TestResult()
        result.failfast = True
        try:
            script.write_bytes(original.replace(before, replacement))
            test.run(result)
        finally:
            script.write_bytes(original)
        if result.errors or len(result.failures) != 1 or assertion not in result.failures[0][1]:
            raise AssertionError(f"{name}: expected the {assertion} assertion to fail: {result.errors + result.failures}")
        print(f"Detected browser mutation with {name}", flush=True)

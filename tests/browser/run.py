"""Run the browser regressions serially against isolated, locally published sites."""
import argparse
from pathlib import Path
import sys
import unittest

from playwright.sync_api import sync_playwright

from browser_navigation import Navigation
from browser_mutations import check_mutations
from browser_preview import PreviewReload
from browser_support import publications
from browser_theme import Theme


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    engines = ("chromium", "firefox", "webkit")
    parser.add_argument("--engine", choices=engines, help="run one engine locally")
    args = parser.parse_args()
    passed = True
    with publications(args.binary.resolve()) as (sites, published), sync_playwright() as pw:
        for engine in ([args.engine] if args.engine else engines):
            print(f"\nRunning {engine}", flush=True)
            with getattr(pw, engine).launch() as browser:
                suite = unittest.TestSuite()
                for case in (Navigation, Theme, PreviewReload):
                    for test in unittest.defaultTestLoader.loadTestsFromTestCase(case):
                        test.browser = browser
                        test.sites = sites
                        test.binary = args.binary.resolve()
                        suite.addTest(test)
                result = unittest.TextTestRunner(verbosity=2).run(suite)
                passed = passed and result.wasSuccessful()
                if engine == "chromium" and result.wasSuccessful():
                    check_mutations(browser, sites, published)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())

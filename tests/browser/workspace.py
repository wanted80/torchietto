"""Create the shared journal fixture for a browser session."""
from pathlib import Path
import shutil
import subprocess

TESTS = Path(__file__).resolve().parents[1]
FIXTURES = TESTS / "fixtures"


def create_site(binary, root):
    root.mkdir(parents=True, exist_ok=True)
    subprocess.run([binary, "init"], cwd=root, check=True, stdout=subprocess.DEVNULL)
    shutil.copytree(FIXTURES / "journal", root, dirs_exist_ok=True)
    cover = TESTS.parent / "demo/content/articles/2026/08/26/welcome/cover.webp"
    shutil.copyfile(cover, root / "content/articles/2026/09/10/tide-tables/cover.webp")

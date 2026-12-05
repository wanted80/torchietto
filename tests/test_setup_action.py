"""Exercise the setup action's installer with the archive built for this runner."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.setup_action import install_release, release_version


ROOT = Path(__file__).resolve().parents[1]


class SetupActionTest(unittest.TestCase):
    def setUp(self):
        self.version = release_version(ROOT)
        self.runner_os = os.environ["RUNNER_OS"]
        self.runner_arch = os.environ["RUNNER_ARCH"]
        self.extension = "zip" if self.runner_os == "Windows" else "tar.gz"
        self.archive_name = f"torchietto-v{self.version}-{os.environ['TARGET']}.{self.extension}"
        self.asset_url = (
            f"https://github.com/wanted80/torchietto/releases/download/v{self.version}/{self.archive_name}"
        )
        self.downloads = []
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.runner_temp = Path(temp.name)

    def download_from_archive_job(self, url, destination):
        self.assertIn(url, [self.asset_url, f"{self.asset_url}.sha256"])
        name = url.rsplit("/", 1)[-1]
        self.assertEqual(destination.name, name)
        self.downloads.append(url)
        shutil.copyfile(ROOT / "target" / "archives" / name, destination)

    def install(self, download):
        return install_release(self.version, self.runner_os, self.runner_arch, self.runner_temp, download)

    def test_installs_exact_release_from_the_runner_archive(self):
        bin_directory = self.install(self.download_from_archive_job)
        binary_name = "torchietto.exe" if self.runner_os == "Windows" else "torchietto"
        self.assertEqual(list(bin_directory.iterdir()), [bin_directory / binary_name])
        self.assertEqual(self.downloads, [self.asset_url, f"{self.asset_url}.sha256"])
        self.assertEqual(list(self.runner_temp.iterdir()), [bin_directory])

    def test_rejects_a_modified_archive(self):
        def download(url, destination):
            self.download_from_archive_job(url, destination)
            if url == self.asset_url:
                with destination.open("ab") as archive:
                    archive.write(b"changed")

        with self.assertRaisesRegex(ValueError, "SHA-256 verification failed"):
            self.install(download)
        self.assertEqual(list(self.runner_temp.iterdir()), [])

    def test_rejects_an_executable_with_the_wrong_version(self):
        wrong_version = subprocess.CompletedProcess([], 0, stdout="Torchietto 0.0.0\n")
        with patch("tools.setup_action.subprocess.run", return_value=wrong_version):
            with self.assertRaisesRegex(ValueError, "Expected Torchietto"):
                self.install(self.download_from_archive_job)
        self.assertEqual(list(self.runner_temp.iterdir()), [])

    def test_rejects_unsupported_runners_before_downloading(self):
        with self.assertRaisesRegex(ValueError, "Unsupported runner"):
            install_release(self.version, "Linux", "X86", self.runner_temp, self.download_from_archive_job)
        self.assertEqual(self.downloads, [])


if __name__ == "__main__":
    unittest.main()

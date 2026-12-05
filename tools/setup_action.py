"""Install the native executable for the action ref's stable release."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path
from urllib.request import Request, urlopen


ARCHITECTURES = {"X64": "x86_64", "ARM64": "aarch64"}
PLATFORMS = {
    "Linux": ("unknown-linux-musl", "tar.gz", "torchietto"),
    "macOS": ("apple-darwin", "tar.gz", "torchietto"),
    "Windows": ("pc-windows-msvc", "zip", "torchietto.exe"),
}


def release_version(root):
    manifest = json.loads((root / ".release-please-manifest.json").read_text(encoding="utf-8"))
    version = manifest["."]
    if not isinstance(version, str) or not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:[.](?:0|[1-9][0-9]*)){2}", version):
        raise ValueError(f"Expected a stable Torchietto release version, got {version!r}")
    return version


def download_release_file(url, destination):
    request = Request(url, headers={"User-Agent": "Torchietto setup action"})
    with urlopen(request, timeout=60) as response, destination.open("wb") as file:
        shutil.copyfileobj(response, file)


def extract_executable(archive, executable, extension):
    with executable.open("wb") as destination:
        if extension == "zip":
            with zipfile.ZipFile(archive) as zip_archive, zip_archive.open(executable.name) as source:
                shutil.copyfileobj(source, destination)
        else:
            with tarfile.open(archive, "r:gz") as tar_archive:
                member = tar_archive.getmember(executable.name)
                if not member.isfile():
                    raise ValueError(f"{archive.name} has no regular {executable.name} file")
                with tar_archive.extractfile(member) as source:
                    shutil.copyfileobj(source, destination)


def install_release(version, runner_os, runner_arch, runner_temp, download=download_release_file):
    if runner_os not in PLATFORMS or runner_arch not in ARCHITECTURES:
        raise ValueError(f"Unsupported runner: {runner_os} {runner_arch}")

    platform, extension, binary_name = PLATFORMS[runner_os]
    release = f"v{version}"
    filename = f"torchietto-{release}-{ARCHITECTURES[runner_arch]}-{platform}.{extension}"
    url = f"https://github.com/wanted80/torchietto/releases/download/{release}/{filename}"

    with tempfile.TemporaryDirectory(prefix="torchietto-download-", dir=runner_temp) as downloads:
        directory = Path(downloads)
        archive = directory / filename
        checksum = directory / f"{filename}.sha256"
        download(url, archive)
        download(f"{url}.sha256", checksum)

        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        if checksum.read_text(encoding="ascii").split() != [digest, filename]:
            raise ValueError(f"SHA-256 verification failed for {filename}")

        executable = directory / binary_name
        extract_executable(archive, executable, extension)
        executable.chmod(0o755)
        result = subprocess.run([executable, "--version"], check=True, capture_output=True, text=True, timeout=15)
        if result.stdout.strip() != f"Torchietto {version}":
            raise ValueError(f"Expected Torchietto {version}, got {result.stdout.strip()!r}")

        bin_directory = Path(tempfile.mkdtemp(prefix="torchietto-bin-", dir=runner_temp))
        executable.replace(bin_directory / binary_name)
        return bin_directory


def main():
    try:
        version = release_version(Path(__file__).resolve().parents[1])
        bin_directory = install_release(
            version, os.environ["RUNNER_OS"], os.environ["RUNNER_ARCH"], Path(os.environ["RUNNER_TEMP"])
        )
        with Path(os.environ["GITHUB_PATH"]).open("a", encoding="utf-8") as file:
            print(bin_directory, file=file)
        with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as file:
            print(f"version={version}", file=file)
    except (OSError, ValueError, KeyError, tarfile.TarError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        raise SystemExit(f"Torchietto setup failed: {error}") from None
    print(f"Installed Torchietto {version}")


if __name__ == "__main__":
    main()

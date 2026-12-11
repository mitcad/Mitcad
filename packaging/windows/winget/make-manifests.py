#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Write MitCad's winget manifests for one release (mitcad#3301).

The three files of winget's multi-file manifest (version, default locale,
installer) come from the templates beside this script and go into
<out>/manifests/m/MitCad/MitCad/<version>/, the layout of the winget
package repository. Submitting them there is the owner's step
(docs/development.md#winget).

    python3 make-manifests.py --version 0.86.0 --installer mitcad-0.86.0-windows-x64.exe --out build/winget
    python3 make-manifests.py --version 0.86.0 --sha256 <64 hex digits> --out build/winget

The installer's address defaults to the GitHub release's asset
(cmake/Packaging.cmake's MITCAD_RELEASE_URL and installer name). Standard
library only.
"""
import argparse
import datetime
import hashlib
import pathlib
import re
import string
import sys

IDENTIFIER = "MitCad.MitCad"
MANIFEST_VERSION = "1.10.0"
RELEASE_URL = "https://github.com/mitcad/Mitcad/releases"
TEMPLATES = {
    "MitCad.MitCad.yaml": "MitCad.MitCad.yaml.in",
    "MitCad.MitCad.locale.en-US.yaml": "MitCad.MitCad.locale.en-US.yaml.in",
    "MitCad.MitCad.installer.yaml": "MitCad.MitCad.installer.yaml.in",
}
HERE = pathlib.Path(__file__).resolve().parent


class ManifestError(ValueError):
    """A value the manifests cannot carry."""


def installer_url(version, base=RELEASE_URL):
    """The GitHub release's installer asset of the version."""
    return f"{base}/download/v{version}/mitcad-{version}-windows-x64.exe"


def notes_url(version, base=RELEASE_URL):
    """The GitHub release's page of the version."""
    return f"{base}/tag/v{version}"


def file_sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def check_values(version, sha256, url, release_date):
    """The values as the manifests carry them, or ManifestError."""
    # Stable releases only: winget has no pre-release channel, and the
    # updater's stable channel skips them too (docs/updates.md).
    if not re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version):
        raise ManifestError(f"not a stable release version (X.Y.Z): {version!r}")
    if not re.fullmatch(r"[0-9A-Fa-f]{64}", sha256 or ""):
        raise ManifestError(f"not a SHA-256 (64 hex digits): {sha256!r}")
    if not re.fullmatch(r"https://[^\s]+", url):
        raise ManifestError(f"not an https address: {url!r}")
    try:
        datetime.date.fromisoformat(release_date)
    except ValueError:
        raise ManifestError(f"not a date (YYYY-MM-DD): {release_date!r}") from None
    return {
        "identifier": IDENTIFIER,
        "manifest_version": MANIFEST_VERSION,
        "version": version,
        "sha256": sha256.upper(),
        "url": url,
        "notes_url": notes_url(version),
        "release_date": release_date,
    }


def render(template_text, values):
    """A template with its values; its own comment lines (##) left out."""
    lines = [line for line in template_text.splitlines() if not line.startswith("##")]
    return string.Template("\n".join(lines) + "\n").substitute(values)


def make_manifests(version, sha256, out, url=None, release_date=None, templates=HERE):
    """Writes the three manifests; returns their paths."""
    values = check_values(
        version,
        sha256,
        url or installer_url(version),
        release_date or datetime.date.today().isoformat(),
    )
    folder = pathlib.Path(out) / "manifests" / "m" / "MitCad" / "MitCad" / version
    folder.mkdir(parents=True, exist_ok=True)
    written = []
    for name, template in TEMPLATES.items():
        text = render((pathlib.Path(templates) / template).read_text(encoding="utf-8"), values)
        path = folder / name
        # winget's manifests are UTF-8 with LF line ends.
        path.write_bytes(text.encode("utf-8"))
        written.append(path)
    return written


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--version", required=True, help="the release's version, X.Y.Z")
    digest = parser.add_mutually_exclusive_group(required=True)
    digest.add_argument("--sha256", help="the installer's SHA-256")
    digest.add_argument("--installer", help="the installer file, hashed here")
    parser.add_argument("--url", help="the installer's address (default: the GitHub release's asset)")
    parser.add_argument("--release-date", help="YYYY-MM-DD (default: today)")
    parser.add_argument("--out", required=True, help="the folder to write manifests/m/MitCad/MitCad/<version>/ in")
    args = parser.parse_args(argv)
    sha256 = args.sha256 if args.sha256 is not None else file_sha256(args.installer)
    try:
        paths = make_manifests(args.version, sha256, args.out, args.url, args.release_date)
    except ManifestError as error:
        print(f"make-manifests: {error}", file=sys.stderr)
        return 2
    for path in paths:
        print(path)
    return 0


if __name__ == "__main__":
    sys.exit(main())

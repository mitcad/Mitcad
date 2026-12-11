# SPDX-License-Identifier: MIT
"""Tests of make-manifests.py (mitcad#3301): the ctest repo.winget-manifests."""
import importlib.util
import io
import pathlib
import re
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

HERE = pathlib.Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("make_manifests", HERE / "make-manifests.py")
mm = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mm)

SHA = "0123456789abcdef" * 4


def fields(text):
    """The top-level "key: value" lines of a manifest."""
    found = {}
    for line in text.splitlines():
        match = re.match(r"([A-Za-z]+): (.+)$", line)
        if match:
            found.setdefault(match.group(1), match.group(2))
    return found


class MakeManifestsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.out = pathlib.Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def make(self, **kwargs):
        args = {"version": "0.86.0", "sha256": SHA, "out": self.out, "release_date": "2026-12-10"}
        args.update(kwargs)
        paths = mm.make_manifests(**args)
        return {path.name: path.read_bytes().decode("utf-8") for path in paths}

    def test_writes_the_three_manifests_in_the_repository_layout(self):
        texts = self.make()
        folder = self.out / "manifests" / "m" / "MitCad" / "MitCad" / "0.86.0"
        self.assertEqual(
            sorted(p.name for p in folder.iterdir()),
            ["MitCad.MitCad.installer.yaml", "MitCad.MitCad.locale.en-US.yaml", "MitCad.MitCad.yaml"],
        )
        kinds = {name: fields(text)["ManifestType"] for name, text in texts.items()}
        self.assertEqual(
            kinds,
            {
                "MitCad.MitCad.yaml": "version",
                "MitCad.MitCad.locale.en-US.yaml": "defaultLocale",
                "MitCad.MitCad.installer.yaml": "installer",
            },
        )
        for name, text in texts.items():
            with self.subTest(name=name):
                self.assertNotIn("\r", text)
                self.assertNotIn("##", text)
                self.assertNotIn("${", text)
                self.assertNotIn("SPDX", text)
                values = fields(text)
                self.assertEqual(values["PackageIdentifier"], "MitCad.MitCad")
                self.assertEqual(values["PackageVersion"], "0.86.0")
                self.assertEqual(values["ManifestVersion"], mm.MANIFEST_VERSION)
                kind = values["ManifestType"]
                self.assertIn(
                    f"$schema=https://aka.ms/winget-manifest.{kind}.{mm.MANIFEST_VERSION}.schema.json", text
                )

    def test_installer_manifest_matches_the_nsis_installer(self):
        text = self.make()["MitCad.MitCad.installer.yaml"]
        values = fields(text)
        self.assertEqual(values["InstallerType"], "nullsoft")
        # The uninstall entry's key the NSIS template writes, so that
        # winget finds an installation made by the installer or the updater.
        self.assertEqual(values["ProductCode"], "Mitcad")
        self.assertIn("  ProductCode: Mitcad\n", text)
        self.assertIn("  DisplayVersion: 0.86.0\n", text)
        self.assertIn("- DisplayName: MitCad 0.86.0\n", text)
        self.assertIn("  Publisher: MitCad developers\n", text)
        self.assertEqual(values["ReleaseDate"], "2026-12-10")
        url = "https://github.com/mitcad/Mitcad/releases/download/v0.86.0/mitcad-0.86.0-windows-x64.exe"
        installers = text.split("\nInstallers:\n", 1)[1].split("\nManifestType:", 1)[0]
        entries = installers.split("\n- ")
        self.assertEqual(len(entries), 2)
        user, machine = entries
        self.assertIn("Scope: user", user)
        self.assertIn("Custom: /CurrentUser", user)
        self.assertNotIn("ElevationRequirement", user)
        self.assertIn("Scope: machine", machine)
        self.assertIn("Custom: /AllUsers", machine)
        self.assertIn("ElevationRequirement: elevatesSelf", machine)
        for entry in entries:
            self.assertIn(f"InstallerUrl: {url}", entry)
            self.assertIn(f"InstallerSha256: {SHA.upper()}", entry)

    def test_switches_exist_in_the_nsis_template(self):
        nsis = (HERE.parent / "NSIS.template.in").read_text(encoding="utf-8")
        for switch in ("/AllUsers", "/CurrentUser"):
            self.assertIn(f'Push "{switch}"', nsis)
        self.assertIn(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\@CPACK_PACKAGE_INSTALL_REGISTRY_KEY@", nsis)
        packaging = (HERE.parents[2] / "cmake" / "Packaging.cmake").read_text(encoding="utf-8")
        self.assertIn('set(CPACK_PACKAGE_INSTALL_DIRECTORY "Mitcad")', packaging)
        self.assertNotIn("set(CPACK_PACKAGE_INSTALL_REGISTRY_KEY", packaging)
        self.assertIn('set(CPACK_PACKAGE_VENDOR "MitCad developers")', packaging)
        self.assertIn('"mitcad-${MITCAD_VERSION_TEXT}-windows-x64"', packaging)

    def test_locale_manifest(self):
        values = fields(self.make()["MitCad.MitCad.locale.en-US.yaml"])
        self.assertEqual(values["PackageName"], "MitCad")
        self.assertEqual(values["Publisher"], "MitCad developers")
        self.assertEqual(values["License"], "MIT")
        self.assertEqual(values["PackageUrl"], "https://mitcad.org")
        self.assertEqual(values["ReleaseNotesUrl"], "https://github.com/mitcad/Mitcad/releases/tag/v0.86.0")

    def test_url_given(self):
        text = self.make(url="https://example.org/m.exe")["MitCad.MitCad.installer.yaml"]
        self.assertEqual(text.count("InstallerUrl: https://example.org/m.exe"), 2)

    def test_refuses_bad_values(self):
        for kwargs in (
            {"version": "0.86.0-rc1"},
            {"version": "0.86"},
            {"version": "v0.86.0"},
            {"sha256": "abc"},
            {"sha256": "g" * 64},
            {"url": "http://example.org/m.exe"},
            {"release_date": "10.12.2026"},
        ):
            with self.subTest(**kwargs):
                with self.assertRaises(mm.ManifestError):
                    self.make(**kwargs)
        self.assertFalse((self.out / "manifests").exists())

    def test_command_line_hashes_the_installer(self):
        installer = self.out / "mitcad-1.2.3-windows-x64.exe"
        installer.write_bytes(b"not really an installer")
        expected = mm.file_sha256(installer).upper()
        with redirect_stdout(io.StringIO()) as printed:
            code = mm.main(["--version", "1.2.3", "--installer", str(installer), "--out", str(self.out)])
        self.assertEqual(code, 0)
        self.assertEqual(len(printed.getvalue().splitlines()), 3)
        text = (self.out / "manifests/m/MitCad/MitCad/1.2.3/MitCad.MitCad.installer.yaml").read_text(encoding="utf-8")
        self.assertEqual(text.count(f"InstallerSha256: {expected}"), 2)
        self.assertRegex(fields(text)["ReleaseDate"], r"^\d{4}-\d{2}-\d{2}$")

    def test_command_line_refuses_a_pre_release(self):
        with redirect_stderr(io.StringIO()) as errors:
            code = mm.main(["--version", "1.2.3-beta.1", "--sha256", SHA, "--out", str(self.out)])
        self.assertEqual(code, 2)
        self.assertIn("stable release version", errors.getvalue())


if __name__ == "__main__":
    unittest.main()

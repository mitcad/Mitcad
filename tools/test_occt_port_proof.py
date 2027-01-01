#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Self-test of tools/occt-port-proof.py on a small port: where it finds the
tests of a patch (its own page, its section in the old test document, or
neither, which fails), which patch it reverts and where it writes the proof's
result. OCCT is one small file here; nothing is built or run."""

import contextlib
import importlib.util
import io
import json
import os
import sys
import tarfile
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("occt_port_proof", os.path.join(HERE, "occt-port-proof.py"))
proof = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(proof)

# 0002 has a section too, which its page takes the place of; of the two
# patches 0003 only the second has a page; the two patches 0005 share a section.
PATCHES = ["0001-rim.patch", "0002-walk.patch", "0003-corner.patch", "0003-seam.patch", "0004-shade.patch",
           "0005-lip.patch", "0005-rib.patch"]
STILL = "The before/after proof (`tools/occt-port-proof.py %s`) is still to run."
DOCUMENT = f"""\
# The port patches' tests

## 0001

Test: geometry.port.0001 has the rim.
{STILL % "0001"}

## 0002

Test: geometry.suite.outdated has the walk.

## 0003

Test: geometry.suite.corner has the corner.
{STILL % "0003-corner"}

## 0005

Test: geometry.port.0005 has the lip and the rib.
{STILL % "0005-lip+0005-rib"}
"""
PAGES = {
    "0002-walk": f"# 0002\n\n[0002-walk.patch](../../opencascade/0002-walk.patch)\n\nThe walk ends at the seam.\n\n"
                 f"Test: geometry.port.0002 has the walk.\n{STILL % '0002'}\n",
    "0003-seam": f"# 0003\n\nTest: geometry.port.0003 has the seam.\n{STILL % '0003-seam'}\n",
}
RESULT = "It fails without the patch (shown 2026-12-31 by tools/occt-port-proof.py)."


def patch_text(name):
    """A patch that adds a file of its name."""
    return (f"What it changes.\n\ndiff --git a/{name}.cxx b/{name}.cxx\nnew file mode 100644\n"
            f"--- /dev/null\n+++ b/{name}.cxx\n@@ -0,0 +1 @@\n+// {name}\n")


class PagesAndSections(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = root = Path(folder.name)
        port = root / "third_party" / "vcpkg-ports" / "opencascade"
        self.document = port.parent / "docs" / "opencascade-patch-tests.md"
        self.pages = port.parent / "docs" / "patches"
        port.mkdir(parents=True)
        self.pages.mkdir(parents=True)
        (port / "portfile.cmake").write_text("vcpkg_from_github(\n    PATCHES\n        " + "\n        ".join(PATCHES) + "\n)\n")
        for patch in PATCHES:
            (port / patch).write_text(patch_text(patch.removesuffix(".patch")))
        self.document.write_text(DOCUMENT)
        for name, text in PAGES.items():
            (self.pages / f"{name}.md").write_text(text)
        for name, value in (("REPO", root), ("PORT", port)):
            changed = mock.patch.object(proof, name, value)
            changed.start()
            self.addCleanup(changed.stop)

    def listed(self, *arguments):
        """The rows and the messages of --list."""
        out = io.StringIO()
        command = ["occt-port-proof.py", "--tests-doc", str(self.document), "--list", *arguments]
        with mock.patch.object(sys, "argv", command), contextlib.redirect_stdout(out):
            proof.main()
        lines = out.getvalue().splitlines()
        return [line for line in lines if not line.startswith("[")], [line for line in lines if line.startswith("[")]

    def test_a_page_a_section_and_neither(self):
        rows, messages = self.listed("--all")
        self.assertEqual(rows, ["0001 geometry.port.0001", "0002 geometry.port.0002",
                                "0003-corner geometry.suite.corner", "0003-seam geometry.port.0003",
                                "0005-lip geometry.port.0005", "0005-rib geometry.port.0005"])
        self.assertEqual([line.split(" for ")[-1] for line in messages if "no page" in line], ["0004-shade.patch"])
        self.assertEqual(self.listed("0001", "0002-walk", "0003-corner")[0], rows[:3])
        for asked, said in (("0004", r"0004-shade\.md"), ("0001+0004", r"0004-shade\.md"),
                            ("0003", "0003-corner, 0003-seam"), ("0001+0003", "0003-corner, 0003-seam")):
            with self.assertRaisesRegex(SystemExit, said):
                self.listed(asked)

    def test_the_patch_named_is_the_one_reverted(self):
        source = self.root / "occt"
        source.mkdir()
        (source / "base.cxx").write_text("// OCCT\n")
        with tarfile.open(self.root / "occt.tar.gz", "w:gz") as archive:
            archive.add(source, "occt")
        work = self.root / "work"
        work.mkdir()
        with contextlib.redirect_stdout(io.StringIO()):
            tree = proof.make_history(work, self.root / "occt.tar.gz", PATCHES)
        reverter = proof.Reverter(tree, PATCHES)
        every = {patch.removesuffix(".patch") for patch in PATCHES} | {"base"}
        for given in ("0003-corner", "0003-seam", "0001"):
            self.assertEqual(reverter.revert([given]), [given])
            gone = "0001-rim" if given == "0001" else given
            self.assertEqual({file.stem for file in tree.glob("*.cxx")}, every - {gone})

    def test_the_result_goes_where_the_test_is_named(self):
        self.assertEqual([row.split()[0] for row in self.listed("--unproven")[0]],
                         ["0001", "0002", "0003-corner", "0003-seam", "0005-lip", "0005-rib"])
        work = self.document.parent
        arguments = types.SimpleNamespace(work=str(work), patches=[])

        def update(*items):
            (work / "results.jsonl").write_text("".join(json.dumps({"item": item}) + "\n" for item in items))
            with mock.patch.object(proof, "table_entries", return_value={}), \
                    mock.patch.object(proof, "tip_sentence", return_value=RESULT), \
                    contextlib.redirect_stdout(io.StringIO()):
                return proof.update_tests(arguments, {}, proof.load_results(work))

        # "0003" is a result from before each patch of a shared number was run
        # by its name; 0005-lip's alone does not speak for 0005-rib.
        self.assertEqual(update("0001", "0002", "0003", "0003-seam", "0004", "0005-lip"), ["0001", "0002", "0003-seam"])
        for name, text in PAGES.items():
            self.assertEqual((self.pages / f"{name}.md").read_text(), text.replace(STILL % name.replace("-walk", ""), RESULT))
        document = DOCUMENT.replace(STILL % "0001", RESULT)
        self.assertEqual(self.document.read_text(), document)
        self.assertEqual(update("0003-corner", "0005-lip+0005-rib"), ["0003-corner", "0005-lip", "0005-rib"])
        document = document.replace(STILL % "0003-corner", RESULT).replace(STILL % "0005-lip+0005-rib", RESULT)
        self.assertEqual(self.document.read_text(), document)


if __name__ == "__main__":
    unittest.main()

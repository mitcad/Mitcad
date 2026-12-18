#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""conflict-markers.py on fixture repositories (mitcad#5410). The markers
are made at run time, so that no file of the repository has one."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

OURS = "<" * 7 + " HEAD"
BASE = "|" * 7 + " merged common ancestors"
THEIRS = ">" * 7 + " fix-1"
CONFLICTED = f"one\n{OURS}\ntwo\n{BASE}\nold\n{'=' * 7}\nthree\n{THEIRS}\nfour\n"
CLEAN = "a\n" + "=" * 7 + "\nA line with " + "<" * 7 + " inside it\n"


class ConflictMarkers(lctest.Case):
    def test_a_changed_file_with_markers(self):
        self.base({"a.txt": CLEAN, "b.md": "text\n"})
        status, lines = self.check("conflict-markers.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.write({"b.md": CONFLICTED})
        status, lines = self.check("conflict-markers.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        self.assertEqual([line.split(": ")[0] for line in found], ["b.md:2", "b.md:4", "b.md:8"], lines)
        self.assertIn(OURS, found[0])

    def test_a_commit_by_its_ref(self):
        self.base({"a.txt": CLEAN})
        self.commit({"CMakeLists.txt": CONFLICTED})
        merged = self.git("rev-parse", "HEAD").strip()
        self.git("checkout", "-q", "base")
        status, lines = self.check("conflict-markers.py", "--ref", merged)
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(": ")[0] for line in self.findings(lines)],
                         ["CMakeLists.txt:2", "CMakeLists.txt:4", "CMakeLists.txt:8"], lines)
        status, lines = self.check("conflict-markers.py", "--ref", "base")
        self.assertEqual(status, 0, lines)
        status, lines = self.check("conflict-markers.py", "--ref", "no-such-ref")
        self.assertEqual(status, 2, lines)

    def test_every_file_with_all(self):
        self.base({"a.txt": CLEAN, "old.txt": CONFLICTED})
        status, lines = self.check("conflict-markers.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        status, lines = self.check("conflict-markers.py", "--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual(len(self.findings(lines)), 3, lines)


if __name__ == "__main__":
    lctest.main()

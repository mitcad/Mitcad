#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""design-rows.py, lclib.py's changed files and lines, and run-all.py on
fixture repositories (mitcad#5410)."""

import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import lctest  # noqa: E402

ROW = "# SPDX-License-Identifier: MIT\n# A design row.\ncheck time: 36\ndeviation trace: yes\n"


class DesignRows(lctest.Case):
    def test_an_added_line_is_found_an_old_one_only_with_all(self):
        self.base({"tools/cli/f3d-designs/00000001.txt": ROW + "departure fails: Old1\n",
                   "tools/cli/f3d-designs/00000002.txt": ROW})
        status, lines = self.check("design-rows.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.commit({"tools/cli/f3d-designs/00000002.txt": ROW + "departure fails: Fillet2\n"})
        self.write({"tools/cli/f3d-designs/00000001.txt": ROW + "departure fails: Old1\n# more\n"})
        status, lines = self.check("design-rows.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(": ")[0] for line in self.findings(lines)],
                         ["tools/cli/f3d-designs/00000002.txt:5"], lines)
        status, lines = self.check("design-rows.py", "--all")
        self.assertEqual(len(self.findings(lines)), 2, lines)

    def test_changed_files_and_lines(self):
        self.base({"a.txt": "1\n2\n3\n", "b.txt": "x\n", "gone.txt": "g\n"})
        self.commit({"a.txt": "1\nTWO\n3\n4\n"})
        self.write({"b.txt": "x\ny\n", "new.txt": "n\nm\n"})
        os.remove(os.path.join(self.root, "gone.txt"))
        self.assertEqual(lclib.changed_files(self.root, "base"), ["a.txt", "b.txt", "new.txt"])
        self.assertEqual(lclib.added_lines(self.root, "base", "a.txt"), {2, 4})
        self.assertEqual(lclib.added_lines(self.root, "base", "b.txt"), {2})
        self.assertEqual(lclib.added_lines(self.root, "base", "new.txt"), {1, 2})

    def test_run_all_names_the_failing_check_and_its_command(self):
        self.base({"tools/cli/f3d-designs/00000002.txt": ROW, "app/framework/TestDriverDocumentWindows.cpp": "x\n"})
        run_all = os.path.join(lctest.HERE, "run-all.py")
        command = [sys.executable, "-I", run_all, self.root, "--base", "base",
                   "--only", "design-rows,conflict-markers,ui-window-sizes,cpp-compiler"]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        lines = result.stdout.splitlines()
        self.assertTrue(lines[0].startswith("run-all: "), lines)
        self.assertIn("ok    design-rows (design rows that fail on purpose)", lines)
        self.assertIn("skip  cpp-compiler (no --compile-commands with --compiler or --build-root given)", lines)
        self.write({"tools/cli/f3d-designs/00000002.txt": ROW + "departure fails: Fillet2\n"})
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        lines = result.stdout.splitlines()
        at = lines.index("FAIL  design-rows (design rows that fail on purpose)")
        self.assertTrue(lines[at + 1].startswith("      tools/cli/f3d-designs/00000002.txt:5: departure fails"),
                        lines)
        self.assertTrue(any(line.startswith("      repeat: ") and "design-rows.py" in line for line in lines), lines)
        self.assertIn("ok    conflict-markers (merge conflict markers)", lines)
        result = subprocess.run(command[:3] + [self.root, "--only", "no-such-check"], capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)


if __name__ == "__main__":
    lctest.main()

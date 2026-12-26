#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The slip checks on a merged tree, through run-all.sh --merged: what two
branches bring together, with their names (mitcad#6777); and a check that
fails or takes too long, which never stops a branch."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

BASE = {
    "core/Cargo.toml": '[workspace]\nmembers = ["part"]\n', "core/part/Cargo.toml": '[package]\nname = "x-part"\n',
    "core/part/src/lib.rs": "pub struct Placed {\n    pub at: f64,\n}\npub mod new;\npub mod rows;\n",
    "core/part/src/new.rs": "\n",
    "core/part/src/rows.rs": "pub fn rows(n: u8) -> u8 {\n    let first = n;\n    log(0);\n    log(1);\n    log(first);\n    log(2);\n    log(3);\n\n    first\n}\nfn log(_: u8) {}\n",
}
ROWS = BASE["core/part/src/rows.rs"]


class Merged(lctest.Case):
    def bundle(self, one, two, base=None):
        """Two branches of the base, merged one after the other."""
        self.base(base or BASE)
        for name, files in (("fix-1", one), ("fix-2", two)):
            self.git("checkout", "-q", "-b", name, "base")
            self.commit(files, name)
        self.git("checkout", "-q", "-b", "bundle-9", "base")
        for name in ("fix-1", "fix-2"):
            self.git("-c", "commit.gpgsign=false", "merge", "-q", "--no-ff", "-m", f"Merge branch '{name}' into bundle-9", name)

    def merged(self, *more):
        return self.check("run-all.py", "--merged", "--base", "base", *more)

    def test_a_field_of_one_branch_and_a_literal_of_the_other(self):
        self.bundle({"core/part/src/lib.rs": BASE["core/part/src/lib.rs"].replace("at: f64,", "at: f64,\n    pub density: f64,")},
                    {"core/part/src/new.rs": "use crate::Placed;\npub fn new() -> Placed {\n    Placed { at: 1.0 }\n}\n"})
        status, lines = self.merged()
        self.assertEqual(status, 0, lines)
        told = [line.strip() for line in lines if "Placed without its density" in line]
        self.assertEqual(len(told), 1, lines)
        self.assertTrue(told[0].startswith("core/part/src/new.rs:3: B: "), told)
        self.assertTrue(told[0].endswith("[fix-2 with fix-1]"), told)

    def test_one_name_of_two_branches_in_one_function(self):
        """1221, own: a line of the one branch reads the other's value;
        each compiles alone, and git sees no conflict."""
        self.bundle({"core/part/src/rows.rs": ROWS.replace("let first = n;\n", "let first = n;\n    let own = vec![n];\n")
                     .replace("    first\n}", "    first + own.len() as u8\n}")},
                    {"core/part/src/rows.rs": ROWS.replace("    log(first);\n", "    log(first);\n    let own = first + 1;\n    log(own);\n")})
        status, lines = self.merged("--only", "rust-slips")
        self.assertEqual(status, 0, lines)
        told = [line.strip() for line in lines if ": C: " in line]
        self.assertEqual(len(told), 1, lines)
        self.assertIn("rows() has two values named own, from two branches", told[0])
        self.assertTrue(told[0].endswith("[fix-2 with fix-1]"), told)

    def test_one_name_of_two_branches_each_for_its_own(self):
        """Each reads its own value: to hide one is no fault."""
        self.bundle({"core/part/src/rows.rs": ROWS.replace("let first = n;\n", "let first = n;\n    let own = vec![n];\n    log(own[0]);\n")},
                    {"core/part/src/rows.rs": ROWS.replace("\n    first\n}", "\n    let own = first + 1;\n    log(own);\n    first\n}")})
        status, lines = self.merged("--only", "rust-slips")
        self.assertFalse([line for line in lines if ": C: " in line], lines)

    def test_one_name_made_from_the_others(self):
        """1229, last_error: the second value is made from the first."""
        self.bundle({"core/part/src/rows.rs": ROWS.replace("let first = n;\n", "let first = n;\n    let own = first;\n")
                     .replace("    first\n}", "    first + own\n}")},
                    {"core/part/src/rows.rs": ROWS.replace("    log(first);\n", "    log(first);\n    let own = more(own);\n")})
        status, lines = self.merged("--only", "rust-slips")
        self.assertFalse([line for line in lines if ": C: " in line], lines)

    def test_a_tuple_of_one_branch_taken_apart_by_the_other(self):
        """1280, threads.rs: each side alone compiles."""
        lib = BASE["core/part/src/lib.rs"] + "pub struct Copies {\n    pub threaded: Vec<(u8, u16)>,\n}\n"
        self.bundle({"core/part/src/lib.rs": lib.replace("(u8, u16)", "(u8, u16, u32)")},
                    {"core/part/src/new.rs": "use crate::Copies;\npub fn new(copies: &Copies) -> bool {\n"
                                             "    copies.threaded.iter().any(|(on, _)| *on == 1)\n}\n"},
                    dict(BASE, **{"core/part/src/lib.rs": lib}))
        status, lines = self.merged("--only", "rust-slips")
        told = [line.strip() for line in lines if ": N: " in line]
        self.assertEqual((status, len(told)), (0, 1), lines)
        self.assertTrue(told[0].startswith("core/part/src/new.rs:3: N: ") and told[0].endswith("[fix-2]"), told)

    def test_a_field_dev_moved_before_the_bundle(self):
        """1277, output.measured: dev has the field at its new place, a
        branch cut before that reads it where it was. Told on the merged
        tree and on the bundle's worktree."""
        lib = BASE["core/part/src/lib.rs"] + "pub struct Output {\n    pub sketch: u8,\n    pub measured: u8,\n}\n"
        self.base(dict(BASE, **{"core/part/src/lib.rs": lib}))
        self.git("checkout", "-q", "-b", "fix-1", "base")
        self.commit({"core/part/src/new.rs": "use crate::Output;\npub fn new(output: &Output) -> u8 {\n    output.measured\n}\n"})
        self.git("checkout", "-q", "base")
        self.commit({"core/part/src/lib.rs": lib.replace("    pub measured: u8,\n", "    pub extras: Extras,\n")
                     + "pub struct Extras {\n    pub measured: u8,\n}\n"})
        self.git("checkout", "-q", "-b", "bundle-9")
        self.git("-c", "commit.gpgsign=false", "merge", "-q", "--no-ff", "-m", "Merge branch 'fix-1' into bundle-9", "fix-1")
        status, lines = self.merged("--only", "rust-slips")
        self.assertEqual(status, 0, lines)
        self.assertTrue([line for line in lines if "core/part/src/new.rs:3: M: output.measured" in line and line.endswith("[fix-1]")], lines)
        status, lines = self.check("run-all.py", "--base", "base", "--only", "rust-slips")
        self.assertEqual((status, len([line for line in lines if ": M: " in line])), (1, 1), lines)

    def test_branches_that_fit(self):
        self.bundle({"core/part/src/rows.rs": ROWS.replace("let first = n;\n", "let first = n;\n    let own = vec![n];\n    log(own[0]);\n")},
                    {"core/part/src/new.rs": "use crate::Placed;\npub fn new() -> Placed {\n    let own = 1.0;\n    Placed { at: own }\n}\n"})
        status, lines = self.merged()
        self.assertEqual((status, [line for line in lines if line.startswith("ok    ")] and self.findings(lines)), (0, []), lines)
        self.assertEqual(len([line for line in lines if line.startswith("ok    ")]), 4, lines)

    def test_a_check_that_takes_too_long_is_skipped(self):
        self.bundle({"core/part/src/new.rs": "use crate::nothing::X;\n"}, {"core/part/src/other.rs": "\n"})
        status, lines = self.check("rust-slips.py", "--base", "base", "--checks", "A", "--limit", "0.000001")
        self.assertEqual(status, 4, lines)
        self.assertTrue(any("skipped" in line for line in lines), lines)
        self.assertEqual(lines[-1], "rust-slips: nothing was read: every check was skipped")

    def test_a_base_git_does_not_know_stops_nothing(self):
        self.base(BASE)
        for script in ("rust-slips.py", "cpp-slips.py", "name-slips.py", "unit-spaces.py"):
            status, lines = self.check(script, "--base", "no-such-branch")
            self.assertEqual(status, 4, lines)
            self.assertIn("skipped: the trees could not be read", lines[0])
            self.assertIn("nothing was read", lines[-1])

    def test_nothing_read_is_not_ok(self):
        """bundle-dev-1272 under a memory limit: git failed, each check was
        skipped, and the run said ok. A branch is not stopped by it."""
        self.base(BASE)
        for more, wanted in ((("--merged",), 4), (("--only", "rust-slips,cpp-slips,name-slips,unit-spaces"), 0)):
            status, lines = self.check("run-all.py", "--base", "no-such-branch", *more)
            self.assertEqual(status, wanted, lines)
            self.assertEqual(len([line for line in lines if line.startswith("NONE  ") and line.endswith("nothing was read")]), 4, lines)
            self.assertFalse([line for line in lines if line.startswith("ok    ")], lines)


if __name__ == "__main__":
    lctest.main()

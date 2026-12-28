#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What a branch changed (lclib.merge_base, README.md "What a branch
changed"): a branch of another line that merged dev, a merge that is not
committed yet, and that what the line itself brings is read as before."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import lctest  # noqa: E402
import slipslib  # noqa: E402

LIB = "pub struct Placed {\n    pub at: f64,\n}\npub mod new;\npub mod old;\n"
BASE = {"core/Cargo.toml": '[workspace]\nmembers = ["part"]\n', "core/part/Cargo.toml": '[package]\nname = "x-part"\n',
        "core/part/src/lib.rs": LIB, "core/part/src/new.rs": "\n", "core/part/src/old.rs": "\n"}
MANY = {f"dev{n}.txt": "x\n" for n in range(5)}
FIELD = {**MANY, "core/part/src/lib.rs": LIB.replace("at: f64,", "at: f64,\n    pub density: f64,")}
LITERAL = "use crate::Placed;\npub fn new() -> Placed {\n    Placed { at: 1.0 }\n}\n"


class MergeBase(lctest.Case):
    def setUp(self):
        super().setUp()
        self.base(BASE)

    def on(self, branch, files, start="base"):
        self.git("checkout", "-q", "-B", branch, start)
        if files:
            self.commit(files, branch)
        return self.git("rev-parse", "HEAD").strip()

    def merge(self, name, *more):
        self.git("-c", "commit.gpgsign=false", "merge", "-q", "--no-ff", *more, "-m", "merge", name)

    def shared(self, name, commit):
        self.git("update-ref", "refs/remotes/origin/" + name, commit)

    def of_line(self, dev, line, own, start="line"):
        """A branch of `line` with its own change that merged dev."""
        self.shared("dev", self.on("dev", dev))
        self.on("line", line)
        self.on("work", own, start)
        self.merge("dev")

    def changed(self, base):
        return lclib.changed_files(self.root, base)

    def slips(self, base):
        return self.findings(self.check("rust-slips.py", "--base", base)[1])

    def test_a_lines_branch_that_merged_dev_has_not_changed_what_dev_did(self):
        self.of_line(MANY, {"line.txt": "x\n"}, {"own.txt": "x\n"})
        self.write({"open.txt": "x\n"})
        self.assertEqual(self.changed("line"), ["line.txt", "open.txt", "own.txt"])

    def test_a_lines_branch_that_merged_nothing(self):
        """Its line is the nearest: the line's own files are not its change."""
        self.shared("dev", self.on("dev", {"dev.txt": "x\n"}))
        self.on("line", {f"line{n}.txt": "x\n" for n in range(5)})
        self.on("work", {"own.txt": "x\n"}, "line")
        self.assertEqual(self.changed("line"), ["own.txt"])

    def test_a_line_that_merged_dev_itself(self):
        self.shared("dev", self.on("dev", {"dev.txt": "x\n"}))
        self.on("line", {f"line{n}.txt": "x\n" for n in range(5)})
        self.merge("dev")
        self.on("work", {"own.txt": "x\n"}, "line")
        self.assertEqual(self.changed("line"), ["own.txt"])

    def test_without_dev_or_main_the_base_alone_counts(self):
        self.of_line({"dev.txt": "x\n"}, {"line.txt": "x\n"}, {"own.txt": "x\n"})
        self.git("update-ref", "-d", "refs/remotes/origin/dev")
        self.assertEqual(self.changed("line"), ["dev.txt", "own.txt"])

    def test_a_merge_that_is_not_committed_yet(self):
        start = self.on("work", {"own.txt": "x\n"})
        dev = self.on("dev", MANY)
        self.shared("dev", dev)
        self.git("checkout", "-q", "-B", "work", start)
        self.merge("dev", "--no-commit")
        self.write({"resolved.txt": "x\n"})
        self.assertEqual(self.changed("origin/dev"), ["own.txt", "resolved.txt"])
        self.assertEqual(slipslib.Sides(self.root, "origin/dev").base, dev)
        self.commit({}, "merged")
        lclib.merge_base.cache_clear()
        self.assertEqual(self.changed("origin/dev"), ["own.txt", "resolved.txt"])

    def test_a_branch_merged_in_that_is_older(self):
        """Its older merge base does not take the branch back."""
        self.on("other", {"other.txt": "x\n"})
        dev = self.on("dev", {"dev.txt": "x\n"})
        self.shared("dev", dev)
        self.on("work", {"own.txt": "x\n"}, "dev")
        self.merge("other", "--no-commit")
        self.assertEqual(self.changed("origin/dev"), ["other.txt", "own.txt"])

    def test_a_base_git_does_not_know(self):
        with self.assertRaises(lclib.SetupError):
            lclib.merge_base(self.root, "origin/nowhere")

    def test_dev_took_a_field_in_and_the_line_has_the_old_literal(self):
        """The slip is between dev and the line: the line's file is read."""
        self.of_line(FIELD, {"core/part/src/new.rs": LITERAL}, {"core/part/src/old.rs": "// own\n"})
        told = self.slips("line")
        self.assertEqual(len(told), 1, told)
        self.assertTrue(told[0].startswith("core/part/src/new.rs:3: B: "), told)

    def test_dev_took_a_field_in_and_the_branch_has_the_old_literal(self):
        self.of_line(FIELD, {}, {"core/part/src/new.rs": LITERAL})
        self.assertEqual(len(self.slips("line")), 1)

    def test_what_the_line_has_changed_since_is_still_read(self):
        """The slip checks see what the target will bring at the merge, the
        line here and not dev."""
        self.of_line(MANY, {"line.txt": "x\n"}, {"own.txt": "x\n"})
        cut = self.git("rev-parse", "line").strip()
        self.on("line", {"later.txt": "x\n"}, "line")
        self.git("checkout", "-q", "work")
        sides = slipslib.Sides(self.root, "line")
        self.assertEqual((sides.base, sides.cut), (self.git("rev-parse", "origin/dev").strip(), cut))
        (_, _, own), (old, new, theirs), (was, now, merged) = sides.ways()
        self.assertEqual((own, theirs, merged), (True, False, False))
        self.assertEqual(sorted(set(new.files) - set(old.files)), ["later.txt"])
        self.assertEqual(sorted(set(now.files) - set(was.files)), sorted(MANY))

    def moved(self, base):
        """Dev moves a field into another struct; the branch reads it at its
        old place, in a merge that is not committed yet."""
        old = "pub struct Report {\n    pub measured: f64,\n    pub at: f64,\n}\n"
        new = "pub struct Report {\n    pub extras: Extras,\n    pub at: f64,\n}\npub struct Extras {\n    pub measured: f64,\n}\n"
        self.git("branch", "-f", "base", self.on("start", {"core/part/src/old.rs": old}))
        dev = self.on("dev", {**MANY, "core/part/src/old.rs": new})
        self.shared("dev", dev)
        self.on("line", {"line.txt": "x\n"})
        self.on("work", {"core/part/src/new.rs": "use crate::old::Report;\npub fn read(report: &Report) -> f64 {\n"
                         "    report.measured + report.at\n}\n"}, "line")
        self.merge("dev", "--no-commit")
        told = self.slips(base)
        self.assertEqual(len(told), 1, told)
        self.assertTrue(told[0].startswith("core/part/src/new.rs:3: M: "), told)
        self.git("-c", "commit.gpgsign=false", "commit", "-q", "-m", "merged")

    def test_a_field_that_the_open_merge_moved(self):
        self.moved("origin/dev")

    def test_a_field_that_a_lines_merge_of_dev_moved(self):
        self.moved("line")
        self.assertEqual(len(self.slips("line")), 1)


if __name__ == "__main__":
    lctest.main()

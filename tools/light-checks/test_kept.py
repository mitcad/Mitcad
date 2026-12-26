#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What the checks keep of a file for the next run (kept.py): used for the
same text, not for a changed one, a changed program or a kept file that
cannot be read; and git's names of the files as they are. The added lines
of many files in one question to git (lclib.added_lines_of). The checks'
own seconds that run-all.py writes."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kept  # noqa: E402
import lclib  # noqa: E402
import lctest  # noqa: E402


class Answers(lctest.Case):
    def setUp(self):
        super().setUp()
        self.was = os.environ["MITCAD_LIGHT_CACHE"]
        os.environ["MITCAD_LIGHT_CACHE"] = os.path.join(self.folder, "cache")
        self.write({"program.py": "one\n"})
        self.program = os.path.join(self.root, "program.py")
        self.asked = []

    def tearDown(self):
        os.environ["MITCAD_LIGHT_CACHE"] = self.was
        super().tearDown()

    def ask(self, texts):
        self.asked = []
        answers = kept.Kept("test", [self.program])

        def make(text):
            self.asked.append(text)
            return [text.upper(), len(text)]
        out = [answers.of(kept.key(text), lambda: make(text)) for text in texts]
        answers.save()
        return out

    def test_only_a_new_text_is_worked_through(self):
        texts = [f"text {number}" for number in range(kept.ADDED)]
        first = self.ask(texts)
        self.assertEqual(self.asked, texts)
        self.assertEqual(self.ask(texts), first)
        self.assertEqual(self.asked, [])
        self.assertEqual(self.ask(["text 1", "changed"]), [["TEXT 1", 6], ["CHANGED", 7]])
        self.assertEqual(self.asked, ["changed"])

    def test_another_program_or_a_broken_file_starts_anew(self):
        texts = [f"text {number}" for number in range(kept.ADDED)]
        self.ask(texts)
        self.write({"program.py": "two\n"})
        self.ask(texts)
        self.assertEqual(self.asked, texts)
        with open(os.path.join(self.folder, "cache", "test.kept"), "wb") as handle:
            handle.write(b"broken")
        self.ask(texts)
        self.assertEqual(self.asked, texts)


class Git(lctest.Case):
    def setUp(self):
        super().setUp()
        self.write({"a.txt": "one\ntwo\nthree\n", "b c.txt": "one\n", "\u00e4.txt": "one\n", "gone.txt": "one\n"})
        self.git("init", "-q", "-b", "base")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")
        self.git("checkout", "-q", "-b", "work")

    def test_the_names_of_the_files_as_they_are(self):
        self.write({"a.txt": "changed\n", "new.txt": "new\n"})
        found = kept.blobs(self.root)
        self.assertEqual(found["b c.txt"], kept.key("one\n"))
        self.assertNotIn("a.txt", found)        # changed since git saw it
        self.assertNotIn("new.txt", found)
        self.assertIn("\u00e4.txt", found)

    def test_the_added_lines_of_many_files_are_those_of_each(self):
        self.write({"a.txt": "one\n2\nthree\n++ b/b c.txt\nfour\n", "b c.txt": "zero\none\n", "\u00e4.txt": "\u00e4\n"})
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "work")
        self.write({"b c.txt": "zero\none\ntwo\n", "new.txt": "x\ny\n"})
        os.unlink(os.path.join(self.root, "gone.txt"))
        names = ["a.txt", "b c.txt", "\u00e4.txt", "new.txt"]
        together = lclib.added_lines_of(self.root, "base", names)
        self.assertEqual(together, {name: lclib.added_lines(self.root, "base", name) for name in names})
        self.assertEqual(together, {"a.txt": {2, 4, 5}, "b c.txt": {1, 3}, "\u00e4.txt": {1}, "new.txt": {1, 2}})

    def test_a_file_of_another_encoding_spoils_no_other_files_lines(self):
        with open(os.path.join(self.root, "latin.txt"), "wb") as handle:
            handle.write(b"\xe4\n")
        self.write({"a.txt": "one\n2\n"})
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "work")
        self.assertEqual(lclib.added_lines_of(self.root, "base", ["a.txt", "latin.txt"])["latin.txt"], {1})


class Times(lctest.Case):
    def test_each_checks_seconds_are_written_and_its_words_are_the_same(self):
        self.write({"a.txt": "one\n"})
        self.git("init", "-q", "-b", "base")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")
        self.write({"a.txt": "<" * 7 + " mine\n"})
        plain = self.check("run-all.py", "--base", "base", "--only", "conflict-markers,design-rows")
        times = os.path.join(self.folder, "times")
        os.environ["MITCAD_LIGHT_CHECK_TIMES"] = times
        try:
            timed = self.check("run-all.py", "--base", "base", "--only", "conflict-markers,design-rows")
        finally:
            del os.environ["MITCAD_LIGHT_CHECK_TIMES"]
        self.assertEqual(timed, plain)
        self.assertEqual(plain[0], 1)
        with open(times, encoding="utf-8") as handle:
            rows = [line.split() for line in handle]
        self.assertEqual(sorted(row[0] for row in rows), ["conflict-markers", "design-rows"])
        for row in rows:
            self.assertGreaterEqual(float(row[2]), 0)


if __name__ == "__main__":
    lctest.main()

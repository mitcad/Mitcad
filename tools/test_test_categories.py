#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Tests of the test categories' generator (tools/test-categories.py,
mitcad#4909): rule C's conditions, the coverage greedy (a covering test is
pinned, so two tests covering only each other never both move), numbered
families as a whole, the weekly proposal from the file's moved and pinned
tests, the mode file, the refusal of an undeclared numbered group, and that
each row of the repository's file fits a test of the build.

The scratch folders go under TEST_CATEGORIES_WORK (the ctest's build
folder), else the system's temporary folder.
"""

import importlib.util
import io
import json
import os
import re
import shutil
import tempfile
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("test_categories", os.path.join(HERE, "test-categories.py"))
gen = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gen)

NOW = 2_000_000_000.0
DAY = 86400.0
FAMILIES = "geometry.suite.thread.*\tfamily\t2026-12-16\tparts\n"


def test(name, kind="ctest", median=60.0, bundle_runs=80, runs=200, nofix=0, unknown=0, age=30,
         active=True, detections=(), **more):
    t = {"name": name, "kind": kind, "first_pass": NOW - age * DAY, "bundle_runs": bundle_runs,
         "median": median, "runs": runs, "nofix": nofix, "unknown": unknown, "active": active,
         "fixture": False, "extra_slow": False, "detections": [{"sharers": list(s)} for s in detections]}
    t.update(more)
    return f"{kind}:{name}", t


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def evidence(*tests, listing=None):
    return {"now": NOW, "listing": listing or [t["name"] for _, t in tests], "tests": dict(tests)}


def run(ev, text, first=True, **rule):
    return gen.propose(ev, gen.fingerprints.Categories(text), gen.Rule(**rule), first=first)


class RuleTest(unittest.TestCase):
    def test_the_conditions(self):
        ev = evidence(test("rvt.corpus"),
                      test("cli.short", median=12),
                      test("cli.young", age=5),
                      test("cli.seldom", bundle_runs=20),
                      test("cli.flaky", nofix=2, runs=200),
                      test("cli.unknown", unknown=1),
                      test("cli.idle", active=False),
                      test("core.cargo_build", fixture=True),
                      test("ifc.corpus", kind="corpus"),
                      test("cli.export_large", extra_slow=True),
                      test("ui-gear", kind="ui"),
                      test("f3d.corpus_designs.1"), test("f3d.corpus_designs.2"))
        r = run(ev, "f3d.corpus_designs.*\tfamily\n")
        self.assertEqual(sorted(r["moved"]), ["rvt.corpus", "ui-gear"])
        self.assertEqual(r["why_not"]["cli.short"], "median 12 s")
        self.assertEqual(r["why_not"]["cli.flaky"], "no-fix rate 1.00 %")
        self.assertEqual(r["why_not"]["cli.unknown"], "a failure of unknown cause")
        self.assertIn("f3d.corpus_designs.*", r["why_not"])
        # One no-fix failure in 200 runs is within the 0.5 % cap.
        self.assertIn("cli.once", run(evidence(test("cli.once", nofix=1, runs=200)), "")["moved"])

    def test_coverage_and_pins(self):
        # rvt.corpus's fault was also found by cli.short (no candidate): it
        # moves and cli.short is pinned. cli.a and cli.b found one fault
        # together and nothing else did: the bigger moves, the other is pinned.
        ev = evidence(test("rvt.corpus", detections=[["ctest:cli.short"]]),
                      test("cli.short", median=5),
                      test("cli.a", median=100, detections=[["ctest:cli.b"]]),
                      test("cli.b", median=50, detections=[["ctest:cli.a"]]),
                      test("cli.alone", detections=[[]]),
                      test("cli.idle_cover", detections=[["ctest:cli.gone"]]),
                      test("cli.gone", median=5, active=False))
        r = run(ev, "")
        self.assertEqual(sorted(r["moved"]), ["cli.a", "rvt.corpus"])
        self.assertEqual(sorted(r["pinned"]), ["cli.b", "cli.short"])
        self.assertEqual(r["pinned"]["cli.short"], "pinned: covers rvt.corpus")
        self.assertIn("pinned", r["why_not"]["cli.b"])
        self.assertIn("no staying test", r["why_not"]["cli.alone"])
        self.assertIn("no staying test", r["why_not"]["cli.idle_cover"])

    def test_families_as_a_whole(self):
        parts = [test(f"geometry.suite.thread.{i}") for i in (1, 2, 3)]
        r = run(evidence(*parts), FAMILIES)
        self.assertEqual(list(r["moved"]), ["geometry.suite.thread.*"])
        self.assertIn("3 parts", r["moved"]["geometry.suite.thread.*"])
        # A part whose fault only its sibling shares: the family stays.
        parts[0] = test("geometry.suite.thread.1", detections=[["ctest:geometry.suite.thread.2"]])
        self.assertEqual(run(evidence(*parts), FAMILIES)["moved"], {})
        # One part that does not qualify keeps the whole family.
        parts[0] = test("geometry.suite.thread.1", median=10)
        r = run(evidence(*parts), FAMILIES)
        self.assertEqual(r["moved"], {})
        self.assertIn("geometry.suite.thread.1", r["why_not"]["geometry.suite.thread.*"])
        # A part that did not run in the last 7 days is judged too: the family stays.
        parts[0] = test("geometry.suite.thread.1", active=False)
        r = run(evidence(*parts), FAMILIES)
        self.assertEqual(r["moved"], {})
        self.assertIn("not run in the last 7 days", r["why_not"]["geometry.suite.thread.*"])
        # The shard family over the cap when unscoped never moves.
        shards = [test(f"sldprt.corpus.{i}") for i in (1, 2)]
        r = run(evidence(*shards), "sldprt.corpus.*\tfamily\n")
        self.assertEqual(r["moved"], {})
        self.assertEqual(r["why_not"]["sldprt.corpus.*"], "a family that never moves")

    def test_the_cap(self):
        # 1.5 h, 20 min and 1 h of ctests: the third would pass 2 h.
        # The last 7 days' median counts where the evidence has it.
        ev = evidence(test("cli.big", median=5400),
                      test("cli.next", median=60, median7=3600),
                      test("cli.small", median=1200),
                      test("ui-gear", kind="ui", median=600))
        r = run(ev, "")
        self.assertEqual(sorted(r["moved"]), ["cli.big", "cli.small", "ui-gear"])
        self.assertIn("the cap: ctest tests would sum to 2.83 h", r["why_not"]["cli.next"])
        self.assertAlmostEqual(r["hours"]["ctest"], 1.8333, places=3)
        self.assertAlmostEqual(r["hours"]["ui"], 600 / 3600)
        out = io.StringIO()
        gen.report(r, out)
        self.assertIn("1.83 ctest-hours (cap 2)", out.getvalue())
        # A lower cap by argument.
        self.assertEqual(sorted(run(ev, "", ctest_hours=1.0)["moved"]), ["cli.small", "ui-gear"])

    def test_the_weekly_proposal_starts_from_the_file(self):
        text = ("rvt.corpus\ttwice-daily\t2026-12-21\trule C\n"
                "cli.removed\ttwice-daily\t2026-12-21\trule C\n"
                "cli.short\tbundle\t2026-12-21\tpinned: covers rvt.corpus\n")
        ev = evidence(test("rvt.corpus", nofix=3, runs=200, detections=[["ctest:cli.short"]]),
                      test("cli.short", median=5),
                      test("dwg.corpus"))
        r = run(ev, text, first=False)
        self.assertEqual(r["removed"]["rvt.corpus"], "no-fix rate 1.50 %")
        self.assertEqual(r["removed"]["cli.removed"], "no longer exists")
        self.assertEqual(list(r["moved"]), ["dwg.corpus"])
        self.assertEqual(r["added"], ["dwg.corpus"])
        self.assertEqual(r["pinned"], {}, "a pin that covers nothing moved goes")
        # Unchanged evidence: nothing added or removed, the pin stays.
        ev = evidence(test("rvt.corpus", detections=[["ctest:cli.short"]]), test("cli.short", median=5))
        r = run(ev, text, first=False)
        self.assertEqual(r["added"], [])
        self.assertEqual(sorted(r["moved"]), ["rvt.corpus"])
        self.assertEqual(sorted(r["pinned"]), ["cli.short"])

    def test_a_test_no_longer_listed(self):
        # A split test keeps its history in the evidence but is not in the
        # listing: the first list leaves it out, a weekly proposal removes
        # its line, and as a sharer it covers nothing.
        split = test("cli.loft_rails_reported")
        cases = test("cli.loft_rails_reported.a")
        covered = test("dwg.corpus", detections=[["ctest:cli.loft_rails_reported"]])
        listing = ["cli.loft_rails_reported.a", "dwg.corpus"]
        r = run(evidence(split, cases, covered, listing=listing), "")
        self.assertEqual(sorted(r["moved"]), ["cli.loft_rails_reported.a"])
        self.assertIn("no longer exists", r["why_not"]["cli.loft_rails_reported"])
        self.assertIn("no staying test", r["why_not"]["dwg.corpus"])
        text = "cli.loft_rails_reported\ttwice-daily\t2026-12-21\trule C\n"
        r = run(evidence(split, cases, listing=["cli.loft_rails_reported.a"]), text, first=False)
        self.assertEqual(r["removed"]["cli.loft_rails_reported"], "no longer exists")
        # A family consists of its listed parts (an old layout's parts drop out).
        parts = [test(f"geometry.suite.thread.{i}") for i in (1, 2, 3)]
        r = run(evidence(*parts, listing=["geometry.suite.thread.1", "geometry.suite.thread.2"]), FAMILIES)
        self.assertIn("2 parts", r["moved"]["geometry.suite.thread.*"])


class CommandTest(unittest.TestCase):
    def setUp(self):
        work = os.environ.get("TEST_CATEGORIES_WORK")
        if work:
            os.makedirs(work, exist_ok=True)
        self.root = tempfile.mkdtemp(prefix="test-categories-", dir=work or None)
        self.file = os.path.join(self.root, "test-categories.tsv")
        with open(self.file, "w", encoding="utf-8") as f:
            f.write("# header\n" + FAMILIES)
        self.ev = os.path.join(self.root, "evidence.json")
        self.mode = os.path.join(self.root, "mode")

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def main(self, *args):
        out = io.StringIO()
        with redirect_stdout(out):
            status = gen.main(list(args))
        return status, out.getvalue()

    def write_evidence(self, ev):
        with open(self.ev, "w", encoding="utf-8") as f:
            json.dump(ev, f)

    def test_the_mode_gates_the_write(self):
        self.write_evidence(evidence(test("rvt.corpus"), test("ui-gear", kind="ui")))
        with open(self.mode, "w", encoding="utf-8") as f:
            f.write("shadow\n")
        status, out = self.main("propose", "--evidence", self.ev, "--file", self.file, "--mode-file", self.mode,
                                "--write")
        self.assertEqual(status, 1)
        self.assertIn("the mode is shadow", out)
        self.assertNotIn("rvt.corpus", read(self.file))
        # The first list is made in any mode; comments and declarations stay.
        status, out = self.main("propose", "--evidence", self.ev, "--file", self.file, "--mode-file", self.mode,
                                "--first", "--write")
        self.assertEqual(status, 0, out)
        text = read(self.file)
        self.assertTrue(text.startswith("# header\ngeometry.suite.thread.*\tfamily"))
        self.assertIn("rvt.corpus\ttwice-daily\t", text)
        self.assertIn("ui-gear\ttwice-daily\t", text)
        # A missing mode file is off.
        self.assertEqual(gen.read_mode(os.path.join(self.root, "none")), "off")

    def test_an_undeclared_numbered_group_is_refused(self):
        self.write_evidence(evidence(test("rvt.corpus"), listing=["rvt.corpus", "sldprt.corpus.1",
                                                                  "sldprt.corpus.2", "cli.single.1"]))
        status, out = self.main("propose", "--evidence", self.ev, "--file", self.file)
        self.assertEqual(status, 1)
        self.assertIn("sldprt.corpus.*", out)
        self.assertNotIn("cli.single", out)

    def test_check(self):
        names = os.path.join(self.root, "names.txt")
        with open(names, "w", encoding="utf-8") as f:
            f.write("geometry.suite.thread.1\ngeometry.suite.thread.2\ngeometry.port.7\ngeometry.port.8\n")
        with open(self.file, "a", encoding="utf-8") as f:
            f.write("cli.gone\ttwice-daily\t2026-12-21\trule C\n")
        status, out = self.main("check", "--file", self.file, "--names", names)
        self.assertEqual(status, 1)
        self.assertIn("geometry.port.* is not declared", out)
        self.assertIn("cli.gone is listed but no longer exists", out)
        self.assertNotIn("fits no test", out)
        with open(self.file, "a", encoding="utf-8") as f:
            f.write("*\ttwice-daily\t2026-12-27\tthe default\nrvt.*\tbundle\t2026-12-27\tnone\n")
        out = self.main("check", "--file", self.file, "--names", names)[1]
        self.assertIn("rvt.* fits no test", out)
        self.assertEqual(out.count("fits no test"), 1)

    def test_a_turned_default(self):
        """The rule's proposal is for a bundle that holds every test by
        default; the long tests that only a beginning of names keeps there."""
        with open(self.file, "a", encoding="utf-8") as f:
            f.write("*\ttwice-daily\t2026-12-27\tthe default\ncli.*\tbundle\t2026-12-27\tshort tests\n"
                    "cli.pinned\tbundle\t2026-12-27\tfinds\n")
        self.write_evidence(evidence(test("cli.grown", median=9, median7=40), test("cli.longer", median=50),
                                     test("cli.short", median=50, median7=15), test("cli.pinned"),
                                     test("rvt.corpus"), test("cli.gone"),
                                     listing=["cli.grown", "cli.longer", "cli.short", "cli.pinned", "rvt.corpus"]))
        status, out = self.main("propose", "--evidence", self.ev, "--file", self.file)
        self.assertEqual(status, 1)
        self.assertIn("refused: the file has lines for beginnings of names (*, cli.*)", out)
        status, out = self.main("long", "--evidence", self.ev, "--file", self.file)
        self.assertEqual((status, out), (1, "cli.longer\t50 s\ncli.grown\t40 s\n"))
        self.assertEqual(self.main("long", "--evidence", self.ev, "--file", self.file, "--seconds", "60"), (0, ""))

    def test_the_rows_against_a_build(self):
        """A row whose test was renamed, split or removed is told; one whose
        test this build leaves out (an option, a platform, a tool) is not."""
        def write(path, text):
            path = os.path.join(self.root, "source", *path.split("/"))
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)

        write("tools/ui-gear-test.sh", "")
        write("tools/CMakeLists.txt",
              "# cli.gone was here\n"
              "add_test(NAME cli.plain COMMAND x)\n"
              "mitcad_cargo_test(core.fea package PARTS bars bars::)\n"
              "if(WIN32)\n  add_test(NAME app.windows COMMAND x)\n  mitcad_cargo_test(core.gpu package PARTS a a::)\nendif()\n")
        write("tools/ring.cmake",
              "set(parts store)\nif(VALGRIND)\n  list(APPEND parts memory)\nendif()\n"
              "foreach(operation join cut)\n  list(APPEND parts flat-${operation})\nendforeach()\n"
              "foreach(part IN LISTS parts)\n  add_test(NAME cli.ring.${part} COMMAND x)\nendforeach()\n")
        write("tools/corpus.cmake", "foreach(id IN LISTS ids)\n  add_test(NAME rvt.designs.${id} COMMAND x)\nendforeach()\n")
        write("tools/labels.cmake", "if(TEST cli.gone)\n  set_property(TEST cli.gone PROPERTY LABELS x)\nendif()\n")
        names = os.path.join(self.root, "names.txt")
        with open(names, "w", encoding="utf-8") as f:
            f.write("cli.plain\ncore.fea.bars\ncore.fea.rest\ncli.ring.store\ncli.ring.flat-join\ncli.ring.flat-cut\n"
                    "cli.numbered.1\ncli.numbered.2\n")

        def check(*rows):
            with open(self.file, "w", encoding="utf-8") as f:
                f.write("".join(f"{row}\t{'family' if row == 'geometry.suite.*' else 'twice-daily'}\t2026-12-31\tx\n"
                                for row in rows))
            return self.main("check", "--file", self.file, "--names", names, "--source",
                             os.path.join(self.root, "source"))

        status, out = check("*", "cli.*", "cli.plain", "ui-gear", "core.fea.*", "cli.ring.flat*", "cli.ring.store",
                            "app.windows", "core.gpu.a", "core.gpu.*", "cli.ring.memory", "rvt.designs.0a1b",
                            "rvt.designs.*")
        self.assertEqual(status, 0, out)
        self.assertEqual(out.count("left out by this build"), 6, out)
        for row in ("cli.ring.flat", "core.fea", "core.fea.gone", "cli.gone", "cli.plain.*", "cli.ring.bent*",
                    "ui-gone", "geometry.suite.*"):
            status, out = check("cli.plain", row)
            self.assertEqual(status, 1, row)
            self.assertRegex(out, r"^" + re.escape(row) + " (is listed but no longer exists|fits no test)\n$")

    def test_the_repository_file(self):
        """The file's lines and, in a ctest, its rows against the tests of the
        build (TEST_CATEGORIES_NAMES, the end of the top CMakeLists.txt), and
        against what another platform's build has: checks run on Linux, so a
        row that is red only there would first be seen in a release."""
        file = os.path.join(HERE, "test-categories.tsv")
        names = os.environ.get("TEST_CATEGORIES_NAMES")
        against = ("--names", names, "--source", os.path.dirname(HERE)) if names else ()
        status, out = self.main("check", "--file", file, *against)
        self.assertEqual(status, 0, out)
        # (`check` reads the list with this class of ctest-fingerprints.py.)
        listed = gen.fingerprints.Categories.read(file)
        self.assertIn("sldprt.corpus", listed.groups)

        # A build that passes every registration over; and one with the tests
        # that cmake/ui-tests/shared registers under its own platform's name,
        # where the place of a row's test did register one.
        lists = {"no ctest": ""}
        if names:
            lists["the shared UI tests under the other platforms' names"] = "".join(
                re.sub(r"^app\.ui-(linux|windows|macos)-", f"app.ui-{platform}-", line)
                for platform in ("windows", "macos") for line in read(names).splitlines(keepends=True))
        for what, text in lists.items():
            other = os.path.join(self.root, "names.txt")
            with open(other, "w", encoding="utf-8") as f:
                f.write(text)
            status, out = self.main("check", "--file", file, "--names", other, "--source", os.path.dirname(HERE))
            self.assertEqual(status, 0, f"red on another platform, in a build with {what}: the CMake file that "
                                        f"registers the row's test does not show its name\n{out}")
            self.assertRegex(out, r"(?m)^app\.ui-linux-\S+: left out by this build", what)


if __name__ == "__main__":
    unittest.main()

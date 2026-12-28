#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The DRAW cases' runner (draw_cases.py) on small synthetic cases of our own
(mitcad#7077), its work in the folder scratch under --work, made anew by each
run:

  test_draw_cases.py --work DIR
        with a stand-in for DRAWEXE, in every build: what the runner makes of
        the ways a case ends, of the table and of the list of noisy cases;
  test_draw_cases.py --work DIR --draw <draw.sh>
        with the build's DRAWEXE: self-test/shared and self-test/occt, in each
        a rounded cube that passes and one that asks for the wrong number of
        faces and fails against its table. Exit status 77 (a skipped test)
        without a DRAWEXE.
"""

import os
import shutil
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.realpath(__file__))
sys.path.insert(0, HERE)
import draw_cases  # noqa: E402  (beside this file)

WORK = ""
DRAW = ""

# The stand-in's DRAWEXE. It reads the case's script for lines
# "# stand-in: <what> <argument>" and does them, in place of DRAW's Tcl. As
# DRAWEXE it ends with status 0 whatever a script gives `exit`; how a shared
# script ended is what shared-case.tcl prints.
STAND_IN = r'''
import os, re, signal, sys, time
wrapper = os.path.basename(sys.argv[-1])
assert sys.argv[1:-1] == ["-b", "-f"], sys.argv
assert "DISPLAY" not in os.environ and "WAYLAND_DISPLAY" not in os.environ
def end(status):
    if wrapper == "shared-case.tcl":
        print(f"\nDRAW CASE ENDED {status}", flush=True)
    sys.exit(0)
def does(script):
    for line in open(script, encoding="utf-8"):
        match = re.match(r"# stand-in: (\w+) ?(.*)", line)
        if not match:
            continue
        what, argument = match.groups()
        if what == "print":
            print(argument, flush=True)
        elif what == "error":
            print("Tcl error: " + argument, flush=True)
            end(1)
        elif what == "exit":
            end(int(argument))
        elif what == "vanish":
            sys.exit(int(argument))
        elif what == "sleep":
            time.sleep(float(argument))
        elif what == "signal":
            os.kill(os.getpid(), int(argument))
        elif what == "where":
            print("RESULT where " + os.path.basename(os.getcwd()))
if wrapper == "occt-judge.tcl":
    for line in open(os.environ["MITCAD_DRAW_LOGS"], encoding="utf-8"):
        group, grid, case, log = line.rstrip("\n").split("\t")
        text = open(log, encoding="utf-8").read()
        status = "OK"
        if "could not be found" in text:
            status = "SKIPPED (data file is missing)"
        elif "Error :" in text or "Process killed by elapsed limit" in text:
            status = "FAILED (error)"
        elif "TEST COMPLETED" not in text:
            status = "FAILED (no final message is found)"
        print(f"JUDGED\t{group}/{grid}/{case}\t{status}")
else:
    assert wrapper in ("shared-case.tcl", "occt-case.tcl"), wrapper
    does(os.environ["MITCAD_DRAW_SCRIPT"])
    end(0)
'''


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


class Runs(unittest.TestCase):
    """Starts the runner as the tests do."""

    def run_kind(self, kind, folder, *arguments, draw=None, **variables):
        """(exit status, output) of a run on the folder; its table is at
        self.table."""
        work = os.path.join(WORK, "runs", self.id().rpartition(".")[2])
        env = {k: v for k, v in os.environ.items()
               if k not in ("MITCAD_DRAW_CASES", "MITCAD_DRAW_OCCT_TESTS", "MITCAD_DRAW_JOBS", "CSF_TestDataPath",
                            "MITCAD_OCCT_TEST_DATA")}
        # A display that must not reach DRAWEXE.
        env.update({"DISPLAY": ":nowhere", "PYTHONDONTWRITEBYTECODE": "1"})
        if folder is not None:
            env["MITCAD_DRAW_CASES" if kind == "shared" else "MITCAD_DRAW_OCCT_TESTS"] = folder
        env.update(variables)
        self.table = os.path.join(work, draw_cases.TABLE)
        done = subprocess.run([sys.executable, os.path.join(HERE, "draw_cases.py"), kind,
                               "--draw", DRAW if draw is None else draw, "--work", work, "--jobs", "2", *arguments],
                              env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=300)
        return done.returncode, done.stdout

    def against(self, kind, folder, table, noisy=None):
        """A run against a stored table (its text)."""
        write(os.path.join(folder, draw_cases.TABLE), table)
        write(os.path.join(folder, draw_cases.NOISY), "# the noisy cases\n" + (noisy or ""))
        return self.run_kind(kind, folder)

    def one_passes_one_fails(self, kind, folder, passes, fails, status, number):
        """The two cases of a folder: without a table, against this run's own,
        against one in which the failing case passed, and with another number
        of the passing one, noisy and not. status: a case's status that passed
        and failed; number: a text of the passing case's values."""
        code, out = self.run_kind(kind, folder)
        self.assertEqual(code, 1, out)
        self.assertIn("no table", out)
        self.assertIn("2 cases", out)
        self.assertIn("1 pass, 1 fail", out)
        table = read(self.table)
        rows = draw_cases.read_table(self.table)
        self.assertEqual((rows[passes][0], rows[fails][0]), status, table)
        self.assertIn(number, " | ".join(rows[passes][1]), table)

        code, out = self.against(kind, folder, table)
        self.assertEqual(code, 0, out)
        self.assertIn("0 passed and fail now, 0 other numbers", out)

        code, out = self.against(kind, folder, table.replace(f"{fails}\t{status[1]}", f"{fails}\t{status[0]}"))
        self.assertEqual(code, 1, out)
        self.assertIn(f"FAIL: {fails}: {status[0]} in the table, now {status[1]}", out)
        self.assertNotIn(f"FAIL: {passes}", out)

        other = table.replace(number, number.replace("991", "992"))
        code, out = self.against(kind, folder, other)
        self.assertEqual(code, 0, out)
        self.assertIn(f"other numbers: {passes}: ", out)

        code, out = self.against(kind, folder, other, noisy=f"{passes}  # differs from run to run\n")
        self.assertEqual(code, 0, out)
        self.assertNotIn(f"other numbers: {passes}: ", out)


class WithDraw(Runs):
    """On the build's DRAWEXE."""

    def setUp(self):
        self.addCleanup(self.tell)

    def tell(self):
        """What DRAWEXE said in the last run, for a failure's log."""
        logs = os.path.join(os.path.dirname(self.table), draw_cases.LOGS)
        if os.path.isfile(logs):
            print(draw_cases.read_text(logs))

    def test_shared(self):
        folder = shutil.copytree(os.path.join(HERE, "self-test", "shared"), os.path.join(WORK, "shared"))
        self.one_passes_one_fails("shared", folder, "rounded-box", "six-faces", ("pass", "fail"), "volume 991.416")
        rows = draw_cases.read_table(self.table)
        self.assertEqual(rows["rounded-box"][1][:2], ["valid 1", "faces 7"])

    def test_occt(self):
        folder = shutil.copytree(os.path.join(HERE, "self-test", "occt"), os.path.join(WORK, "occt", "tests"))
        self.one_passes_one_fails("occt", folder, "blend/own/rounded_box", "blend/own/six_faces", ("OK", "FAILED"),
                                  "Mass : 991.416")


class WithStandIn(Runs):
    """On the stand-in."""

    def folder(self, scripts):
        """A folder of scripts, each given as its stand-in lines."""
        folder = os.path.join(WORK, "cases", self.id().rpartition(".")[2])
        for name, lines in scripts.items():
            write(os.path.join(folder, name), "".join(f"# stand-in: {line}\n" for line in lines))
        return folder

    def occt_folder(self, scripts, lists=None):
        folder = self.folder(scripts)
        for group in draw_cases.GROUPS:
            write(os.path.join(folder, group, "grids.list"), (lists or {}).get(group, "# none\n"))
        return folder

    def test_shared(self):
        folder = self.folder({"good.tcl": ["print RESULT volume 991.416", "print RESULT faces 7"],
                              "bad.tcl": ["print RESULT faces 7", "error 7 faces, not 6"],
                              "data.txt": ["exit 9"]})
        self.one_passes_one_fails("shared", folder, "good", "bad", ("pass", "fail"), "volume 991.416")

    def test_occt(self):
        folder = self.occt_folder({"blend/own/good": ["print Mass :         991.416", "print TEST COMPLETED"],
                                   "blend/own/bad": ["print Error : not 6 faces", "print TEST COMPLETED"],
                                   "blend/own/begin": ["exit 9"], "blend/unlisted/A1": ["exit 9"]},
                                  {"blend": "# the grids\n001 own\n"})
        self.one_passes_one_fails("occt", folder, "blend/own/good", "blend/own/bad", ("OK", "FAILED"),
                                  "Mass : 991.416")

    def test_ways_to_fail(self):
        folder = self.folder({"base/slow.tcl": ["print RESULT started 1", "sleep 600"],
                              "killed.tcl": ["print RESULT started 1", "signal 9"],
                              "silent.tcl": ["print nothing to tell"],
                              "status.tcl": ["print RESULT started 1", "exit 3"],
                              "error.tcl": ["print RESULT started 1", "error 7 faces, not 6"],
                              # DRAW's own exit in the middle of a script.
                              "vanished.tcl": ["print RESULT started 1", "vanish 0"],
                              "late.tcl": ["print RESULT started 1", "print DRAW CASE ENDED 0", "vanish 2"],
                              "own-exit.tcl": ["print RESULT started 1", "exit 0", "error not reached"],
                              "base/where.tcl": ["where"]})
        names = ("base/slow", "killed", "silent", "status", "error", "vanished", "late", "own-exit", "base/where")
        write(os.path.join(folder, draw_cases.TABLE), "".join(f"{name}\tpass\n" for name in names))
        code, out = self.run_kind("shared", folder, "--limit", "8")
        self.assertEqual(code, 1, out)
        for text in ("2 pass, 7 fail",
                     "FAIL: base/slow: pass in the table, now fail Process killed by elapsed limit (8 s)",
                     "FAIL: killed: pass in the table, now fail DRAWEXE ended on signal 9",
                     "FAIL: silent: pass in the table, now fail no RESULT line",
                     "FAIL: status: pass in the table, now fail exit status 3",
                     "FAIL: error: pass in the table, now fail Tcl error: 7 faces, not 6",
                     "FAIL: vanished: pass in the table, now fail DRAWEXE ended before its script",
                     "FAIL: late: pass in the table, now fail exit status 2 after its script had ended",
                     "7 case(s) passed in the table"):
            self.assertIn(text, out)
        rows = draw_cases.read_table(self.table)
        # In its own folder, and what it printed before it was stopped is kept.
        self.assertEqual(rows["base/where"], ("pass", ["where base"]))
        self.assertEqual(rows["own-exit"], ("pass", ["started 1"]))
        self.assertEqual(rows["base/slow"], ("fail", ["started 1"]))

    def test_new_gone_and_mended(self):
        folder = self.folder({"new.tcl": ["print RESULT a 1"], "mended.tcl": ["print RESULT a 1"]})
        code, out = self.against("shared", folder, "mended\tfail\nold\tpass\ta 1\n")
        self.assertEqual(code, 0, out)
        for text in ("new: new: pass", "gone: old: pass", "passes now: mended: fail in the table"):
            self.assertIn(text, out)

    def test_grid_of_another_ones_scripts(self):
        folder = self.occt_folder({"blend/own/A1": ["print TEST COMPLETED"],
                                   "blend/own/A2": ["print File a.brep could not be found"]},
                                  {"blend": "001 own\n002 again\n"})
        write(os.path.join(folder, "blend", "again", "cases.list"), "../own\n")
        code, out = self.against("occt", folder, "blend/own/A1\tOK\nblend/own/A2\tOK\nblend/again/A1\tOK\n"
                                                 "blend/again/A2\tSKIPPED\n")
        self.assertEqual(code, 0, out)
        self.assertIn("4 cases", out)
        self.assertIn("2 pass, 0 fail, 2 without their data", out)
        self.assertIn("not run: blend/own/A2: OK in the table", out)
        self.assertNotIn("not run: blend/again/A2", out)

    def test_nothing_to_run(self):
        for kind in ("shared", "occt"):
            code, out = self.run_kind(kind, None)
            self.assertEqual((code, "is not set" in out), (77, True), out)
            code, out = self.run_kind(kind, WORK, draw="")
            self.assertEqual((code, "MITCAD_OCCT_DRAW" in out), (77, True), out)
            code, out = self.run_kind(kind, os.path.join(WORK, "no-such-folder"))
            self.assertEqual((code, "names no folder" in out), (1, True), out)
        empty = os.path.join(WORK, "empty")
        os.makedirs(empty, exist_ok=True)
        code, out = self.run_kind("shared", empty)
        self.assertEqual((code, "no DRAW script" in out), (1, True), out)
        code, out = self.run_kind("occt", empty)
        self.assertEqual((code, "not the folder of OCCT's tests" in out), (1, True), out)

    def test_parts_and_long_cases(self):
        names = [f"case{n}" for n in range(7)]
        folder = self.folder({name + ".tcl": ["print RESULT a 1"] for name in names})
        write(os.path.join(folder, draw_cases.LONG), "# slow\ncase6  # minutes\n")
        write(os.path.join(folder, draw_cases.SECONDS), "case0\t30\ncase1\t4\ncase2\t4\ncase6\t700\n")
        write(os.path.join(folder, draw_cases.TABLE), "".join(f"{name}\tpass\ta 1\n" for name in names + ["old"]))
        ran = []
        for options, count, gone in ((("--long", "skip", "--part", "1/2"), 1, True),
                                     (("--long", "skip", "--part", "2/2"), 5, False),
                                     (("--long", "only"), 1, False)):
            code, out = self.run_kind("shared", folder, *options)
            self.assertEqual(code, 0, out)
            self.assertIn(f"{count} cases of", out)
            self.assertIn("0 passed and fail now, 0 other numbers, 0 new", out)
            # Said by one test alone, and no other part's case is called gone.
            self.assertEqual("gone: old: " in out, gone, out)
            self.assertIn("1 gone" if gone else "0 gone", out)
            rows = draw_cases.read_table(self.table)
            self.assertEqual(set(draw_cases.read_seconds(os.path.join(os.path.dirname(self.table),
                                                                      draw_cases.SECONDS))), set(rows))
            ran.append(sorted(rows))
        self.assertEqual(ran, [["case0"], names[1:6], ["case6"]])

        code, out = self.run_kind("shared", folder, "--long", "skip", "--part", "9/9")
        self.assertEqual((code, "nothing in part 9 of 9" in out), (0, True), out)
        write(os.path.join(folder, draw_cases.LONG), "")
        code, out = self.run_kind("shared", folder, "--long", "only")
        self.assertEqual((code, "names no case" in out), (77, True), out)
        code, out = self.run_kind("shared", folder, "--part", "3/2")
        self.assertEqual((code, "a part is I/N" in out), (2, True), out)

    def test_accept(self):
        into = os.path.join(WORK, "accept", "into")
        works = [os.path.join(WORK, "accept", name) for name in ("a", "b")]
        write(os.path.join(into, draw_cases.TABLE), "kept\tpass\ta 1\nchanged\tpass\ta 1\n")
        write(os.path.join(works[0], draw_cases.TABLE), "changed\tpass\ta 2\n")
        write(os.path.join(works[0], draw_cases.SECONDS), "changed\t3\n")
        write(os.path.join(works[1], draw_cases.TABLE), "new\tfail\n")
        done = subprocess.run([sys.executable, os.path.join(HERE, "draw_cases.py"), "accept", "--into", into,
                               "--runs", *works],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("2 cases of 2 run(s): 1 new, 1 changed; 3 in all", done.stdout)
        self.assertEqual(draw_cases.read_table(os.path.join(into, draw_cases.TABLE)),
                         {"kept": ("pass", ["a 1"]), "changed": ("pass", ["a 2"]), "new": ("fail", [])})
        self.assertEqual(draw_cases.read_seconds(os.path.join(into, draw_cases.SECONDS)), {"changed": 3.0})

    def test_a_copy_of_the_program_in_the_temporary_folder(self):
        # An installed package whose DRAWEXE says what it finds beside itself.
        package = os.path.join(WORK, "package")
        tools = os.path.join(package, "tools", "opencascade")
        program = os.path.join(tools, "DRAWEXE")
        write(program, '#!/usr/bin/env bash\nroot=$(cd "$(dirname "$0")/../.." && pwd)\n'
                       'echo "RESULT root $root"\n'
                       'echo "RESULT holds $(cat "$root/lib/libTKown.so" "$root/lib/libother.so.1" '
                       '"$root/share/opencascade/resources/own/script")"\n'
                       f'exec "{sys.executable}" "{os.path.join(WORK, "stand-in.py")}" "$@"\n')
        os.chmod(program, 0o755)
        write(os.path.join(tools, "draw.sh"), 'exec "$(dirname "$0")/DRAWEXE" "$@"\n')
        write(os.path.join(package, "lib", "libTKown.so.1"), "own ")
        os.symlink("libTKown.so.1", os.path.join(package, "lib", "libTKown.so"))
        write(os.path.join(package, "lib", "libother.so.1"), "other ")
        write(os.path.join(package, "share", "opencascade", "resources", "own", "script"), "script")
        temporary = os.path.join(WORK, "temporary")
        os.makedirs(temporary)
        folder = self.folder({"a.tcl": ["print from a"], "b.tcl": ["print from b", "error no b"]})
        write(os.path.join(folder, draw_cases.TABLE), "a\tpass\nb\tpass\n")
        code, out = self.run_kind("shared", folder, draw=os.path.join(tools, "draw.sh"), TMPDIR=temporary)
        self.assertEqual(code, 1, out)
        root, holds = draw_cases.read_table(self.table)["a"][1]
        self.assertTrue(root.startswith(f"root {temporary}{os.sep}"), root)
        self.assertEqual(holds, "holds own other script")
        # Nothing stays there, and a failing case's log is where its line says.
        self.assertEqual(os.listdir(temporary), [])
        work = os.path.dirname(self.table)
        logs = os.path.join(work, draw_cases.LOGS)
        self.assertEqual(set(os.listdir(work)), {draw_cases.TABLE, draw_cases.SECONDS, draw_cases.LOGS})
        self.assertIn(f"its log: === b in {logs}", out)
        self.assertIn("from b\nTcl error: no b\n", read(logs).partition("=== b\n")[2])

    def test_draw_that_does_not_start(self):
        # draw.sh is there and the program beside it is not.
        draw = os.path.join(WORK, "no-program", "draw.sh")
        write(draw, f'exec "{os.path.join(WORK, "no-program", "DRAWEXE")}" "$@"\n')
        shared = self.folder({f"case{n}.tcl": ["print RESULT a 1"] for n in range(5)})
        write(os.path.join(shared, draw_cases.TABLE), "".join(f"case{n}\tpass\ta 1\n" for n in range(5)))
        occt = self.occt_folder({f"blend/own/A{n}": ["print TEST COMPLETED"] for n in range(5)}, {"blend": "001 own\n"})
        for kind, folder in (("runs", None), ("shared", shared), ("occt", occt)):
            code, out = self.run_kind(kind, folder, draw=draw)
            self.assertEqual(code, 1, out)
            self.assertIn("FAIL: DRAWEXE does not start: exit status 127: ", out)
            self.assertEqual(out.count("exit status 127"), 1, out)

    def test_all_fail_alike(self):
        folder = self.folder({f"case{n}.tcl": ["error no plugin"] for n in range(5)})
        code, out = self.against("shared", folder, "".join(f"case{n}\tpass\ta 1\n" for n in range(5)))
        self.assertEqual(code, 1, out)
        self.assertIn("FAIL: all 5 cases alike: fail Tcl error: no plugin; the first one's log: ", out)
        self.assertEqual(out.count("no plugin"), 1, out)
        self.assertIn("5 case(s) passed in the table and fail now", out)

    def test_numbers_to_six_digits(self):
        same = draw_cases.same_value
        self.assertTrue(same("volume 1234.56789", "volume 1234.56780"))
        self.assertTrue(same("volume 1.5e3 faces 7", "volume 1500.0 faces 7"))
        self.assertTrue(same("gap 1e-12", "gap -3e-9"))
        self.assertFalse(same("volume 1234.56", "volume 1234.57"))
        self.assertFalse(same("faces 7", "faces 8"))
        self.assertFalse(same("volume 1", "mass 1"))
        self.assertFalse(same("volume error", "volume 1"))
        # A digit in a name is no number.
        self.assertFalse(same("volume_r1 5", "volume_r2 5"))
        self.assertEqual(draw_cases.differences(["a 1", "b 2"], ["a 1"]), ["1 values, were 2"])


def main():
    global WORK, DRAW
    arguments = sys.argv[1:]
    given = dict(zip(arguments[::2], arguments[1::2]))
    if len(arguments) % 2 or set(given) - {"--work", "--draw"} or "--work" not in given:
        print(__doc__)
        return 2
    WORK = os.path.join(os.path.realpath(given["--work"]), "scratch")
    if "--draw" in given:
        DRAW = given["--draw"]
        if not os.path.isfile(DRAW):
            print("draw cases self-test: skipped (no DRAWEXE: the build has MITCAD_OCCT_DRAW off)")
            return 77
        tests = WithDraw
    else:
        tests = WithStandIn
    # A table stored by the last run would be found by this one.
    shutil.rmtree(WORK, ignore_errors=True)
    os.makedirs(WORK)
    if tests is WithStandIn:
        write(os.path.join(WORK, "stand-in.py"), STAND_IN)
        DRAW = os.path.join(WORK, "draw.sh")
        write(DRAW, f'exec "{sys.executable}" "{os.path.join(WORK, "stand-in.py")}" "$@"\n')
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(tests))
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main())

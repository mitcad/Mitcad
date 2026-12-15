#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A failed UI test's failure line and crash reports (tools/ui-failure-line.py,
mitcad#4881) on fixture logs: the app's TestDriver FAIL line, the test's own
FAIL line, a crash with its report's first frames, a time limit, and a log
with only the graphics driver's notices at the app's end, which are never
the line."""

import os
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "ui-failure-line.py")

# What every UI test's app prints at its end: no failure.
NOTICES = (
    "\x1b[33;1mTKOpenGl | Type: Error | ID: 1282 | Severity: Low | Message:\x1b[0m\n"
    "  Unhandled GL error: GL_INVALID_OPERATION\n"
    "Unhandled GL error: GL_INVALID_OPERATION\n"
    "a Window is created without a EGL Surface\n"
    "\x1b[33;1mFont_FontMgr, warning: unable to find font 'Segoe UI' [bold]; 'Arial' is used instead\x1b[0m\n"
)

REPORT = (
    "MitCad 1.0 (debug)\n"
    "signal: SIGSEGV\n"
    "address: 0x0\n"
    "stack:\n"
    "/x/mitcad(_ZN12_GLOBAL__N_111writeReportEiPv+0x51) [0x1]\n"
    "/x/mitcad(_ZN12_GLOBAL__N_18onSignalEiP9siginfo_tPv+0x2b) [0x2]\n"
    "/lib/x86_64-linux-gnu/libc.so.6(__restore_rt+0x0) [0x3]\n"
    "/x/mitcad(_ZN6mitcad6Viewer4drawEv+0x10) [0x4]\n"
    "/x/mitcad(_ZN6mitcad6Viewer5paintEv+0x20) [0x5]\n"
    "actions:\n"
    "Extrude\n"
    "end\n"
)


class UiFailureLine(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("UI_FAILURE_LINE_WORK"))
        self.logs = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name, text, age=0.0):
        path = os.path.join(self.logs, name)
        with open(path, "w") as f:
            f.write(text)
        if age:
            t = time.time() - age
            os.utime(path, (t, t))
        return path

    def run_script(self, *args, tsv=None):
        cmd = [sys.executable, "-I", SCRIPT, "--logs", self.logs, "--seconds", "100"] + list(args)
        if tsv:
            cmd += ["--tsv", tsv]
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    def test_test_driver_fail_line_wins_over_the_notices(self):
        self.write("ui-a.log", "ok   step one\nFAIL: 'TestDriver: done' is not in the log\n" + NOTICES +
                   "the application's log: /x/ui-a.app.log\n")
        self.write("ui-a.app.log", "Sync 3\nTestDriver: FAIL line 90: '^Marker at 3 of 13$' is not in the log\n" +
                   NOTICES)
        out = self.run_script("--name", "a", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-a (FAIL): TestDriver: FAIL line 90: '^Marker at 3 of 13$' is not in the log\n")

    def test_own_fail_line(self):
        self.write("ui-b.log", "ok   step one\nFAIL: the panel is higher than its view\n" + NOTICES)
        out = self.run_script("--name", "ui-b", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-b (FAIL): FAIL: the panel is higher than its view\n")

    def test_only_notices_is_never_a_notice(self):
        self.write("ui-c.log", "ok   step one\nmitcad-cli: steps[2]: expected dof = 1, got 2\n" + NOTICES)
        out = self.run_script("--name", "c", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-c (FAIL): mitcad-cli: steps[2]: expected dof = 1, got 2\n")
        self.write("ui-d.log", "ok   step one\nok   step two\n" + NOTICES)
        out = self.run_script("--name", "d", "--result", "FAIL", "--status", "3")
        self.assertNotIn("GL_INVALID", out)
        self.assertNotIn("EGL", out)
        self.assertEqual(out, "   ui-d (FAIL): exited with status 3, no failure line; its output's last line: "
                              "ok   step two\n")

    def test_time_limit_names_the_part(self):
        self.write("ui-e.log", "--- Docked\nok   step one\n--- Floating\n" + NOTICES)
        out = self.run_script("--name", "e", "--result", "TIMEOUT", "--status", "124", "--limit", "300")
        self.assertEqual(out, "   ui-e (TIMEOUT): stopped at its time limit of 300 s, in: Floating\n")

    def test_crash_line_report_and_frames(self):
        self.write("ui-f.log", "ok   step one\n" + NOTICES +
                   "the crash report: " + os.path.join(self.logs, "ui-f.crash") + "\n")
        self.write("ui-f.app.log", "MitCad crashed: SIGSEGV; crash report: /tmp/mitcad-ui-data.x/crashes/crash-1.crash\n")
        self.write("ui-f.crash", REPORT)
        tsv = os.path.join(self.logs, "ui-failures.tsv")
        out = self.run_script("--name", "f", "--result", "FAIL", "--status", "139", tsv=tsv)
        self.assertEqual(out.splitlines(), [
            "   ui-f (FAIL): MitCad crashed: SIGSEGV",
            "   crash report (SIGSEGV): check-logs/ui-f.crash, its first frames:",
            "     at /x/mitcad(_ZN6mitcad6Viewer4drawEv+0x10) [0x4]",
            "     at /x/mitcad(_ZN6mitcad6Viewer5paintEv+0x20) [0x5]",
        ])
        with open(tsv) as f:
            rows = [ln.rstrip("\n").split("\t") for ln in f]
        self.assertEqual(rows[0], ["name", "result", "line", "crash", "frames"])
        self.assertEqual(rows[1], ["ui-f", "FAIL", "MitCad crashed: SIGSEGV", "ui-f.crash",
                                   "/x/mitcad(_ZN6mitcad6Viewer4drawEv+0x10) [0x4] | "
                                   "/x/mitcad(_ZN6mitcad6Viewer5paintEv+0x20) [0x5]"])

    def test_crashed_during_a_step_gains_the_signal(self):
        self.write("ui-g.log", "FAIL: crashed during 'Extrude'\nMitCad crashed: SIGABRT; crash report: /tmp/x.crash\n")
        out = self.run_script("--name", "g", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-g (FAIL): FAIL: crashed during 'Extrude' (MitCad crashed: SIGABRT)\n")

    def test_an_earlier_runs_files_are_left_out(self):
        self.write("ui-h.log", "FAIL: Mitcad window did not appear\n")
        self.write("ui-h.app.log", "TestDriver: FAIL line 3: an earlier run\n", age=3600)
        self.write("ui-h.crash", REPORT, age=3600)
        out = self.run_script("--name", "h", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-h (FAIL): FAIL: Mitcad window did not appear\n")


if __name__ == "__main__":
    unittest.main()

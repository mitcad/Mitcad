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
        # UTF-8, not the locale's code page: Windows' cp1252 cannot write the
        # pictures' first byte (U+0089).
        with open(path, "w", encoding="utf-8") as f:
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

    def test_slow_steps_are_never_the_failure(self):
        # mitcad#5740: a step's text may hold what a failure line holds.
        self.write("ui-s.log", "ok   step one\nFAIL: the panel is higher than its view\n" +
                   "slow step s.mitcad-ui:4 (2.0 s, TestDriver): expect-never 'TestDriver: FAIL'\n")
        self.write("ui-s.app.log", "TestDriver: slow step s.mitcad-ui:4 (2.0 s): expect-never 'TestDriver: FAIL'\n")
        out = self.run_script("--name", "s", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-s (FAIL): FAIL: the panel is higher than its view\n")
        self.write("ui-t.log", "ok   step one\nslow step t.mitcad-ui:9 (3.0 s, TestDriver): wait-log 'failed' 3\n")
        out = self.run_script("--name", "t", "--result", "FAIL", "--status", "3")
        self.assertEqual(out, "   ui-t (FAIL): exited with status 3, no failure line; its output's last line: "
                              "ok   step one\n")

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
        self.assertEqual(rows[0], ["name", "result", "line", "crash", "frames", "pictures", "backtraces"])
        self.assertEqual(rows[1], ["ui-f", "FAIL", "MitCad crashed: SIGSEGV", "ui-f.crash",
                                   "/x/mitcad(_ZN6mitcad6Viewer4drawEv+0x10) [0x4] | "
                                   "/x/mitcad(_ZN6mitcad6Viewer5paintEv+0x20) [0x5]", "", ""])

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

    def test_the_pictures_of_the_screen_are_named(self):
        # mitcad#5742: the app's test driver's picture and the test's own
        # (ui_capture) are named under the line and in the TSV row; an
        # earlier run's is left out, and the place the test printed is never
        # the line.
        picture = os.path.join(self.logs, "ui-i.fail-12.png")
        self.write("ui-i.log", "ok   step one\nFAIL: the panel did not open\n"
                   f"the screen at the failure: {picture}\n" + NOTICES)
        self.write("ui-i.app.log", "TestDriver: FAIL line 7: 'Panel shown' is not in the log\n"
                   "TestDriver: the screen at the failure (the screen, 1600 x 1000, 120 kB): "
                   + os.path.join(self.logs, "ui-i.fail-7.png") + "\n")
        self.write("ui-i.fail-7.png", "\x89PNG")
        self.write("ui-i.fail-12.png", "\x89PNG")
        self.write("ui-i.fail-3.png", "\x89PNG", age=3600)
        tsv = os.path.join(self.logs, "ui-failures.tsv")
        out = self.run_script("--name", "i", "--result", "FAIL", "--status", "1", tsv=tsv)
        self.assertEqual(out.splitlines(), [
            "   ui-i (FAIL): TestDriver: FAIL line 7: 'Panel shown' is not in the log",
            "   the screen at the failure: check-logs/ui-i.fail-12.png",
            "   the screen at the failure: check-logs/ui-i.fail-7.png",
        ])
        with open(tsv) as f:
            rows = [ln.rstrip("\n").split("\t") for ln in f]
        self.assertEqual(rows[1][-2:], ["ui-i.fail-12.png,ui-i.fail-7.png", ""])
        # Without a FAIL line, the printed place is never the last resort's line.
        self.write("ui-j.log", f"ok   step one\nthe screen at the failure: {picture}\n")
        out = self.run_script("--name", "j", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-j (FAIL): exited with status 1, no failure line; its output's last line: "
                              "ok   step one\n")

    def test_the_backtraces_of_a_crash_are_named(self):
        # mitcad#5742: the backtraces gdb read from the crash's core dumps
        # (ui-<name>.crash-<n>.txt) are named under the line and in the TSV
        # row, an earlier run's left out; the printed place is never the line.
        backtrace = os.path.join(self.logs, "ui-k.crash-1.txt")
        self.write("ui-k.log", "ok   step one\nFAIL: crashed during 'Extrude'\n"
                   f"the backtrace of every thread at a crash: {backtrace}\n")
        self.write("ui-k.crash-1.txt", "Thread 1 (LWP 7):\n#0  0x1 in mitcad::Viewer::draw ()\n")
        self.write("ui-k.crash-2.txt", "an earlier run's\n", age=3600)
        tsv = os.path.join(self.logs, "ui-failures.tsv")
        out = self.run_script("--name", "k", "--result", "FAIL", "--status", "1", tsv=tsv)
        self.assertEqual(out.splitlines(), [
            "   ui-k (FAIL): FAIL: crashed during 'Extrude'",
            "   the backtrace of every thread at a crash: check-logs/ui-k.crash-1.txt",
        ])
        with open(tsv) as f:
            rows = [ln.rstrip("\n").split("\t") for ln in f]
        self.assertEqual(rows[1][-1], "ui-k.crash-1.txt")
        self.write("ui-l.log", f"ok   step one\nthe backtrace of every thread at a crash: {backtrace}\n")
        out = self.run_script("--name", "l", "--result", "FAIL", "--status", "1")
        self.assertEqual(out, "   ui-l (FAIL): exited with status 1, no failure line; its output's last line: "
                              "ok   step one\n")

    def test_the_terminate_path_is_not_the_first_frames(self):
        # A "pure virtual method called" at the app's end: the geometry's
        # signal dispatch, the C library's trampoline and the C++ runtime's
        # terminate path, unnamed, come before the crash's own frames; they
        # are left out at the top, not further down.
        self.write("ui-m.log", "ok   step one\n" +
                   "the crash report: " + os.path.join(self.logs, "ui-m.crash") + "\n")
        self.write("ui-m.app.log", "MitCad crashed: SIGABRT; crash report: /tmp/x.crash\n")
        self.write("ui-m.crash", (
            "MitCad 1.0 (debug)\n"
            "signal: SIGABRT\n"
            "stack:\n"
            "/x/mitcad(_ZN6mitcad5crash6detail11writeReportEiPKv+0x318) [0x1]\n"
            "/x/mitcad(_ZN6mitcad5crash6detail8onSignalEiP9siginfo_tPv+0x93) [0x2]\n"
            "/x/mitcad(_ZN6mitcad8geometry6detail19call_signal_handlerERK9sigactioniP9siginfo_tPv+0x46) [0x3]\n"
            "/x/mitcad(_ZN6mitcad8geometry6detail26dispatch_occt_signal_abortEiP9siginfo_tPv+0x35) [0x4]\n"
            "/lib/libc.so.6(+0x45cb0) [0x5]\n"
            "/lib/libc.so.6(pthread_kill+0x11c) [0x6]\n"
            "/lib/libc.so.6(gsignal+0x1e) [0x7]\n"
            "/lib/libc.so.6(abort+0x27) [0x8]\n"
            "/x/mitcad(_ZN6mitcad5crash6detail11onTerminateEv+0xc0) [0x9]\n"
            "/x/mitcad(_ZN6mitcad8geometry6detail30dispatch_occt_signal_terminateEv+0xaa) [0xa]\n"
            "/lib/libstdc++.so.6(+0xc364a) [0xb]\n"
            "/lib/libstdc++.so.6(_ZSt10unexpectedv+0x0) [0xc]\n"
            "/lib/libstdc++.so.6(+0xc4543) [0xd]\n"
            "/x/mitcad(_ZN6mitcad6Viewer5closeEv+0x37) [0xe]\n"
            "/lib/libc.so.6(+0x1234) [0xf]\n"
            "actions:\n"
            "end\n"))
        out = self.run_script("--name", "m", "--result", "FAIL", "--status", "134")
        self.assertEqual(out.splitlines(), [
            "   ui-m (FAIL): MitCad crashed: SIGABRT",
            "   crash report (SIGABRT): check-logs/ui-m.crash, its first frames:",
            "     at /x/mitcad(_ZN6mitcad6Viewer5closeEv+0x37) [0xe]",
            "     at /lib/libc.so.6(+0x1234) [0xf]",
        ])


if __name__ == "__main__":
    unittest.main()

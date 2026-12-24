#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The failure line of a UI test that did not pass, and its crash reports
(mitcad#4881; tools/check-all.sh runs it for each failed UI test).

    ui-failure-line.py --logs DIR --name NAME --result FAIL|TIMEOUT --status N
                       [--seconds S] [--limit L] [--tsv FILE]

DIR is the check's log folder (MITCAD_UI_LOG_DIR of the test): the test's
own output ui-<NAME>.log, the application's logs the test kept
(ui-<NAME>.app.log, ui-<NAME>.<instance>.app.log) and the crash reports it
kept (ui-<NAME>.crash, ui-<NAME>.<n>.crash; tools/ui-test-lib.sh). Files
older than the run (its end, the newest of them, less --seconds) are an
earlier run's and left out.

The line, in this order:
  1. the first "TestDriver: FAIL" line (the app's test driver), in the
     test's output or in the application's logs;
  2. the test's first "FAIL" line (its own check, "FAIL: ...");
  3. the reason the test stopped: its time limit (--result TIMEOUT, with the
     part it was in, its output's last "--- " line), a crash (the app's
     "MitCad crashed: SIG..." line), no window;
  4. the first other line that names a failure (check failed, panicked at,
     expected ... got, error);
  5. else its exit status and its output's last line.
Graphics driver notices that every test's app prints at its end (an
unhandled GL error, a window without an EGL surface, a missing font) are
never chosen. A FAIL line of a crashed app gains the crash ("(MitCad
crashed: SIGSEGV)").

Prints the line for the check's own output ("   ui-NAME (FAIL): ..."), the
place of each picture of the screen at the failure the run left
(ui-NAME.fail-<line>.png, mitcad#5742: "   the screen at the failure:
check-logs/..."), the place of each backtrace of every thread at a crash
(ui-NAME.crash-<n>.txt, read by gdb from a core dump: "   the backtrace of
every thread at a crash: check-logs/..."), each crash report's place and
first frames, and appends a row to the TSV file (name, result, line, crash
reports, first frames joined by " | ", pictures, backtraces).
"""

import argparse
import glob
import os
import re
import sys

QUOTE_CHARS = 300
FRAMES = 10

ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
# Notices that are no failure: the graphics driver's at the app's end
# (TKOpenGl, Mesa, EGL), a font replaced, Qt's own warnings.
NOTICE = re.compile(
    r"GL_INVALID|Unhandled GL error|GL error|EGL Surface|\bEGL\b|TKOpenGl|OpenGl_|Font_FontMgr|"
    r"libEGL|\bMESA\b|\bglx\b|QStandardPaths|QOpenGL|xkbcommon|libpng warning|^\s*Message:\s*$",
    re.I)
TEST_DRIVER_FAIL = re.compile(r"TestDriver: FAIL\b")
OWN_FAIL = re.compile(r"^\s*FAIL\b")
CRASH = re.compile(r"MitCad crashed: SIG[A-Z]+|terminate called\b.*|Segmentation fault|\bAborted\b|"
                   r"crashed during '.*'")
NO_WINDOW = re.compile(r"window did not appear|no window", re.I)
OTHER = re.compile(r"check failed|panicked at|\bexpected\b.*\bgot\b|\berror\b|\bfailed\b", re.I)
# Lines that are the test library's own bookkeeping, not what happened.
BOOKKEEPING = re.compile(r"^(the application's log: |the crash report|the screen at the failure: |"
                         r"the backtrace of every thread at a crash: |note: |ok |ok-again |Sync \d+$)")
# Lines never the last line of output named in a line of the last resort.
LAST_SKIP = re.compile(r"^(the application's log: |the crash report|the screen at the failure: |"
                       r"the backtrace of every thread at a crash: |Sync \d+$)")
# A step's time over 1 s (mitcad#5740): what the test library prints at the
# test's end and the driver's own line. Never a failure, also when the step's
# text holds "TestDriver: FAIL" or "failed".
SLOW_STEP = re.compile(r"^(TestDriver: )?slow step ")
# The crash handler's own frames and the signal trampoline above the crash:
# also the geometry's signal dispatch in front of the handler, the C library's
# trampoline and the C++ runtime's terminate path without their names
# ("libc.so.6(+0x45cb0)"), so that the first frames are the crash's own (a
# "pure virtual method called" at the app's end showed ten frames of the
# handler's path and none of the code; check-all's ui_crash_signature keys
# its reruns under gdb by them).
HANDLER_FRAME = re.compile(r"writeReport|onSignal|onTerminate|__restore_rt|"
                           r"\(raise\+|\(abort\+|pthread_kill|\(gsignal\+|CrashHandler|"
                           r"call_signal_handler|dispatch_occt_signal|libc\.so\.6\(\+0x|"
                           r"libstdc\+\+\.so\.6\(\+0x|\(_ZSt9terminatev\+|\(_ZSt10unexpectedv\+")


def clean(line):
    return ANSI.sub("", line).replace("\r", "").replace("\t", " ").strip()


def cut(line):
    return line[:QUOTE_CHARS]


def read_lines(path):
    try:
        with open(path, errors="replace") as f:
            return [clean(ln) for ln in f]
    except OSError:
        return []


def fresh(paths, since):
    out = []
    for p in paths:
        try:
            if os.path.getmtime(p) >= since:
                out.append(p)
        except OSError:
            pass
    return sorted(out)


def run_files(logs, name, seconds):
    """The test's output, its kept application logs and crash reports of this run."""
    test_log = os.path.join(logs, f"ui-{name}.log")
    app_logs = [p for p in glob.glob(os.path.join(glob.escape(logs), f"ui-{name}.app.log")) +
                glob.glob(os.path.join(glob.escape(logs), f"ui-{name}.*.app.log"))
                if ".failed." not in os.path.basename(p) and not os.path.basename(p).endswith(".gdb.app.log")]
    crashes = [p for p in glob.glob(os.path.join(glob.escape(logs), f"ui-{name}.crash")) +
               glob.glob(os.path.join(glob.escape(logs), f"ui-{name}.*.crash"))
               if ".failed." not in os.path.basename(p)]
    since = 0.0
    if seconds is not None:
        times = []
        for p in [test_log] + app_logs + crashes:
            try:
                times.append(os.path.getmtime(p))
            except OSError:
                pass
        if times:
            # The run's start, with a margin for the clocks of a node's files.
            since = max(times) - seconds - 60
    return test_log, fresh(app_logs, since), fresh(crashes, since)


def run_kept(logs, name, seconds, pattern):
    """Files the run left beside its log, ui-<name><pattern>; an earlier
    run's left out as run_files leaves out its logs."""
    files = glob.glob(os.path.join(glob.escape(logs), f"ui-{name}{pattern}"))
    since = 0.0
    if seconds is not None:
        times = []
        for p in [os.path.join(logs, f"ui-{name}.log")] + files:
            try:
                times.append(os.path.getmtime(p))
            except OSError:
                pass
        if times:
            since = max(times) - seconds - 60
    return fresh(files, since)


def run_pictures(logs, name, seconds):
    """The pictures of the screen at the failure the run left (mitcad#5742):
    ui-<name>.fail-<line>.png, by the app's test driver or the test's
    ui_fail (tools/ui-test-lib.sh ui_capture)."""
    return run_kept(logs, name, seconds, ".fail-*.png")


def run_backtraces(logs, name, seconds):
    """The backtraces of every thread at a crash the run left (mitcad#5742):
    ui-<name>.crash-<n>.txt, read by gdb from a core dump (the test runner's
    --on-node side, or tools/ui-test-lib.sh ui_keep_backtraces)."""
    return run_kept(logs, name, seconds, ".crash-*.txt")


def first(lines, pattern):
    for ln in lines:
        if ln and pattern.search(ln) and not NOTICE.search(ln):
            return ln
    return None


def crash_text(line):
    """The crash part of a line, without the report's place in a folder that is gone."""
    m = CRASH.search(line)
    text = m.group(0) if m else line
    return text.split("; crash report:")[0].strip()


def choose(test_lines, app_lines, result, status, limit=None):
    """The failure line (see the module's text)."""
    test_lines = [ln for ln in test_lines if not SLOW_STEP.match(ln)]
    app_lines = [ln for ln in app_lines if not SLOW_STEP.match(ln)]
    crash = first(test_lines + app_lines, CRASH)
    line = first(test_lines, TEST_DRIVER_FAIL) or first(app_lines, TEST_DRIVER_FAIL)
    if line is None:
        line = first(test_lines, OWN_FAIL)
    if line is not None:
        if crash and "crash" in line.lower() and "SIG" not in line:
            sig = first(test_lines + app_lines, re.compile(r"MitCad crashed: SIG[A-Z]+"))
            if sig:
                line = f"{line} ({crash_text(sig)})"
        return cut(line)
    if result == "TIMEOUT":
        part = None
        for ln in test_lines:
            if ln.startswith("--- "):
                part = ln[4:]
        text = f"stopped at its time limit of {limit} s" if limit else "stopped at its time limit"
        return cut(f"{text}, in: {part}" if part else text)
    if crash:
        return cut(crash_text(crash))
    window = first(test_lines, NO_WINDOW)
    if window:
        return cut(window)
    other = None
    for ln in test_lines:
        if ln and OTHER.search(ln) and not NOTICE.search(ln) and not BOOKKEEPING.match(ln):
            other = ln
            break
    if other:
        return cut(other)
    last = None
    for ln in test_lines:
        if ln and not NOTICE.search(ln) and not LAST_SKIP.match(ln):
            last = ln
    if last:
        return cut(f"exited with status {status}, no failure line; its output's last line: {last}")
    return f"exited with status {status}, no output"


def crash_report(path):
    """(signal, first frames) of a crash report (app/report/CrashHandler.cpp's layout)."""
    signal, frames, in_stack = None, [], False
    for ln in read_lines(path):
        if ln.startswith("signal: "):
            signal = ln[len("signal: "):]
        elif ln == "stack:":
            in_stack = True
        elif in_stack:
            if ln in ("actions:", "end"):
                break
            if not ln or (not frames and HANDLER_FRAME.search(ln)):
                continue
            frames.append(cut(ln))
            if len(frames) >= FRAMES:
                break
    return signal, frames


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--logs", required=True)
    ap.add_argument("--name", required=True, help="the test's name without ui-")
    ap.add_argument("--result", default="FAIL")
    ap.add_argument("--status", default="1")
    ap.add_argument("--seconds", type=float)
    ap.add_argument("--limit")
    ap.add_argument("--tsv")
    a = ap.parse_args(argv)
    name = a.name[3:] if a.name.startswith("ui-") else a.name
    test_log, app_logs, crashes = run_files(a.logs, name, a.seconds)
    app_lines = [ln for p in app_logs for ln in read_lines(p)]
    line = choose(read_lines(test_log), app_lines, a.result, a.status, a.limit)
    print(f"   ui-{name} ({a.result}): {line}")
    pictures = [os.path.basename(p) for p in run_pictures(a.logs, name, a.seconds)]
    for p in pictures:
        print(f"   the screen at the failure: check-logs/{p}")
    backtraces = [os.path.basename(p) for p in run_backtraces(a.logs, name, a.seconds)]
    for p in backtraces:
        print(f"   the backtrace of every thread at a crash: check-logs/{p}")
    kept, all_frames = [], []
    for p in crashes:
        signal, frames = crash_report(p)
        kept.append(os.path.basename(p))
        all_frames += frames
        print(f"   crash report{' (' + signal + ')' if signal else ''}: check-logs/{os.path.basename(p)}"
              f"{', its first frames:' if frames else ', no frames in it'}")
        for fr in frames:
            print(f"     at {fr}")
    if a.tsv:
        new = not os.path.exists(a.tsv) or os.path.getsize(a.tsv) == 0
        with open(a.tsv, "a") as f:
            if new:
                f.write("name\tresult\tline\tcrash\tframes\tpictures\tbacktraces\n")
            f.write(f"ui-{name}\t{a.result}\t{line}\t{','.join(kept)}\t{' | '.join(all_frames[:FRAMES])}"
                    f"\t{','.join(pictures)}\t{','.join(backtraces)}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())

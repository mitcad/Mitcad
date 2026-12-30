# SPDX-License-Identifier: MIT
"""Where a mitcad-cli run that ends on a signal went wrong (mitcad#5169).

A heap corruption ends a run long after the write that made it, in whatever
asks for memory next (`free(): invalid next size`), so the crash's own stack
says nothing of its cause. `trace_signal` runs the same command once more
under valgrind, its first invalid accesses printed, and under gdb, the
backtrace printed, where they are installed, so that a check's log shows
where.
"""

import re
import shutil
import subprocess

VALGRIND_TIMEOUT = 420  # s: a crashing step run again under valgrind
GDB_TIMEOUT = 120  # s: and under gdb
TRACED_ERRORS = 3  # valgrind's first errors printed whole
TRACED_LINES = 240  # at most this many lines of them


def trace_signal(arguments, env=None, undefined=True):
    """The command `arguments` under valgrind and then under gdb, with the
    environment `env` (this process' own without one). Without `undefined`
    valgrind does not look for values read before they are set, so that the
    errors printed are the invalid accesses alone."""
    valgrind = shutil.which("valgrind")
    if valgrind:
        options = ["--error-limit=yes", "--num-callers=40"] + ([] if undefined else ["--undef-value-errors=no"])
        try:
            done = subprocess.run([valgrind] + options + arguments,
                                  capture_output=True, text=True, errors="replace", timeout=VALGRIND_TIMEOUT,
                                  env=env)
            print_valgrind_errors(done.stderr)
        except subprocess.TimeoutExpired as late:
            # (What it had found by then: it prints each error as it comes.)
            print(f"  valgrind: not done in {VALGRIND_TIMEOUT} s")
            said = late.stderr or ""
            print_valgrind_errors(said.decode("utf-8", "replace") if isinstance(said, bytes) else said)
    gdb = shutil.which("gdb")
    if gdb:
        try:
            done = subprocess.run([gdb, "-batch", "-ex", "run", "-ex", "bt 60", "--args"] + arguments,
                                  capture_output=True, text=True, errors="replace", timeout=GDB_TIMEOUT, env=env)
            frames = [line for line in done.stdout.splitlines() if line.startswith(("#", "Thread", "Program"))]
            print("  gdb:")
            for line in frames[:80]:
                print(f"    {line[:400]}")
        except subprocess.TimeoutExpired:
            print(f"  gdb: not done in {GDB_TIMEOUT} s")
    if not valgrind and not gdb:
        print("  (neither valgrind nor gdb is installed)")


def print_valgrind_errors(text):
    """valgrind's first TRACED_ERRORS errors, each from its first line to
    the blank line after it, and its error summary."""
    blank = re.compile(r"^==\d+== ?$")
    start = re.compile(r"^==\d+== (Invalid|Conditional|Use of|Mismatched|Source and|Syscall param|Argument)")
    shown = []
    count = 0
    inside_error = False
    for line in text.splitlines():
        if start.match(line):
            count += 1
            inside_error = count <= TRACED_ERRORS
        if inside_error:
            shown.append(line)
            if blank.match(line):
                inside_error = False
        if "ERROR SUMMARY" in line:
            shown.append(line)
    print("  valgrind:")
    for line in shown[:TRACED_LINES]:
        print(f"    {line[:400]}")

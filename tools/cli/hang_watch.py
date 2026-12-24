# SPDX-License-Identifier: MIT
"""A mitcad-cli run watched for a stall, for the cli tests of slow
roundings and bevels (mitcad#5380).

`watched_run(case, arguments, limit)` runs the command with the dressup's
traces on (MITCAD_DRESSUP_TRACE: the groups of edges and the walked faces;
MITCAD_DRESSUP_TRIES: each try of a fillet or chamfer with its time) and the
model's feature times (MITCAD_LOG_TIMING). Where it ends within `limit`
seconds it prints its time, the slowest features and the slowest tries.
Where it does not, the test fails at once, well before its ctest's own
timeout, with what shows where it stalled: a stack sample of the running
process (gdb attached, where gdb is there and the system lets it attach;
not on Windows), the slowest tries that ended, the trace's last lines and
the features' times; then the process is stopped. So a test that stalls
in a bundle check sends back the trace a probe run would have given.

A shell's test also turns on the shell's trace in `env`
(MITCAD_SHELL_TRACE=1, mitcad#5467): a stall then also lists the shell's
steps begun and not ended, and the trace's last lines include the shell's.

    from hang_watch import watched_run
    done = watched_run("opened", [cli, "run", script, "--open", design], test_time_scale.limit(120))
"""

import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

# (MITCAD_DRESSUP_TRIES=starts: also a line when a try begins and at the
# kernel's steps inside it, so that a try that never ends shows where it
# runs where no stack sample can be taken.)
TRACES = {"MITCAD_DRESSUP_TRACE": "1", "MITCAD_DRESSUP_TRIES": "starts", "MITCAD_LOG_TIMING": "1"}
# MITCAD_LOG_TIMING's line of a feature's evaluation (core/model
# recompute.rs): `Timing evaluate F7 Fillet2: 1234.56 ms`.
FEATURE_TIME = re.compile(r"Timing evaluate (\S+ .*): ([0-9.]+) ms$")
# A try's line (geometry/src/dressup.cpp, TryTime): `dressup-tries:
# <indent>F7 past the narrow faces: returned; ... in 1.234 s`.
TRY_TIME = re.compile(r"^dressup-tries: (\s*)(.*) in ([0-9.]+) s$")
# The lines of standard error that are the traces' and the timing's (kept
# for a stall's report, left out of the stderr returned): also the shell's
# trace, which a caller turns on in `env` (MITCAD_SHELL_TRACE, mitcad#5467).
TRACE_PREFIXES = ("dressup-", "Timing ", "shell trace: ")
# A shell step's lines (geometry/src/faceops.cpp, TracedStep): `shell
# trace: step <what>: begins` as it begins, `shell trace: step <what>:
# 1.234 s` (or `failed after 1.234 s`) as it ends.
STEP_BEGINS = re.compile(r"^shell trace: step (.*): begins$")
STEP_ENDS = re.compile(r"^shell trace: step (.*): (?:failed after )?[0-9.]+ s$")
GDB_LIMIT = 90  # seconds for the stack sample, within the ctest's timeout
LAST_LINES = 40  # of the trace, printed on a stall
SLOWEST_TRIES = 15


def _allow_attach():
    """In the child before it runs (Linux): any process of the same user may
    attach to it (Yama's PR_SET_PTRACER), so that gdb, not its parent, can
    take the stack sample where ptrace is limited to a process's own
    children. Nothing where that is not there."""
    try:
        import ctypes

        libc = ctypes.CDLL(None, use_errno=True)
        pr_set_ptracer = 0x59616D61
        ptracer_any = ctypes.c_ulong(-1)
        libc.prctl(pr_set_ptracer, ptracer_any, 0, 0, 0)
    except Exception:  # noqa: BLE001 - only a better sample is lost
        pass


def _stack_sample(pid):
    """Every thread's stack of the running process `pid`, its frames of
    MitCad's and OCCT's code (the frames of the standard library and the
    system left out), or a sentence saying why there is none."""
    gdb = shutil.which("gdb")
    if gdb is None or os.name == "nt":
        return "(no stack sample: gdb is not there)"
    try:
        r = subprocess.run([gdb, "-batch", "-nx", "-p", str(pid), "-ex", "set pagination off",
                            "-ex", "set print thread-events off", "-ex", "thread apply all bt 60"],
                           capture_output=True, text=True, encoding="utf-8", errors="replace",
                           timeout=GDB_LIMIT)
    except subprocess.TimeoutExpired:
        return "(no stack sample: gdb did not end within its time)"
    lines = []
    for line in r.stdout.splitlines():
        if line.startswith("Thread "):
            lines.append(line[:160])
        elif line.startswith("#") and not re.search(r" (in|at) /usr/|libc\.so|libstdc\+\+|pthread|futex|clone", line):
            # (Arguments left out: a frame's line stays readable.)
            lines.append(re.sub(r" \(.*\) at ", "() at ", line)[:220])
    if not lines:
        return "(no stack sample: gdb could not attach)\n" + "\n".join(r.stderr.splitlines()[-5:])
    return "\n".join(lines[:200])


def _slowest_tries(lines, count):
    """The slowest tries that ended, as `seconds  what`, the outermost
    (least indented) first among equal times."""
    tries = []
    for line in lines:
        m = TRY_TIME.match(line.rstrip("\n"))
        if m:
            tries.append((float(m.group(3)), len(m.group(1)), m.group(2)[:200]))
    tries.sort(key=lambda t: (-t[0], t[1]))
    return [f"  {s:8.2f} s  {what}" for s, _, what in tries[:count]]


def _running_tries(lines):
    """The tries begun and not ended (MITCAD_DRESSUP_TRIES=starts), the
    outermost first, each with its steps noted since it began: where a run
    that never ends is."""
    running = []
    for line in lines:
        line = line.rstrip("\n")
        if line.startswith("dressup-tries-start: "):
            running.append([line[len("dressup-tries-start: "):][:200]])
        elif line.startswith("dressup-tries: ") and running:
            running.pop()
        elif line.startswith("dressup-tries-step: ") and running:
            running[-1].append("    " + line[len("dressup-tries-step: "):].strip()[:200])
    return ["  " + "\n  ".join(entry[:1] + entry[-6:] if len(entry) > 7 else entry) for entry in running]


def _running_steps(lines):
    """The shell's steps begun and not ended (MITCAD_SHELL_TRACE), the
    outermost first: where a shell that never ends is (mitcad#5467)."""
    running = []
    for line in lines:
        line = line.rstrip("\n")
        begun = STEP_BEGINS.match(line)
        if begun:
            running.append(begun.group(1)[:200])
            continue
        ended = STEP_ENDS.match(line)
        if ended and ended.group(1)[:200] in running:
            # (The innermost step of that name ends, and any begun inside it
            # that left no line.)
            del running[len(running) - 1 - running[::-1].index(ended.group(1)[:200]):]
    return [f"  {'  ' * depth}{what}" for depth, what in enumerate(running)]


def _feature_times(lines):
    found = []
    for line in lines:
        m = FEATURE_TIME.match(line.rstrip("\n"))
        if m:
            found.append(f"  {m.group(1)}: {float(m.group(2)) / 1000.0:.1f} s")
    return found


def watched_run(case, arguments, limit, env=None):
    """subprocess.run of `arguments` with the traces on, `limit` seconds at
    most (see the module's text); the completed process, its stderr
    without the trace and timing lines. A stall ends the test (exit 1)."""
    env = dict(env or os.environ, **TRACES)
    started = time.monotonic()
    process = subprocess.Popen(arguments, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                               encoding="utf-8", errors="replace", env=env,
                               preexec_fn=_allow_attach if os.name == "posix" else None)
    errors = []
    output = []

    def read(stream, into):
        for line in stream:
            into.append(line)

    readers = [threading.Thread(target=read, args=(process.stderr, errors), daemon=True),
               threading.Thread(target=read, args=(process.stdout, output), daemon=True)]
    for reader in readers:
        reader.start()
    try:
        process.wait(timeout=limit)
    except subprocess.TimeoutExpired:
        stack = _stack_sample(process.pid)
        process.send_signal(signal.SIGKILL if os.name == "posix" else signal.SIGTERM)
        process.wait()
        for reader in readers:
            reader.join(timeout=10)
        lines = list(errors)
        traced = [line.rstrip("\n")[:240] for line in lines if line.startswith(TRACE_PREFIXES)]
        print(f"FAIL: {case}: mitcad-cli did not end within {limit:.0f} s (stopped): "
              f"{' '.join(arguments[1:])[:300]}")
        print("the features' times:")
        print("\n".join(_feature_times(lines)) or "  (none ended)")
        print(f"the slowest tries that ended (of {sum(1 for line in lines if line.startswith('dressup-tries:'))}):")
        print("\n".join(_slowest_tries(lines, SLOWEST_TRIES)) or "  (none)")
        print("the tries still running, the outermost first, with their last steps:")
        print("\n".join(_running_tries(lines)) or "  (none)")
        steps = _running_steps(lines)
        if steps:
            print("the shell's steps still running, the outermost first:")
            print("\n".join(steps))
        print(f"the trace's last {LAST_LINES} lines (of {len(traced)}):")
        print("\n".join(traced[-LAST_LINES:]) or "  (none)")
        print("where it ran (a stack sample at the time limit):")
        print(stack)
        sys.stdout.flush()
        sys.exit(1)
    for reader in readers:
        reader.join()
    took = time.monotonic() - started
    lines = list(errors)
    print(f"time {case}: {took:.1f} s")
    times = _feature_times(lines)
    if times:
        print("\n".join(times[:8]))
    tries = _slowest_tries(lines, 5)
    if tries:
        print("the slowest tries:")
        print("\n".join(tries))
    stderr = "".join(line for line in lines if not line.startswith(TRACE_PREFIXES))
    return subprocess.CompletedProcess(arguments, process.returncode, "".join(output), stderr)

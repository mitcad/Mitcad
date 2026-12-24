# SPDX-License-Identifier: MIT
"""The reported design of GitHub mitcad/Mitcad#764 recomputed through
mitcad-cli with the fillet's trace and dumps on, under a time limit
(mitcad#5595; the design the UI test ui-section-bounds-reported opens,
never committed).

A diagnosis script, run by hand, not a registered test: it may take up to
LIMIT seconds (--limit), and a ctest runs at most 100 s. A bundle check
carrying port patch 5595 with other fillet and offset changes saw that UI
test's app stop while recomputing this design, near its second fillet.
This script recomputes the design alone, with:

- MITCAD_DRESSUP_TRACE: the fillet's steps on standard error;
- MITCAD_DRESSUP_DUMP: each fillet's input body and a DRAW script that
  rounds it written before the kernel builds it (so a hang leaves the body
  it hangs on), and with MITCAD_DRESSUP_DUMP_BUILDS each kernel build of
  BUILD_SECONDS or more once it ends;
- MITCAD_LOG_TIMING: each feature's time as it ends.

Where gdb is there, the CLI runs under it: a crash, or LIMIT seconds
without an end (the CLI is then interrupted), prints every thread's stack,
naming the geometry kernel's call it was in.

It exits 0 when the recompute ends within LIMIT seconds with exit code 0 and
the timeline answered, every feature listed with its status. It fails on a
hang or a crash, printing the last features timed, the trace's last lines,
the dumped files (under the work folder's `dump`, kept for the OCCT lab)
and the stack's innermost frames. A fault it shows becomes a registered
test only as a small body (the dumped fillet input, or a synthetic one)
that shows it within a few seconds. Skipped when the design is not there.

  python3 reported-recompute-fillet-trace.py --cli <mitcad-cli> --work <folder> [--limit <seconds>]
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, content_id, fail, find_design  # noqa: E402

FOLDER = "github-764"
SKIP = "reported recompute fillet trace: skipped"
# The reporter's archive and the design in it (content ids).
IDS = ("6758c73a", "36ce2a97")
LIMIT = 600  # seconds the recompute may take
BUILD_SECONDS = "5"  # a kernel build dumped from this long on
GDB_GRACE = 120  # seconds gdb may take to print the stacks once interrupted
TAIL = 40  # lines of the trace printed on a failure
FRAMES = 25  # innermost frames printed per thread that is in the kernel
# gdb's lines on how the CLI ended ("exited with code 01" is octal).
EXITED = re.compile(r"\[Inferior \d+ \(process \d+\) exited with code ([0-7]+)\]")
SIGNAL = re.compile(r"received signal (SIG[A-Z0-9]+)")
# A stack frame in the geometry kernel or MitCad's geometry layer.
KERNEL_WORDS = ("ChFi", "BRep", "Geom", "BOP", "IntPatch", "Extrema", "dressup", "fillet", "offset")


def gdb_ran(output):
    """Whether gdb's output shows it ran the CLI to an end (an exit or a
    signal), so that a gdb that cannot trace here is told apart."""
    return "exited normally" in output or EXITED.search(output) or SIGNAL.search(output)


def children(pid):
    """The process ids of `pid`'s children (Linux)."""
    found = []
    try:
        for task in os.listdir(f"/proc/{pid}/task"):
            with open(f"/proc/{pid}/task/{task}/children", encoding="ascii") as f:
                found += [int(c) for c in f.read().split()]
    except OSError:
        pass
    return found


def kill(pid, sig):
    try:
        os.kill(pid, sig)
    except OSError:
        pass


def recompute(cli, work, design, use_gdb=True, limit=LIMIT):
    """Runs the CLI on `design` (under gdb where it is there); returns how
    it ended, its seconds, its exit code (None after a hang) and the paths
    of its stdout, stderr and timeline answer."""
    query = os.path.join(work, "timeline-query.json")
    with open(query, "w", encoding="utf-8") as f:
        json.dump({"query": "timeline"}, f)
    answer = os.path.join(work, "timeline-answer.json")
    script = os.path.join(work, "script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": "mitcad#5595: the reported design recomputed."}], f)
    arguments = [cli, "run", script, "--open", design, "--query", query, answer]
    gdb = shutil.which("gdb") if use_gdb else None
    if gdb:
        arguments = [gdb, "-batch", "-nx", "-ex", "set pagination off", "-ex", "set confirm off",
                     "-ex", "handle SIGPIPE nostop noprint pass", "-ex", "run",
                     "-ex", "thread apply all bt " + str(FRAMES), "--args"] + arguments
    env = dict(os.environ, MITCAD_DRESSUP_TRACE="1", MITCAD_DRESSUP_DUMP=os.path.join(work, "dump"),
               MITCAD_DRESSUP_DUMP_BUILDS=BUILD_SECONDS, MITCAD_LOG_TIMING="1")
    out_path, err_path = os.path.join(work, "run.out"), os.path.join(work, "run.err")
    started = time.monotonic()
    with open(out_path, "w", encoding="utf-8") as out, open(err_path, "w", encoding="utf-8") as err:
        process = subprocess.Popen(arguments, stdout=out, stderr=err, env=env)
        try:
            process.wait(timeout=limit)
            ended = "ended"
        except subprocess.TimeoutExpired:
            ended = f"still running after {limit} s"
            # Under gdb: interrupt the CLI so that gdb prints the stacks.
            for pid in children(process.pid) if gdb else []:
                kill(pid, signal.SIGINT)
            if not gdb:
                kill(process.pid, signal.SIGKILL)
            try:
                process.wait(timeout=GDB_GRACE)
            except subprocess.TimeoutExpired:
                for pid in children(process.pid):
                    kill(pid, signal.SIGKILL)
                kill(process.pid, signal.SIGKILL)
                process.wait()
    seconds = time.monotonic() - started
    code = process.returncode if ended == "ended" else None
    return ended, seconds, code, out_path, err_path, answer, bool(gdb)


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def report(work, out_path, err_path):
    """Prints what the run left: the features timed, the trace's end, the
    dumps and the stacks."""
    errors = read(err_path).splitlines()
    timed = [ln for ln in errors if ln.startswith("Timing evaluate ")]
    print(f"features timed ({len(timed)}), the last 10:")
    for line in timed[-10:]:
        print(f"   {line[:200]}")
    traced = [ln for ln in errors if ln.startswith(("dressup-trace:", "dressup-dump:"))]
    print(f"the fillet's trace and dumps ({len(traced)} lines, all in {err_path}), the last {TAIL}:")
    for line in traced[-TAIL:]:
        print(f"   {line[:400]}")
    dump = os.path.join(work, "dump")
    files = sorted(os.listdir(dump)) if os.path.isdir(dump) else []
    print(f"dumped into {dump}: {', '.join(files) or 'nothing'}")
    output = read(out_path).splitlines()
    signals = [ln for ln in output if "received signal" in ln]
    for line in signals:
        print(f"gdb: {line}")
    # The threads' stacks gdb printed: those in the geometry kernel first.
    stacks, current = [], []
    for line in output:
        if line.startswith("Thread "):
            if current:
                stacks.append(current)
            current = [line]
        elif current and line.startswith("#"):
            current.append(line)
    if current:
        stacks.append(current)
    kernel = [s for s in stacks if any(word in ln for ln in s for word in KERNEL_WORDS)]
    for stack in (kernel or stacks)[:4]:
        for line in stack[:FRAMES + 1]:
            print(f"   {line[:300]}")


def unpacked_design(work):
    """The design opened in place in the reporter's unpacked archive (as
    the UI test opens it, beside the files it may link), or None after the
    skip line."""
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", "") or "/nonexistent", FOLDER)
    archives = []
    if os.path.isdir(folder):
        for name in sorted(os.listdir(folder)):
            path = os.path.join(folder, name)
            if name.lower().endswith(".zip") and os.path.isfile(path):
                with open(path, "rb") as f:
                    if content_id(f.read()) == IDS[0]:
                        archives.append(path)
    if not archives:
        # A loose copy of the design, without its archive.
        return find_design(work, FOLDER, SKIP, ids=IDS[1:])
    target = os.path.join(work, "reported")
    os.makedirs(target, exist_ok=True)
    with zipfile.ZipFile(archives[0]) as z:
        z.extractall(target)
    for root, _, files in sorted(os.walk(target)):
        for name in sorted(files):
            if name.lower().endswith(".mitcad"):
                path = os.path.join(root, name)
                with open(path, "rb") as f:
                    if content_id(f.read()) == IDS[1]:
                        print(f"the design {IDS[1]} of the archive {IDS[0]} from {FOLDER}/")
                        return path
    fail(f"the archive {IDS[0]} holds no design {IDS[1]}")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--limit", type=int, default=LIMIT, help="seconds the recompute may take")
    args = parser.parse_args()
    design = unpacked_design(args.work)
    if design is None:
        return 0
    ended, seconds, code, out_path, err_path, answer, under_gdb = recompute(
        args.cli, args.work, design, limit=args.limit)
    output = read(out_path)
    if under_gdb and ended == "ended" and not gdb_ran(output):
        print(f"gdb did not run the CLI here (exit code {code}); again without it")
        ended, seconds, code, out_path, err_path, answer, under_gdb = recompute(
            args.cli, args.work, design, use_gdb=False, limit=args.limit)
        output = read(out_path)
    print(f"recompute{' under gdb' if under_gdb else ''}: {ended} in {seconds:.1f} s"
          f"{'' if code is None else f', exit code {code}'}")
    if under_gdb and code is not None:
        # gdb's own exit code is not the CLI's: read how the CLI ended.
        exited = EXITED.search(output)
        code = 0 if "exited normally" in output else int(exited.group(1), 8) if exited else code
    crashed = [s for s in SIGNAL.findall(output) if s != "SIGINT"]
    if ended != "ended" or code != 0 or crashed:
        report(args.work, out_path, err_path)
        fail(f"the reported design's recompute {ended}"
             f"{'' if code is None else f' with exit code {code}'}"
             f"{f' after {crashed[0]}' if crashed else ''}")
    try:
        with open(answer, encoding="utf-8") as f:
            timeline = json.load(f)
    except (OSError, ValueError) as error:
        report(args.work, out_path, err_path)
        fail(f"no timeline answer: {error}")
    features = timeline.get("features") if isinstance(timeline, dict) else None
    check(isinstance(features, list) and features, f"the timeline lists no features: {timeline!r}")
    for feature in features:
        print(f"   {feature.get('name')}: {feature.get('status')}")
    print(f"ok   the reported design recomputed in {seconds:.1f} s, {len(features)} features")
    return 0


if __name__ == "__main__":
    sys.exit(main())

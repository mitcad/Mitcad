# SPDX-License-Identifier: MIT
"""The import trace's cut of a final wall by the stored one is done, both ways,
with valid pieces (mitcad#6396), and answers the cancel of its time limit
(mitcad#6337, after mitcad#6179; the design is never committed).

The trace's cut of the shell design's final wall (139 faces, up to 0.006 mm
from the stored one) ran 110 s although it has 4 s: the limit reaches the
geometry kernel as a cancel, and the intersection of one pair of faces did
not look for it for over 40 s (port patch 6337).
cli.f3d_rounded_shell_wall writes the two bodies (MITCAD_IMPORT_DUMP_FINAL);
its import no longer cuts them, as they lie within 0.01 mm of each other
(mitcad#6589).
This runs the kernel's cut of them both ways as the trace does
(test_probe_trace_cut, 4 s each) with MITCAD_BOOLEAN_TRACE=steps, which
prints each phase of the operation as it ends and each step of the kernel's
boolean as it is entered. Each cut must end by itself within its limit or be
back within ANSWER seconds of it (times MITCAD_TEST_TIME_SCALE). A program
that does not end is stopped after GIVE_UP seconds and fails the test, and so
does one that crashes: the frames of the thread that crashed are printed
(geometry/tests/crash_frames.hpp).

Each cut must also be done: the kernel refused the replay's wall less the
stored one ("Building of the result shape has failed") until port patch 6396.
Where a cut was stopped at its 4 s, the program runs once more with
DONE_LIMIT seconds. The pieces left are valid, and no more than a film of
APART over the wall: none where the kernel takes the walls for one within
their tolerances.

Prints the steps' last lines, the pieces of work of a second or more and
each cut's time. Fails too when the two bodies are not there or are not the
walls, or when the trace names no step of the kernel's boolean. Skipped when
the design is not there.

With --repeat <n> (cli.f3d_rounded_shell_wall_cut_repeated, mitcad#6607: the
cut ended now and then with a crash while it intersected the edges of one
body with the faces of the other, on all cores, until port patch 6808) it
instead runs both cuts'
intersections up to the end of that step n times, and fails when the program
crashes, a pair of an edge and a face fails, or a round finds other crossings
or distances than the first.

  python3 f3d-rounded-shell-wall-cut-test.py --cut-probe <test_probe_trace_cut>
          --report <the import's JSON report> --bodies <folder> --log <file>
          [--repeat <n>]
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale

LABEL = "f3d rounded shell wall cut"
FACES = 139  # of the wall, the replay's and the file's
LIMIT = 4  # s, the trace's time for a body (BODY_CUT_SECONDS)
ANSWER = 1  # s, a cut is back this long after its limit at the latest
DONE_LIMIT = 30  # s, the time for a cut that 4 s were too short for
GIVE_UP = 45  # s, the program's time in all with 4 s a cut: it hangs
APART = 0.006  # mm, the walls' largest distance
WALL_AREA = 12354  # mm2, of the wall's faces
CUTS = ("a-b", "b-a")
STEP = "boolean-trace-step: "
KERNEL = "the kernel's boolean "
CRASH = "test-crash: "
PIECE = re.compile(r", ([0-9.]+) s since the progress before")
CUT = re.compile(r"kernel (a-b|b-a) ([0-9.]+) s (done|stopped|failed)(.*)")
VALID = re.compile(r"kernel (a-b|b-a) valid ([0-9]+) of ([0-9]+) pieces volume ([0-9.]+)")
LINE = 600  # characters of a printed line at most


def plain(text):
    """As the import names the files of a final pair."""
    return re.sub(r"[^A-Za-z0-9]", "_", text)


def run(probe, pair, seconds, give_up, log_path):
    """The program's exit code (None: stopped from outside) and its lines."""
    # (The log holds what the program printed up to its end or its stop.)
    with open(log_path, "w", encoding="utf-8") as log:
        try:
            code = subprocess.run([probe, *pair, "--seconds", str(seconds)], stdout=log,
                                  stderr=subprocess.STDOUT, timeout=test_time_scale.limit(give_up),
                                  env=dict(os.environ, MITCAD_BOOLEAN_TRACE="steps")).returncode
        except subprocess.TimeoutExpired:
            code = None
    with open(log_path, encoding="utf-8", errors="replace") as f:
        return code, f.read().splitlines()


def not_done(lines):
    """What is wrong with the cuts' results."""
    wrong = []
    cuts = {found[1]: found for found in map(CUT.match, lines) if found}
    valid = {found[1]: found for found in map(VALID.match, lines) if found}
    for name in CUTS:
        if name not in cuts:
            continue  # (Said by the caller.)
        # ("done: the target unchanged" is a cut that removed nothing.)
        if cuts[name][3] != "done" or cuts[name][4].startswith(":") or name not in valid:
            wrong.append(f"the cut {name} is not done: {cuts[name][3]}{cuts[name][4]}"[:LINE])
            continue
        good, pieces, volume = int(valid[name][2]), int(valid[name][3]), float(valid[name][4])
        if good != pieces:
            wrong.append(f"the cut {name} left {pieces} pieces, {pieces - good} of them invalid")
        if volume > APART * WALL_AREA:
            wrong.append(f"the cut {name} left {volume} mm3, more than a film of {APART} mm over the wall")
    return wrong


def repeated(probe, pair, rounds):
    """Runs the cuts' intersections `rounds` times; the test's exit code."""
    run = subprocess.run([probe, *pair, "--repeat", str(rounds)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         encoding="utf-8", errors="replace")
    print(run.stdout, end="")
    failed = []
    if run.returncode != 0:
        failed.append(f"the program exited with {run.returncode}")
    if len(re.findall(rf"(?m)^shape [ab] solids 1 faces {FACES} ", run.stdout)) != 2:
        failed.append(f"the two bodies are not the walls of {FACES} faces")
    if re.search(rf"(?m)^repeated {rounds}$", run.stdout) is None:
        failed.append(f"not all {rounds} rounds ran with the same outcome")
    # (The walls' edges lie on the other's faces: no crossing, but distances.)
    if len(re.findall(r"(?m)^first (?:a-b|b-a) done pairs [1-9]\d* crossings \d+ apart [1-9]", run.stdout)) != 2:
        failed.append("no edge of a body was measured against a face of the other")
    if failed:
        print(f"{LABEL}: FAIL: {'; '.join(failed)}")
        return 1
    print(f"{LABEL}: ok: {rounds} rounds with the same outcome")
    return 0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cut-probe", required=True)
    parser.add_argument("--report", required=True)
    parser.add_argument("--bodies", required=True)
    parser.add_argument("--log")
    parser.add_argument("--repeat", type=int)
    options = parser.parse_args()
    if options.log is None and options.repeat is None:
        parser.error("--log or --repeat")
    if not os.path.exists(options.report):
        print(f"{LABEL}: skipped (no import report: cli.f3d_rounded_shell_wall found no design or has not run)")
        return 0
    with open(options.report, encoding="utf-8") as f:
        body = json.load(f)["designs"][0]["bodies"][0]
    stem = os.path.join(options.bodies, f"final-{plain(body['file'])}-{plain(body['mitcad'].split()[0])}")
    pair = [f"{stem}.replay.0.bin", f"{stem}.file.0.bin"]
    missing = [path for path in pair if not os.path.exists(path)]
    if missing:
        print(f"{LABEL}: FAIL: not written by the import: {missing}")
        return 1
    if options.repeat is not None:
        return repeated(options.cut_probe, pair, options.repeat)
    code, lines = run(options.cut_probe, pair, LIMIT, GIVE_UP, options.log)
    steps = [line[len(STEP):] for line in lines if line.startswith(STEP)]
    long = [line for line in steps if any(float(s) >= 1.0 for s in PIECE.findall(line))]
    ends = [line for line in lines if line.startswith(("boolean-trace: ", "shape ", "kernel "))]
    # (The other threads' steps may stand between a crash's frames.)
    first = next((k for k, line in enumerate(lines) if line.startswith(CRASH)), len(lines))
    crash = [line for line in lines[first:] if line and not line.startswith(STEP)][:70]
    for title, shown in (("the program", ends), ("pieces of a second or more", long[:20]),
                         ("the last steps", steps[-12:]), ("the thread that crashed", crash)):
        print(f"{LABEL}: {title}:")
        for line in shown:
            print(f"  {line[:LINE]}")
    failed = []
    if code not in (0, None):
        failed.append(f"the program exited with {code}")
    walls = [line for line in lines if re.match(rf"shape [ab] solids 1 faces {FACES} ", line)]
    if len(walls) != 2:
        failed.append(f"the two bodies are not the walls of {FACES} faces")
    if not any(KERNEL in line for line in steps):
        failed.append("no step of the kernel's boolean in the trace")
    # (The 4 s are the program's own deadline, not scaled; the answer is.)
    latest = LIMIT + test_time_scale.limit(ANSWER)
    cuts = {found[1]: found for found in map(CUT.match, lines) if found}
    for name in CUTS:
        if name not in cuts:
            failed.append(f"the cut {name} did not come back; it last said: {steps[-1][:LINE] if steps else 'nothing'}")
        elif float(cuts[name][2]) > latest:
            failed.append(f"the cut {name} came back after {cuts[name][2]} s, its limit {LIMIT} s and at most "
                          f"{latest - LIMIT} s to answer the cancel")
    results = lines
    if any(found[3] == "stopped" for found in cuts.values()):
        seconds = test_time_scale.limit(DONE_LIMIT)
        log = f"{options.log}.done"
        code, results = run(options.cut_probe, pair, seconds, 2 * DONE_LIMIT + GIVE_UP, log)
        print(f"{LABEL}: a cut was stopped at {LIMIT} s; again with {seconds} s ({log}):")
        for line in results:
            if line.startswith("kernel "):
                print(f"  {line[:LINE]}")
        again = {found[1] for found in map(CUT.match, results) if found}
        if code != 0 or again != set(CUTS):
            failed.append(f"the cuts did not come back with {seconds} s")
    failed += not_done(results)
    if failed:
        print(f"{LABEL}: FAIL: {'; '.join(failed)} (all lines: {options.log})")
        return 1
    print(f"{LABEL}: ok: " + ", ".join(f"{name} {cuts[name][3]} in {cuts[name][2]} s" for name in CUTS)
          + f" (limit {LIMIT} s each)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

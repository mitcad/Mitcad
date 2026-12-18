# SPDX-License-Identifier: MIT
"""A design saved by 0.84 rebuilds as it did there (mitcad#4248, GitHub
mitcad/Mitcad#1475; the reporter's design, never committed), with the real
kernel.

The design is the reporter's `.mitcad` inside the report's archive in
`github-1475/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's, copied into the work folder. An assembly of 17 components
and 425 features; in one component a sketch on the cap face of a shell
(Sketch78, F372) holds a profile 0.2 mm from the cap's corner (an aligned
distance) beside an offset of a projected arc, and its projection follows
a 5 mm move of that face at every recompute. A sweep of the profile
(Sweep1, F375) joins it to the body (F371.b0), and later sketches project
that body's cap face (Sketch79, F378, and others).

0.85 and 0.86 solved the followed sketch in 16 steps (one per half of the
0.2 mm distance, mitcad#3766) where 0.84 took one; the projected geometry
is not exact, so the solve ended a few millionths of a millimetre
elsewhere, the sweep's 0.2 mm side faces then joined the plane beside them,
the cap face lost two short edges, Sketch79's projection of it could no
longer follow, and the recompute on opening gave 9 failed features and 10
warnings. The steps of the sketch's size come first again; the finer ones
only where those turn a short distance round.

The checks, by mitcad-cli info on the design: every feature builds with
no error and no warning, as in 0.84; 54 bodies (no extra piece of
Extrude85); the swept body and Extrude85's body have the face counts and
volumes 0.84 gives them; the bodies' volumes add up to 0.84's.

Skipped when the folder or the design is not there.

  python3 sketch-followed-steps-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

from reported_designs import check, fail, find_design

FOLDER = "github-1475"
DESIGN = "721037c5"  # the design in the archive
ARCHIVE = "b18c43ac"  # the report's archive
SKIP = "sketch followed steps reported: skipped"

FEATURES = 425
BODIES = 54
# The bodies the solved sketch reaches, as 0.84.0 builds them: (faces,
# volume in mm3). 0.86.0: F371.b0 35 faces, F379.b0 18 faces and a second
# piece F379.b1.
BUILT = {
    "F371.b0": (37, 16177.5303),
    "F379.b0": (74, 4767.5915),
}
GONE = ["F379.b1"]
TOTAL_VOLUME = 235056.659
VOLUME_TOLERANCE = 1e-3
TOTAL_TOLERANCE = 1e-2


def info(cli, design):
    # (The kernel's trace of chamfer pieces found lying on another's run-on
    # blend, port patch 4672: which are dropped and which kept, each with
    # the first whole chamfer try that ends after it, naming the feature,
    # mitcad#4672.)
    env = dict(os.environ, MITCAD_TRACE_CHAMFER_RUN_ON="1", MITCAD_DRESSUP_TRIES="1")
    done = subprocess.run([cli, "info", design, "--json"], capture_output=True, text=True,
                          encoding="utf-8", errors="replace", env=env)
    trace, waiting = [], False
    for line in done.stderr.splitlines():
        if line.startswith("chamfer run-on:"):
            trace.append(line)
            waiting = True
        elif waiting and line.startswith("dressup-tries: ") and not line.startswith("dressup-tries:  "):
            trace.append(line)
            waiting = False
    print(f"note {sum(1 for line in trace if line.startswith('chamfer'))} chamfer run-on trace lines")
    for line in trace[:40]:
        print(f"     {line}")
    if done.returncode != 0:
        fail(f"mitcad-cli info failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    try:
        return json.loads(done.stdout)
    except ValueError:
        fail(f"mitcad-cli info gave no JSON:\n{done.stdout[:2000]}")
    return {}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0

    report = info(options.cli, design)
    features = report["timeline"]["features"]
    check(len(features) == FEATURES, f"the timeline has {len(features)} features, not {FEATURES}")
    unwell = [f"{f['name']} ({f['uid']}): {f['status']} {f.get('error') or ''}".strip()
              for f in features if f.get("status") != "ok"]
    check(not unwell, f"{len(unwell)} features do not build cleanly: {unwell}")
    print(f"ok   all {FEATURES} features build with no error and no warning")

    bodies = {b["uid"]: b for b in report["bodies"]}
    check(len(bodies) == BODIES, f"{len(bodies)} bodies, not {BODIES}")
    for uid in GONE:
        check(uid not in bodies, f"{uid} is there: Extrude85 made a second piece")
    for uid, (faces, volume) in BUILT.items():
        check(uid in bodies, f"no body {uid}")
        body = bodies[uid]
        check(body["faces"] == faces, f"{uid} has {body['faces']} faces, not {faces}")
        check(abs(body["volume"] - volume) <= VOLUME_TOLERANCE,
              f"{uid}'s volume is {body['volume']}, not {volume}")
    total = sum(b.get("volume") or 0.0 for b in bodies.values())
    check(abs(total - TOTAL_VOLUME) <= TOTAL_TOLERANCE,
          f"the bodies' volumes add up to {total}, not {TOTAL_VOLUME}")
    print(f"ok   {BODIES} bodies; the swept body and Extrude85's as 0.84 builds them")
    return 0


if __name__ == "__main__":
    sys.exit(main())

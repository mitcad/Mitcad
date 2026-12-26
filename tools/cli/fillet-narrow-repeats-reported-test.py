# SPDX-License-Identifier: MIT
"""A rounding past narrow faces on a reported design whose compute time grew
from 16 s to 91 s over the releases (mitcad#5445); never committed.

The design (`.mitcad`, content id DESIGN: the first 8 hex digits of its
SHA-256) lies in a project folder of its own under MITCAD_MITCAD_REPORTED,
with the linked design and the stored B-rep files it refers to. The test
finds it by its content id, copies its whole project (the folder holding
`.mitcad/project.json`) into the work folder, so that nothing is written
beside the reported files, and recomputes it with mitcad-cli run, the
dressups' traces on (MITCAD_DRESSUP_TRACE, MITCAD_DRESSUP_TRIES).

Its last feature (FEATURE) is a constant 1.5 mm fillet of one edge and a
face's edges: 34 edges past 21 faces narrower than the rounding reaches,
which the geometry kernel builds only 0.1 % smaller. On the way there, the
fillet built nothing twice (mitcad#5445):
- past the narrow faces, the try with walls at the corners found no wall,
  so its body is the one the try without walls built on: it is left out
  (TRY_LEFT_OUT); the fillet on it is not built again (no line of a try
  with walls whose fillet failed);
- of its two groups of edges apart (33 edges and one), only the 33 have a
  face beside them that counts as narrow: that group's way past the narrow
  faces, which all 34 edges ran, is left out (GROUP_LEFT_OUT in the line
  of the groups of edges apart), and no search for a narrow face runs in
  that line;
- with edges whose roundings only touch in groups of their own (the line of
  the touching edges apart, mitcad#6209), every group beside narrow faces
  has its way past them left out too (TOUCHING_LEFT_OUT).
  It ran for a group of 21 edges until the 300 s a feature may take were
  over (mitcad#6216).
Before mitcad#5445 both ran again, failing as before (87 s of the fillet's
time on a check machine where it now takes about 30 s, 36 s in 0.89.0).
The result stays: the fillet ok with the info that it is built 0.1 %
smaller (INFO), the body BODY with the volume, faces and edges of every
release since 0.63.0.

Skipped when the design is not there.

  python3 fillet-narrow-repeats-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, load, timed_run  # noqa: E402

DESIGN = "e476df1c"
FEATURE = "F260"
BODY = "F41.b0"
VOLUME = 20831.196
FACES = 178
EDGES = 433
INFO = ("the fillet is built 0.1 % smaller than asked: at its exact size it takes a face away, "
        "which the geometry kernel cannot build")
TRY_LEFT_OUT = "(walls, each edge at a corner apart): filled in "
LEFT_OUT_WORDS = ", left out: no wall, the body filled is the one try "
GROUP_LEFT_OUT = "a group's way past the narrow faces left out: run with all the edges"
TOUCHING_LEFT_OUT = "a group's way past the narrow faces left out: run before the touching edges came apart"
SKIP = "fillet narrow repeats reported: skipped"


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_project():
    """(project folder, the design's path relative to it), or None after the
    skip line when the design is not there."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported or not os.path.isdir(reported):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not there)")
        return None
    for root, dirs, files in os.walk(reported):
        dirs.sort()
        for name in sorted(files):
            if not name.endswith(".mitcad"):
                continue
            path = os.path.join(root, name)
            if content_id(path) != DESIGN:
                continue
            # The project: the nearest folder above with .mitcad/project.json.
            folder = root
            while True:
                if os.path.isfile(os.path.join(folder, ".mitcad", "project.json")):
                    return folder, os.path.relpath(path, folder)
                if os.path.abspath(folder) == os.path.abspath(reported):
                    break
                folder = os.path.dirname(folder)
            print(f"{SKIP} (the design {DESIGN} has no project folder)")
            return None
    print(f"{SKIP} (no design {DESIGN} under MITCAD_MITCAD_REPORTED)")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    found = find_project()
    if found is None:
        return 0
    project, relative = found
    os.makedirs(args.work, exist_ok=True)
    copy = os.path.join(args.work, "project")
    if os.path.isdir(copy):
        shutil.rmtree(copy)
    shutil.copytree(project, copy)
    design = os.path.join(copy, relative)
    print(f"the design {DESIGN} and its project copied into {copy}")

    script = os.path.join(args.work, "script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([
            {"comment": "mitcad#5445: the fillet past the narrow faces, built 0.1 % smaller as before."},
            {"expect": {"feature": FEATURE, "status": "ok"}},
            {"expect": {"body": BODY, "volume": VOLUME, "tolerance": 1e-6, "faces": FACES, "edges": EDGES}},
        ], f, indent=1)
    asked = os.path.join(args.work, "query.json")
    with open(asked, "w", encoding="utf-8") as f:
        json.dump({"query": "feature", "uid": FEATURE}, f)
    answer = os.path.join(args.work, "query-answer.json")
    env = dict(os.environ, MITCAD_DRESSUP_TRACE="1", MITCAD_DRESSUP_TRIES="1")
    done = timed_run("fillet narrow repeats reported", [args.cli, "run", script, "--open", design,
                                                        "--query", asked, answer], env=env)
    trace = os.path.join(args.work, "trace.txt")
    with open(trace, "w", encoding="utf-8") as f:
        f.write(done.stderr)
    check(done.returncode == 0, f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr[-4000:]}")

    feature = load(answer)
    notices = feature.get("notices") or []
    check(any(n.get("message") == INFO for n in notices),
          f"{FEATURE} has not the info that it is built 0.1 % smaller: {notices}")
    print(f"ok   {FEATURE}: ok, {BODY} {VOLUME} mm3 with {FACES} faces and {EDGES} edges, built 0.1 % smaller")

    lines = [line.rstrip() for line in done.stderr.splitlines() if f" {FEATURE}" in line]
    narrow = [line for line in lines if line.startswith(f"dressup-trace: fillet {FEATURE}: past the narrow faces")]
    left_out = [line for line in narrow if TRY_LEFT_OUT in line and LEFT_OUT_WORDS in line]
    rebuilt = [line for line in narrow
               if TRY_LEFT_OUT in line and ", the fillet on it failed in " in line]
    check(left_out, f"no try with walls at the corners was left out (trace in {trace}):\n  " +
          "\n  ".join(line[:300] for line in narrow))
    check(not rebuilt, "a try with walls at the corners built the fillet again on the body the try without "
                       "walls built on:\n  " + "\n  ".join(line[:300] for line in rebuilt))
    print(f"ok   the try with walls at the corners left out: {left_out[0][:200]}")

    groups = [line for line in lines if f"{FEATURE} groups of edges apart:" in line]
    check(groups, f"no line of the groups of edges apart (trace in {trace})")
    check(all(GROUP_LEFT_OUT in line for line in groups),
          "the group beside the narrow faces ran its way past them again:\n  " +
          "\n  ".join(line[:400] for line in groups))
    check(not any("a narrow face found" in line for line in groups),
          "a search for the narrow faces ran in the groups of edges apart:\n  " +
          "\n  ".join(line[:400] for line in groups))
    print("ok   the group's way past the narrow faces left out")

    touching = [line for line in lines if f"{FEATURE} touching edges apart:" in line]
    check(touching, f"no line of the touching edges apart (trace in {trace})")
    check(all(TOUCHING_LEFT_OUT in line for line in touching),
          "a group beside the narrow faces ran its way past them with the touching edges apart:\n  " +
          "\n  ".join(line[:400] for line in touching))
    print("ok   with the touching edges apart too")
    return 0


if __name__ == "__main__":
    sys.exit(main())

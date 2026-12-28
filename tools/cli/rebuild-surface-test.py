# SPDX-License-Identifier: MIT
"""Rebuild Surface through OCCT on the reported design (mitcad#6976, GitHub
mitcad/Mitcad#1957): two sheets, each extruded from one spline through three
points, and a G2 Blend Surface between them.

- As reported: the STEP file has the blend as a face of about 80 x 6 control
  points, and Fair Surface leaves their number as it is.
- The preview of Rebuild Surface at 0.02 mm tells the control points before
  and after and the largest deviation, for G0, G1 and G2: at most a third of
  the points, at most 0.02 mm.
- A chosen degree and spans that leave the tolerance are refused, in words
  for a person, with the face for agents.
- Added with G2, the STEP file has the control points the preview told; the
  three bodies stitched into one, both edges at the blend are G2.

The files stay in the work folder, overwritten by the next run.

  python3 rebuild-surface-test.py --cli <mitcad-cli> --design <json> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(240)
TOLERANCE = 0.02
COARSE = ("a face with this degree and these spans does not stay within the tolerance: use more spans or a larger "
          "tolerance")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def run(cli, folder, steps):
    """mitcad-cli run of `steps` in `folder`: each step's answer."""
    with open(os.path.join(folder, "steps.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [cli, "run", "steps.json", "--answers", "answers.json"]
    r = subprocess.run(args, cwd=folder, capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(r.returncode == 0, f"mitcad-cli run ({r.returncode}):\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        return json.load(f)


def net(path):
    """The control points along U and V of the file's one B-spline face."""
    with open(path, encoding="utf-8", errors="replace") as f:
        text = re.sub(r"\s+", "", f.read())
    found = re.findall(r"B_SPLINE_SURFACE(?:_WITH_KNOTS)?\((?:'[^']*',)?\d+,\d+,\((\(#.*?\))\),", text)
    check(len(found) == 1, f"{os.path.basename(path)}: {len(found)} B-spline surfaces, not one")
    rows = [row.split(",") for row in re.findall(r"\(([^()]*)\)", found[0])]
    check(len({len(row) for row in rows}) == 1, f"{os.path.basename(path)}: rows of several lengths")
    return [len(rows), len(rows[0])]


def rebuild(continuity, **more):
    return {"cmd": "add_feature", "def": {"type": "rebuild_surface", "body": "F6.b0", "tolerance": TOLERANCE,
                                          "continuity": continuity, **more}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--design", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    with open(args.design, encoding="utf-8") as f:
        design = json.load(f)

    def export(name):
        return {"cmd": "export", "path": os.path.join(work, name), "bodies": ["F6.b0"]}

    coarse = {"preview": rebuild("g1", degree=2, spans_u=1, spans_v=1),
              "error_contains": "face F6:blend"}
    steps = design + [
        export("blend.step"),
        {"cmd": "add_feature", "def": {"type": "fair_surface", "body": "F6.b0", "strength": 1, "iterations": 100,
                                       "tolerance": 0.5}},
        {"expect": {"feature": "FairSurface1", "status": "ok"}},
        export("fair.step"),
        {"cmd": "undo"},
        {"preview": rebuild("g0")},
        {"preview": rebuild("g1")},
        {"preview": rebuild("g2")},
        coarse,
        rebuild("g2"),
        {"expect": {"feature": "RebuildSurface1", "status": "ok"}},
        {"expect": {"body": "F6.b0", "faces": 1, "has_face": "F6:blend"}},
        export("rebuilt.step"),
        {"cmd": "add_feature", "def": {"type": "stitch", "bodies": ["F2.b0", "F6.b0", "F5.b0"], "tolerance": 0.01}},
        {"expect": {"feature": "Stitch1", "status": "ok"}},
        {"expect": {"bodies": 1}},
        # The blend's two edges on the sheets; its two others are free.
        {"expect": {"query": {"query": "edge_continuity", "bodies": [{"body": "F2.b0", "faces": ["F6:blend"]}]},
                    "result": {"counts": {"none": 0, "g0": 0, "g1": 0, "g2": 2, "unmeasured": 2}}}},
    ]
    answers = run(args.cli, work, steps)

    before = net(os.path.join(work, "blend.step"))
    print(f"the blend: {before[0]} x {before[1]} control points")
    check(before[0] > 70 and before[1] == 6, f"the reported blend is dense: {before}")
    check(net(os.path.join(work, "fair.step")) == before, "Fair Surface keeps the control points' number")

    told = {}
    for step, answer in zip(steps, answers):
        if "preview" not in step or step is coarse:
            continue
        continuity = step["preview"]["def"]["continuity"]
        faces = answer.get("rebuilt_faces") or []
        check(len(faces) == 1, f"{continuity}: the preview tells one face: {faces}")
        face = faces[0]
        told[continuity] = face
        print(f"{continuity}: {face['before']} before, {face['after']} after, {face['deviation']} mm")
        check(face["outcome"] == "rebuilt" and face["before"] == before, f"{continuity}: {face}")
        check(3 * face["after"][0] * face["after"][1] <= before[0] * before[1], f"{continuity}: not far fewer: {face}")
        check(0 <= face["deviation"] <= TOLERANCE, f"{continuity}: past the tolerance: {face}")
    check(sorted(told) == ["g0", "g1", "g2"], f"three previews: {sorted(told)}")

    notices = answers[steps.index(coarse)].get("notices") or []
    check(any(n.get("level") == "error" and n.get("message") == COARSE for n in notices),
          f"a net too coarse is refused in words: {notices}")
    check(net(os.path.join(work, "rebuilt.step")) == told["g2"]["after"], "the STEP file has the control points told")
    print("PASS: Rebuild Surface of the reported blend")


if __name__ == "__main__":
    main()

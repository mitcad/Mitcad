# SPDX-License-Identifier: MIT
"""Points as a sweep's profiles (mitcad#4115) on the reporter's design of
MitCad Cloud report #1479 (never committed), with the real kernel.

The design lies in `cloud-1479/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 524200ff, SHA-256 524200ff85df7784...), the
design in it by its own content id (1be5b229, SHA-256 1be5b22921d66606...),
copied into the work folder. Its eight features end with two sketches:
F7, on the YZ plane, holds the profile (a small triangle, its one region),
and F8, on the split body's top face, the face's outline projected; its
spline c9 (control points p10, p11, p12, p13) runs from corner to corner
over the part, through the profile's plane at its middle, and its end
points p10 and p13 are sketch points of F8.

The checks, each by mitcad-cli run on the design:

- the sweep the reporter asked for: F7's region along c9 with p10 and p13
  as profiles (`profile_points`) builds (status ok) one valid solid (the
  `check_geometry` query: valid, a solid, no invalid finding), and both
  ends of c9 lie on it within 0.01 mm (its tips);
- the reproduction as a loft: p10, F7's region and p13 along c9 as the
  centre line builds one valid solid that reaches both ends of c9 within
  0.01 mm;
- a point away from the ends (a fixed point halfway between them) is
  refused in words: "a point can only be a profile at an end of the
  path".

Skipped when the folder or the design is not there.

  python3 sweep-point-tips-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1479"
ARCHIVE = "524200ff"  # the report's archive
DESIGN = "1be5b229"  # the design in it
SKIP = "sweep point tips reported: skipped"

PROFILE_SKETCH = "F7"
PATH_SKETCH = "F8"
PATH = "c9"
ENDS = ("p10", "p13")
NEW = "F9"  # the feature added after the design's eight
REACH = 0.01  # mm, a tip off its end of the path
AT_AN_END = "a point can only be a profile at an end of the path"


def path_ends(cli, work, design):
    """Where c9 starts and ends, in the design's coordinates."""
    _, ends = run(cli, work, "ends", design, [],
                  query={"query": "sketch_curve_ends", "curve": {"sketch": PATH_SKETCH, "curve": PATH}})
    check(isinstance(ends, dict) and "start" in ends and "end" in ends, f"the path's ends: {ends}")
    return ends["start"], ends["end"]


def profile_region(cli, work, design):
    """The one region of the profile's sketch."""
    _, profiles = run(cli, work, "profiles", design, [],
                      query={"query": "profiles", "sketch": PROFILE_SKETCH, "measures": True})
    check(isinstance(profiles, list), f"the profiles query answered {str(profiles)[:400]}")
    regions = [p["region"] for p in profiles if p.get("outline", True)]
    check(len(regions) == 1, f"the profile's sketch has {len(regions)} regions, not 1: {profiles}")
    return regions[0]


def tips_steps(ends):
    """Steps that check that the new body reaches both ends of the path:
    a construction point at each (F10, F11) within REACH of the body."""
    steps = []
    for k, point in enumerate(ends):
        uid = f"F{10 + k}"
        steps.append({"cmd": "add_feature", "def": {
            "type": "construction_point", "definition": {"type": "fixed", "point": point}}})
        steps.append({"expect": {"feature": uid, "status": "ok"}})
        steps.append({"expect": {
            "query": {"query": "measure", "a": {"datum": uid}, "b": {"body": f"{NEW}.b0"}},
            "result": {"between": {"distance": 0, "inside": False}}, "tolerance": REACH}})
    return steps


def check_solid(case, answer):
    """One valid solid by the check_geometry query, without an invalid
    finding."""
    check(isinstance(answer, dict), f"{case}: check_geometry answered {str(answer)[:400]}")
    bodies = answer.get("bodies", [])
    check(len(bodies) == 1, f"{case}: {len(bodies)} bodies checked")
    body = bodies[0]
    check(body.get("valid") is True, f"{case}: the body is not valid: {body}")
    check(body.get("kind") == "solid", f"{case}: the body is a {body.get('kind')}")
    invalid = [f for f in answer.get("findings", []) if f.get("severity") == "invalid"]
    check(not invalid, f"{case}: invalid findings: {invalid[:3]}")
    print(f"ok   {case}: one valid solid of {body.get('faces')} faces, both tips on the path's ends")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    features = stored.get("features", [])
    check([f.get("uid") for f in features] == [f"F{i}" for i in range(1, 9)],
          f"the design's features are {[f.get('uid') for f in features]}")
    sketch = features[7]
    spline = [e for e in sketch.get("entities", []) if e.get("id") == PATH]
    check(len(spline) == 1 and spline[0].get("type") == "spline", f"{PATH_SKETCH} has no spline {PATH}")
    control = spline[0]["control"]
    check((control[0], control[-1]) == ENDS, f"{PATH} runs from {control[0]} to {control[-1]}")

    ends = path_ends(options.cli, work, design)
    region = profile_region(options.cli, work, design)
    points = [{"sketch": PATH_SKETCH, "point": p} for p in ENDS]
    path = {"sketch": PATH_SKETCH, "curves": [PATH]}
    profile = {"sketch": PROFILE_SKETCH, "region": region}
    geometry = {"query": "check_geometry", "bodies": [f"{NEW}.b0"], "gap": 0, "small": 0,
                "intersections": True}

    # The sweep the reporter asked for.
    sweep = {"type": "sweep", "profiles": [profile], "path": path, "profile_points": points,
             "operation": "new_body"}
    steps = [{"cmd": "add_feature", "def": sweep},
             {"expect": {"feature": NEW, "status": "ok"}}] + tips_steps(ends)
    _, answer = run(options.cli, work, "sweep", design, steps, query=geometry)
    check_solid("the sweep to the path's two end points", answer)

    # The reproduction as a loft along the path.
    loft = {"type": "loft",
            "sections": [{"type": "point", "point": points[0]}, dict(profile, type="profile"),
                         {"type": "point", "point": points[1]}],
            "centerline": path, "operation": "new_body"}
    steps = [{"cmd": "add_feature", "def": loft},
             {"expect": {"feature": NEW, "status": "ok"}}] + tips_steps(ends)
    _, answer = run(options.cli, work, "loft", design, steps, query=geometry)
    check_solid("the loft of point, profile and point along the path", answer)

    # A point in the middle of the path is refused in words.
    middle = [(a + b) / 2.0 for a, b in zip(ends[0], ends[1])]
    refused = dict(sweep, profile_points=[points[0], {"point": middle}])
    steps = [{"cmd": "add_feature", "def": refused},
             {"expect": {"feature": NEW, "status": "error", "error_contains": AT_AN_END}}]
    run(options.cli, work, "refused", design, steps)
    print("ok   a point away from the path's ends is refused in words")
    return 0


if __name__ == "__main__":
    sys.exit(main())

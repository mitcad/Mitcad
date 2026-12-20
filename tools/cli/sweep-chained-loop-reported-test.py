# SPDX-License-Identifier: MIT
"""A Sweep along a 3D sketch's fit-point spline, with and without Chain
Selection (mitcad#5639), on the reporter's design of MitCad Cloud report
#2159 (never committed), with the real kernel.

The design lies in `cloud-2159/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 6e2409f0, SHA-256 6e2409f064a1b903...), the
design in it by its own content id (d53477bd, SHA-256 d53477bd26a110d5...),
copied into the work folder. Its three features: 3DSketch1 (F1) with five
lines c3, c5, c7, c9 and c11 from corner to corner and the fit-point spline
c12 through all six corners; Plane1 (F2) across c12 at its start; Sketch1
(F3) on it, an 8 mm circle at the spline's start.

The checks, each by mitcad-cli run on the design:

- the `sketch3d` query's route of c12 alone is c12, open; with Chain
  Selection it is all six curves, closed (the lines join the spline's two
  ends);
- the sweep of F3's circle along c12 alone builds (status ok) one valid
  solid (the `check_geometry` query: valid, a solid, no invalid finding);
- with Chain Selection the sweep is refused in words: the path crosses or
  touches itself, and Chain Selection took the joined curves; never "the
  sweep produced an invalid shape";
- a Pipe along the chained loop is refused in the same words.

Skipped when the folder or the design is not there.

  python3 sweep-chained-loop-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2159"
ARCHIVE = "6e2409f0"  # the report's archive
DESIGN = "d53477bd"  # the design in it
SKIP = "sweep chained loop reported: skipped"

SKETCH3D = "F1"
PROFILE_SKETCH = "F3"
SPLINE = "c12"
NEW = "F4"  # the feature added after the design's three
MEETS = "the path crosses or touches itself"
CHAINED = "Chain Selection also took the curves joined to the picked ones"
INVALID = "invalid shape"


def path(chain):
    return {"spatial_sketch": SKETCH3D, "curves": [SPLINE], "chain": chain}


def profile_region(cli, work, design):
    """The one region of the profile's sketch."""
    _, profiles = run(cli, work, "profiles", design, [],
                      query={"query": "profiles", "sketch": PROFILE_SKETCH, "measures": True})
    check(isinstance(profiles, list), f"the profiles query answered {str(profiles)[:400]}")
    regions = [p["region"] for p in profiles if p.get("outline", True)]
    check(len(regions) == 1, f"the profile's sketch has {len(regions)} regions, not 1: {profiles}")
    return regions[0]


def check_routes(cli, work, design):
    """The route of the spline alone and chained."""
    routes = [{"query": "sketch3d", "uid": SKETCH3D, "path": {"curves": [SPLINE], "chain": chain}}
              for chain in (False, True)]
    _, answers = run(cli, work, "routes", design, [], query=routes)
    alone, chained = (a.get("route", {}) for a in answers)
    check(alone.get("curves") == [SPLINE] and alone.get("closed") is False,
          f"the route of {SPLINE} alone is {alone}")
    print(f"ok   the route of {SPLINE} alone: {alone.get('curves')}, open")
    curves = chained.get("curves", [])
    check(len(curves) == 6 and chained.get("closed") is True,
          f"the chained route of {SPLINE} is {chained}")
    print(f"ok   the chained route: {', '.join(curves)}, closed")


def refused(cli, work, design, case, definition):
    """`definition` is refused in words: the path meets itself and Chain
    Selection took the joined curves."""
    steps = [{"cmd": "add_feature", "def": definition},
             {"expect": {"feature": NEW, "status": "error", "error_contains": MEETS}},
             {"expect": {"feature": NEW, "status": "error", "error_contains": CHAINED}}]
    _, answer = run(cli, work, case, design, steps, query={"query": "feature", "uid": NEW})
    text = str(answer)
    check(INVALID not in text, f"{case}: the refusal still says '{INVALID}': {text[:600]}")
    print(f"ok   {case}: refused in words, the path meets itself and Chain Selection is named")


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
    check([f.get("uid") for f in features] == ["F1", "F2", "F3"],
          f"the design's features are {[f.get('uid') for f in features]}")
    spline = [c for c in features[0].get("curves", []) if c.get("id") == SPLINE]
    check(len(spline) == 1 and spline[0].get("type") == "fitted_spline", f"{SKETCH3D} has no spline {SPLINE}")

    check_routes(options.cli, work, design)
    region = profile_region(options.cli, work, design)
    profile = {"sketch": PROFILE_SKETCH, "region": region}

    # Chain Selection off: the spline alone.
    sweep = {"type": "sweep", "profiles": [profile], "path": path(False), "operation": "new_body"}
    geometry = {"query": "check_geometry", "bodies": [f"{NEW}.b0"], "gap": 0, "small": 0,
                "intersections": True}
    steps = [{"cmd": "add_feature", "def": sweep}, {"expect": {"feature": NEW, "status": "ok"}}]
    _, answer = run(options.cli, work, "sweep-alone", design, steps, query=geometry)
    check(isinstance(answer, dict), f"check_geometry answered {str(answer)[:400]}")
    bodies = answer.get("bodies", [])
    check(len(bodies) == 1, f"the sweep along the spline: {len(bodies)} bodies checked")
    body = bodies[0]
    check(body.get("valid") is True, f"the sweep along the spline is not valid: {body}")
    check(body.get("kind") == "solid", f"the sweep along the spline is a {body.get('kind')}")
    invalid = [f for f in answer.get("findings", []) if f.get("severity") == "invalid"]
    check(not invalid, f"the sweep along the spline: invalid findings: {invalid[:3]}")
    print(f"ok   the sweep along the spline alone: one valid solid of {body.get('faces')} faces")

    # Chain Selection on, as the panel starts: the closed loop.
    refused(options.cli, work, design, "sweep-chained", dict(sweep, path=path(True)))
    pipe = {"type": "pipe", "path": path(True), "size": 8, "operation": "new_body"}
    refused(options.cli, work, design, "pipe-chained", pipe)
    return 0


if __name__ == "__main__":
    sys.exit(main())

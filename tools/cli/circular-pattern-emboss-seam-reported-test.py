# SPDX-License-Identifier: MIT
"""The Circular Pattern of the reported vase of GitHub mitcad/Mitcad#1264
(mitcad#3748, after mitcad#3678; never committed), built by the real
kernel.

The design is the reporter's `02.mitcad` in `github-1264/` under
MITCAD_MITCAD_REPORTED, found by its content id or by the id of the report's
`02.zip` that holds it, copied into the work folder. Sketch1 (F1) on XZ, a
spline profile revolved a full turn about its line c13, which lies on the Z
axis (Revolve1, F2; body F2.b0), so that the side's seam lies in Sketch1's
plane; Fillet1 (F3) on the foot; Shell1 (F4) with the top open; Sketch2
(F5), a slot; Emboss1 (F6), the slot embossed on the side; Fillet2 (F7)
round the emboss's top. The report: a Circular Pattern of Emboss1 and
Fillet2, Quantity 4 over 360 degrees about the vase's axis with Adjust,
failed as one copy's rib crosses the side's seam ("the tool body runs along
a curved face of the body right on its seam").

The checks, each by mitcad-cli run on the design:

- the design's own volumes: with the marker after Shell1 (the vase without
  the rib) and as saved (with it), the rib and its rounding adding the
  difference;
- Adjust, in preview and on OK: one valid body whose volume is the saved
  design's plus three more ribs with their roundings (the copies are the
  same rib turned about the vase's axis, which turns the vase onto itself),
  and the three copies' top faces;
- the saved design opened again: the pattern as before; Identical and
  Optimized, each in preview and on OK, the same; Adjust again.

The volumes are compared within a relative 1e-5 (3 mm3 of the vase's about
3e5): a rib without its rounding differs by some 200 mm3, a missing rib by
thousands.

Skipped when the folder or the design is not there.

  python3 circular-pattern-emboss-seam-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-1264"
DESIGN = "3e1d542c"  # 02.mitcad
ARCHIVE = "14d29345"  # 02.zip, the report's attachment
SKIP = "circular pattern emboss seam reported: skipped"

BODY = "F2.b0"
COPIES = 4
TOLERANCE = 1e-5
NAME = "CircularPattern1"


def pattern(compute):
    """The report's Circular Pattern: Emboss1 and Fillet2 four times about
    the vase's axis (Sketch1's line c13 lies on the Z axis) over a full
    turn."""
    return {"type": "circular_pattern",
            "objects": {"type": "features", "features": ["F6", "F7"]},
            "axis": {"type": "origin", "axis": "z"}, "quantity": COPIES,
            "angle": 2.0 * math.pi, "compute": compute, "cell_names": True}


def volume(case, answer):
    """The one body's volume in a `bodies` query's answer with its
    properties; the body a solid."""
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    check(isinstance(bodies, list) and len(bodies) == 1,
          f"{case}: {len(bodies) if isinstance(bodies, list) else bodies} bodies, not one")
    body = bodies[0]
    check(body.get("uid") == BODY, f"{case}: the body is {body.get('uid')}, not {BODY}")
    check(body.get("kind") == "solid", f"{case}: the body is {body.get('kind')}, not a solid")
    return float(body["volume"])


BODIES = {"query": "bodies", "properties": True}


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
    names = [f.get("name") for f in stored.get("features", [])]
    check(names == ["Sketch1", "Revolve1", "Fillet1", "Shell1", "Sketch2", "Emboss1", "Fillet2"],
          f"the design's features are {names}")
    check(not any(f.get("type") == "circular_pattern" for f in stored["features"]),
          "the design holds a circular pattern already")
    region = feature(stored, "Emboss1")["profiles"][0]["region"]
    top = f"F6:end({region})"

    # The vase without the rib and with it.
    _, answer = run(options.cli, work, "shell", design,
                    [{"cmd": "set_marker", "position": 4},
                     {"expect": {"feature": "Shell1", "status": "ok", "bodies": 1}}],
                    query=BODIES)
    shell = volume("shell", answer)
    _, answer = run(options.cli, work, "ribbed", design,
                    [{"expect": {"feature": "Emboss1", "status": "ok"}},
                     {"expect": {"feature": "Fillet2", "status": "ok", "bodies": 1}}],
                    query=BODIES)
    ribbed = volume("ribbed", answer)
    rib = ribbed - shell
    check(rib > 0.0, f"the rib adds {rib} mm3")
    expected = ribbed + (COPIES - 1) * rib
    print(f"ok   the vase {shell:.3f} mm3, with its rib {ribbed:.3f}: four ribs {expected:.3f}")

    def built(what, uid=None):
        """Expectations of the patterned vase: one body of four ribs' volume
        and, with the pattern's uid, the copies' top faces."""
        steps = [{"expect": {"feature": NAME, "status": "ok", "bodies": 1}},
                 {"expect": {"body": BODY, "volume": expected, "tolerance": TOLERANCE}}]
        if uid is not None:
            steps += [{"expect": {"body": BODY, "has_face": f"{uid}:inst{n}({top})"}}
                      for n in range(1, COPIES)]
        return [{"comment": what}] + steps

    # Adjust, the report's: preview and OK.
    saved = os.path.join(work, "patterned.mitcad")
    # A script's preview step requires the preview's status to be ok.
    _, answer = run(options.cli, work, "adjust", design,
                    [{"preview": {"cmd": "add_feature", "def": pattern("adjust")}},
                     {"cmd": "add_feature", "def": pattern("adjust"), "name": NAME}]
                    + built("Adjust on OK"),
                    query=BODIES, save=saved)
    check(abs(volume("adjust", answer) - expected) <= TOLERANCE * expected,
          "adjust: the volume differs")
    patterns = [f for f in load(saved)["features"] if f.get("type") == "circular_pattern"]
    check(len(patterns) == 1, f"{len(patterns)} circular patterns saved, not 1")
    uid = patterns[0]["uid"]
    print(f"ok   Adjust: the pattern ({uid}) previews and builds one solid of four ribs")

    # Opened again; Identical and Optimized, then Adjust again.
    steps = built("The saved pattern opened again", uid)
    for compute in ("identical", "optimized", "adjust"):
        edit = {"cmd": "edit_feature", "uid": uid, "def": pattern(compute)}
        steps += [{"preview": edit}, edit] + built(f"{compute} on OK", uid)
    _, answer = run(options.cli, work, "reopened", saved, steps, query=BODIES)
    volume("reopened", answer)
    print("ok   the saved pattern opened again; Identical, Optimized and Adjust each preview and "
          "build one solid of four ribs with the copies' top faces")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""Surface Loft between two circles on perpendicular planes on the reported
design of GitHub mitcad/Mitcad#1058 (mitcad#3154, the follow-up of
mitcad#3051), with the real kernel.

The design: two circles of radius 25, each two projected half circles
meeting at the top and the bottom (z = +-25): Sketch4 (F25) on the plane
x = -40 about (-40, 0, 0), Sketch2 (F22) on the plane y = -40 about
(0, -40, 0); Loft1 (F28), a surface loft from Sketch4's c1 chained to
Sketch2's c5 chained, Tangent Edges Merge, free ends, no rails; and two
quarter circles of radius 40 about (-40, -40) from the one circle's top
(bottom) to the other's, Sketch5's c10 at z = 25 and Sketch6's c5 at
z = -25, the rails the reporter tried to add. The design was saved with the
marker before Loft1.

The archive is found under MITCAD_MITCAD_REPORTED in `surface-loft-circles/`
by its content id (the first 8 hex digits of its SHA-256), the design in it
by its own, unpacked into the work folder (skipped when it is not there).
Each case is a `mitcad-cli run` of the design:

- saved: the marker past Loft1, which builds with Merge as saved; then
  edited to Keep and back to Merge. Each state is checked as committed and
  again after a Recompute All;
- recreated, merge and keep: with the marker before Loft1, the same loft
  made anew from Sketch4's c1 and Sketch2's c5 (chained), previewed first
  (the preview must be ok), then committed (which reuses the preview's
  result, so that the preview's sheet is the one checked), then checked
  again after a Recompute All;
- rails, merge and keep: the same with Sketch5's c10 and Sketch6's c5 as
  rails.

On each sheet, points measured with construction points (`measure` against
the body):

- both whole circles lie on it (eight points round each, within ON_CIRCLE);
- without rails it is untwisted: the sheet between two sections is ruled
  (OCCT lofts two sections with straight lines across), and lines across
  that pair each circle's points with their mirror images in the plane
  x = y, the sections' plane of symmetry (the inner sides nearest the
  corner at (-40, -40) together), have their middles on the ellipse
  (-20 + 12.5 cos t, -20 + 12.5 cos t, 25 sin t) in that plane: eight of
  its points lie on the sheet within ACROSS. A sheet whose circles were
  paired mirrored (the twist of mitcad#3051) runs about 17.7 mm away from
  the ellipse's points at z = 0;
- with rails it bends round the corner through them: three points along
  each rail lie on it within ON_RAIL (as geometry.loft_tangent_edges'
  `perpendicular circles with rails`).

A Merge sheet without rails is one face (one smooth loop per section).

  python3 surface-loft-circles-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import zipfile

SKIP = "surface loft circles reported: skipped"

DESIGN = {"folder": "surface-loft-circles", "archive": "47ab3fb4", "design": "873f040a"}

ON_CIRCLE = 1e-5  # mm, a section circle's point off the sheet
# mm, a middle of a line across off the sheet: the owner's geometric
# tolerance; a twisted sheet misses the points at z = 0 by about 17.7 mm.
ACROSS = 1e-2
ON_RAIL = 1e-3  # mm, a rail's point off the sheet (geometry.loft_tangent_edges)

RADIUS = 25.0
FIRST_CENTRE = (-40.0, 0.0, 0.0)  # Sketch4 (F25), the plane x = -40
SECOND_CENTRE = (0.0, -40.0, 0.0)  # Sketch2 (F22), the plane y = -40
RAIL_CENTRE = (-40.0, -40.0)
RAIL_RADIUS = 40.0

LOFT = "F28"
SECTIONS = [
    {"type": "curves", "sketch": "F25", "curves": ["c1"], "chain": True},
    {"type": "curves", "sketch": "F22", "curves": ["c5"], "chain": True},
]
RAILS = [
    {"sketch": "F26", "curves": ["c10"]},
    {"sketch": "F27", "curves": ["c5"]},
]


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design unpacked into `work` and its contents, or None after the
    skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, DESIGN["folder"])
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{DESIGN['folder']} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip") or not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != DESIGN["archive"]:
                continue
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".mitcad"):
                    continue
                data = z.read(info)
                if content_id(data) == DESIGN["design"]:
                    os.makedirs(work, exist_ok=True)
                    design = os.path.join(work, "reported.mitcad")
                    with open(design, "wb") as out:
                        out.write(data)
                    return design, json.loads(data)
        fail(f"the archive {DESIGN['archive']} holds no design {DESIGN['design']}")
    print(f"{SKIP} (no archive {DESIGN['archive']} in {folder})")
    return None


def run(cli, work, case, steps, design):
    """mitcad-cli run of `steps` on the design; a failed expectation fails
    the test with the CLI's words."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    done = subprocess.run([cli, "run", script, "--json", "--open", design],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")


class Uids:
    """The uids the features added by a script get: one past the design's
    largest, or its `next_feature` when that is further (as a design is
    read, mitcad#1320)."""

    def __init__(self, stored):
        numbers = [int(m.group(1)) for f in stored.get("features", [])
                   if (m := re.fullmatch(r"F(\d+)", str(f.get("uid", ""))))]
        self.next = max([1] + [n + 1 for n in numbers] + [int(stored.get("next_feature") or 0)])

    def take(self):
        uid = f"F{self.next}"
        self.next += 1
        return uid


# --- Points

def angles(count):
    return [2 * math.pi * k / count for k in range(count)]


def circle_points():
    """Eight points round each section circle, both starting at the top
    and running the same way about the corner."""
    points = []
    for t in angles(8):
        c, s = math.cos(t), math.sin(t)
        points.append([FIRST_CENTRE[0], FIRST_CENTRE[1] + RADIUS * c, RADIUS * s])
        points.append([SECOND_CENTRE[0] + RADIUS * c, SECOND_CENTRE[1], RADIUS * s])
    return points


def across_points():
    """The middles of the untwisted lines across: each circle's point and
    its mirror image in x = y, halfway."""
    points = []
    for t in angles(8):
        c, s = math.cos(t), math.sin(t)
        middle = 0.5 * (FIRST_CENTRE[0] + SECOND_CENTRE[0]) + 0.5 * RADIUS * c
        points.append([middle, middle, RADIUS * s])
    return points


def rail_points():
    """Three points along each rail, between its ends."""
    points = []
    for z in (RADIUS, -RADIUS):
        for k in (1, 2, 3):
            a = 0.5 * math.pi * k / 4
            points.append([RAIL_CENTRE[0] + RAIL_RADIUS * math.cos(a),
                           RAIL_CENTRE[1] + RAIL_RADIUS * math.sin(a), z])
    return points


def add_points(uids, points):
    """Steps that add the points as fixed construction points; their uids."""
    steps = []
    taken = []
    for point in points:
        taken.append(uids.take())
        steps.append({"cmd": "add_feature", "def": {
            "type": "construction_point", "definition": {"type": "fixed", "point": point}}})
    return steps, taken


def on_body(body, groups, state):
    """Steps that measure each group's points against `body`: (what, uids,
    tolerance) per group."""
    steps = [{"comment": f"{state}: the points on {body}."}]
    for what, uids, tolerance in groups:
        steps.append({"comment": f"{state}: {what}."})
        for uid in uids:
            steps.append({"expect": {
                "query": {"query": "measure", "a": {"datum": uid}, "b": {"body": body}},
                "result": {"between": {"distance": 0}}, "tolerance": tolerance}})
    return steps


def loft_def(tangent_edges, rails=False):
    definition = {"type": "loft", "sections": SECTIONS, "surface": True, "operation": "new_body",
                  "tangent_edges": tangent_edges}
    if rails:
        definition["rails"] = RAILS
    return definition


def built(uid, faces=None):
    steps = [{"expect": {"feature": uid, "status": "ok"}}, {"expect": {"bodies": 1}}]
    if faces is not None:
        steps.append({"expect": {"body": f"{uid}.b0", "faces": faces}})
    return steps


RECOMPUTE = {"cmd": "recompute", "all": True}


# --- Cases

def saved(cli, work, design, stored):
    """Loft1 as saved (Merge), edited to Keep and back, each committed and
    recomputed."""
    uids = Uids(stored)
    body = f"{LOFT}.b0"
    point_steps, circles = add_points(uids, circle_points())
    across_steps, across = add_points(uids, across_points())
    groups = [("both whole circles", circles, ON_CIRCLE), ("the untwisted lines across", across, ACROSS)]
    steps = [{"comment": "GitHub #1058 (mitcad#3154): Loft1 as saved, the marker past it."},
             {"cmd": "set_marker", "position": len(stored["features"])}]
    steps += built(LOFT, faces=1)
    steps += point_steps + across_steps
    steps += on_body(body, groups, "Merge, committed")
    steps += [RECOMPUTE] + built(LOFT, faces=1) + on_body(body, groups, "Merge, recomputed")
    for mode in ("keep", "merge"):
        edit = {"cmd": "edit_feature", "uid": LOFT, "def": loft_def(mode)}
        steps += [{"comment": f"Loft1 edited to Tangent Edges {mode}."}, {"preview": edit}, edit]
        faces = 1 if mode == "merge" else None
        steps += built(LOFT, faces) + on_body(body, groups, f"{mode}, committed")
        steps += [RECOMPUTE] + built(LOFT, faces) + on_body(body, groups, f"{mode}, recomputed")
    run(cli, work, "saved", steps, design)
    print("ok   Loft1 as saved, with Merge, Keep and Merge again, committed and recomputed: through both whole "
          f"circles within {ON_CIRCLE} mm, untwisted within {ACROSS} mm")


def recreated(cli, work, design, stored, mode, rails):
    """The loft made anew before Loft1: previewed, committed, recomputed."""
    case = f"{'rails' if rails else 'recreated'}-{mode}"
    uids = Uids(stored)
    loft = uids.take()
    body = f"{loft}.b0"
    add = {"cmd": "add_feature", "def": loft_def(mode, rails)}
    marker = next(i for i, f in enumerate(stored["features"]) if f["uid"] == LOFT)
    steps = [{"comment": f"GitHub #1058 (mitcad#3154): the loft made anew before Loft1, {case}."},
             {"cmd": "set_marker", "position": marker},
             {"preview": add}, add]
    faces = 1 if mode == "merge" and not rails else None
    steps += built(loft, faces)
    point_steps, circles = add_points(uids, circle_points())
    steps += point_steps
    groups = [("both whole circles", circles, ON_CIRCLE)]
    if rails:
        rail_steps, on_rails = add_points(uids, rail_points())
        steps += rail_steps
        groups.append(("the rails", on_rails, ON_RAIL))
    else:
        across_steps, across = add_points(uids, across_points())
        steps += across_steps
        groups.append(("the untwisted lines across", across, ACROSS))
    steps += on_body(body, groups, "previewed and committed")
    steps += [RECOMPUTE] + built(loft, faces) + on_body(body, groups, "recomputed")
    run(cli, work, case, steps, design)
    shape = f"through the rails within {ON_RAIL} mm" if rails else f"untwisted within {ACROSS} mm"
    print(f"ok   {case}: previewed, committed and recomputed through both whole circles within "
          f"{ON_CIRCLE} mm, {shape}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    found = find_design(work)
    if found is None:
        return 0
    design, stored = found
    loft = next((f for f in stored["features"] if f.get("uid") == LOFT), None)
    check(loft is not None and loft.get("type") == "loft", f"the design has no loft {LOFT}")
    check(loft["sections"] == SECTIONS and loft.get("tangent_edges") == "merge" and not loft.get("rails"),
          f"{LOFT} is not the reported loft: {json.dumps(loft)}")
    saved(options.cli, work, design, stored)
    for rails in (False, True):
        for mode in ("merge", "keep"):
            recreated(options.cli, work, design, stored, mode, rails)
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""The reported wrapped Emboss with a narrowing Taper Angle of GitHub
mitcad/Mitcad#1341 (mitcad#3868; never committed), built by the real
kernel.

The design is the reporter's in `github-1341/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's zip that holds it,
copied into the work folder. Sketch1 (F1), a circle of 100 mm diameter;
Extrude1 (F2, body F2.b0), the cylinder; Shell1 (F3) with its end open;
Sketch2 (F4), an equilateral triangle of 15 mm sides, its base around the
cylinder's axis; Emboss1 (F5), the triangle wrapped onto the side and
raised with Depth 4.5 mm and Taper Angle -45 degrees. The report: a Depth
past 4.5 mm fails, and the reporter expected the Depth to stay the height.

The Depth is the height: the top lies on the radius 50 + Depth at any
angle. A narrowing taper moves the top's edges in by Depth tan(angle); on
the top's development the triangle is stretched around the axis by (50 +
Depth) / 50, and its inradius reaches the move at 4.515 mm for -45 degrees
and 8.047 mm for -30 degrees (geometry/tests/test_emboss.cpp,
test_the_reported_triangle_reaches_its_depth). Past that nothing of the
profile is left to reach the Depth.

The checks, each by mitcad-cli run on the design, each edit previewed and
then made (the preview and the committed feature agree):

- as saved and at 4.51 mm (-45 degrees), 5 and 8 mm (-30 degrees): Emboss1
  builds one body whose top face (`F5:end(<region>)`) lies on a cylinder
  of the radius 50 + Depth;
- at 4.52 and 4.55 mm (-45 degrees) and 8.1 mm (-30 degrees): refused, in
  preview and on OK, with the message that asks for a smaller Depth or a
  Taper Angle closer to zero.

Skipped when the folder or the design is not there.

  python3 emboss-wrap-taper-depth-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-1341"
DESIGN = "cfefc8ea"  # the design in the report's zip
ARCHIVE = "56fcb883"  # the report's zip
SKIP = "emboss wrap taper depth reported: skipped"

BODY = "F2.b0"
RADIUS = 50.0
REFUSAL = ("the taper closes the whole profile before the emboss reaches its Depth; "
           "make the Depth smaller or the Taper Angle closer to zero")
FACES = {"query": "faces", "body": BODY, "geometry": True, "surface": "cylinder"}

# (Taper Angle in degrees, Depth in mm, whether it builds.)
CASES = [(-45, 4.51, True), (-45, 4.52, False), (-45, 4.55, False),
         (-30, 5.0, True), (-30, 8.0, True), (-30, 8.1, False)]


def definition(design, emboss, degrees, depth):
    """Emboss1's definition as its panel's edit sends it: the file's entry
    without its timeline fields, with the Depth and the Taper Angle."""
    timeline = ("uid", "name", "suppressed", "suppressed_when", "component", "visible",
                "display_size", "import_note", "acknowledged_warning", "split_pieces")
    value = {k: v for k, v in emboss.items() if k not in timeline}
    value["depth"] = f"{depth} mm"
    value["taper_angle"] = f"{degrees} deg"
    return value


def top_radius(case, answer, top):
    """The radius of the cylinder the face named `top` lies on, in a
    `faces` query's answer."""
    faces = answer.get("faces", []) if isinstance(answer, dict) else answer
    found = [f for f in faces if top in f.get("names", [])]
    check(len(found) == 1, f"{case}: {len(found)} cylindrical faces named {top}, not one")
    radius = found[0].get("radius", found[0].get("geometry", {}).get("radius"))
    check(radius is not None, f"{case}: the top face has no radius: {found[0]}")
    return float(radius)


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
    check(names == ["Sketch1", "Extrude1", "Shell1", "Sketch2", "Emboss1"],
          f"the design's features are {names}")
    emboss = feature(stored, "Emboss1")
    check(emboss.get("type") == "emboss" and emboss["uid"] == "F5", f"Emboss1 is {emboss}")
    top = f"F5:end({emboss['profiles'][0]['region']})"

    # As saved: 4.5 mm at -45 degrees.
    _, answer = run(options.cli, work, "saved", design,
                    [{"expect": {"feature": "Emboss1", "status": "ok", "bodies": 1}}], query=FACES)
    radius = top_radius("as saved", answer, top)
    check(abs(radius - (RADIUS + 4.5)) <= 1e-5, f"as saved: the top on the radius {radius}, not 54.5")
    print(f"ok   as saved: the top on the radius {radius:.6f} (4.5 mm above the side)")

    for degrees, depth, builds in CASES:
        case = f"{degrees} deg {depth} mm"
        edit = {"cmd": "edit_feature", "uid": "F5", "def": definition(stored, emboss, degrees, depth)}
        if builds:
            steps = [{"preview": edit}, edit,
                     {"expect": {"feature": "Emboss1", "status": "ok", "bodies": 1}}]
            _, answer = run(options.cli, work, case.replace(" ", "-"), design, steps, query=FACES)
            radius = top_radius(case, answer, top)
            check(abs(radius - (RADIUS + depth)) <= 1e-5,
                  f"{case}: the top on the radius {radius}, not {RADIUS + depth}")
            print(f"ok   {case}: previews and builds, the top on the radius {radius:.6f}")
        else:
            steps = [{"preview": edit, "error_contains": REFUSAL}, edit,
                     {"expect": {"feature": "Emboss1", "status": "error", "error_contains": REFUSAL}}]
            run(options.cli, work, case.replace(" ", "-"), design, steps)
            print(f"ok   {case}: refused in preview and on OK, asking for a smaller Depth or a "
                  "Taper Angle closer to zero")
    return 0


if __name__ == "__main__":
    sys.exit(main())

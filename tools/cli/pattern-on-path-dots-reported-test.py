# SPDX-License-Identifier: MIT
"""Pattern on Path's dots on the reported design (mitcad#3152, the
after-check of mitcad#3050 and mitcad#3144; never committed), built by the
real kernel.

The design is in an archive in `pattern-on-path-dots/` under
MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
its SHA-256), the design in it by its own, unpacked into the work folder.
A thin triangular wall 40 mm high (its outer outline the sketch's
triangle (0, 0), (135, 0), (0, 50), its corners rounded 6, 2 and 6 mm), a
half pin of 4 mm extruded from the top face up to the bottom face and
joined to the wall, and PathPattern1: the pin 40 times along the wall's
outer top edge with its tangent chain (the whole outline, 303.96 mm,
Adjust), elements 16, 32 and 38 suppressed. The report was made with the
pattern's edit open: the file's marker stands just before it.

mitcad-cli run opens the design and previews the pattern's edit as its
panel does (`--preview`), the definition from the file with its own
parameters given by their expressions, twice:

- as saved (16, 32 and 38 suppressed): the preview is ok and reports a
  point for each of the 40 elements (`element_points`), where the panel
  puts the element's dot (mitcad#3050). Each point is at its copy: at
  mid-height of the wall (the pin runs from the bottom to the top), at
  the wall's outline, along the straight parts and around the rounded
  corners alike, its neighbours one spacing (303.96 / 39 mm) apart or a
  little less across a corner, and where the element's transform moves
  the original's point; the suppressed 16, 32 and 38 have points of their
  own, apart from their neighbours' (each dot can be clicked by itself);
- with only 32 suppressed: 16 and 38, now copies, keep their points, so a
  dot stays where its copy comes back when it is clicked.

Skipped when the folder, the archive or the design is not there.

  python3 pattern-on-path-dots-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

ARCHIVE = "dc017aea"
DESIGN = "6b74ea00"
FOLDER = "pattern-on-path-dots"
SKIP = "pattern on path dots reported: skipped"

PATTERN = "PathPattern1"
COUNT = 40
SUPPRESSED = [16, 32, 38]
SPACING = 303.96 / 39  # mm, the pattern's extent over its elements
OUTLINE = [(0.0, 0.0), (135.0, 0.0), (0.0, 50.0)]  # the wall's outer outline, sharp
HEIGHT = 20.0  # mm, the middle of the pin's 0 to 40

# Tolerances (mm). The point is the middle of the copy's box: the half pin
# (radius 2) stands up to about 1.5 mm off the outline, and its box turns
# with it; a rounded corner (radius 6) lies up to 2.6 mm inside the sharp
# outline. The fault of mitcad#3050 put dots tens of millimetres off.
AT_HEIGHT = 1.0
AT_OUTLINE = 5.0
AT_TRANSFORM = 2.5
CLOSEST = 3.0  # a corner shortens the step to about 6.1 mm
FARTHEST = SPACING + 2.5
KEPT = 1.0  # a suppressed element's point against its copy's


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design unpacked into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip") or not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".mitcad"):
                    continue
                data = z.read(info)
                if content_id(data) == DESIGN:
                    os.makedirs(work, exist_ok=True)
                    design = os.path.join(work, "reported.mitcad")
                    with open(design, "wb") as out:
                        out.write(data)
                    return design
        fail(f"the archive {ARCHIVE} holds no design {DESIGN}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def edited(design, feature, suppressed):
    """The pattern's definition as its panel's edit sends it: the file's
    entry without its timeline fields, its own parameters given by their
    expressions, with `suppressed` elements."""
    own = {
        p["name"]: p["expression"]
        for p in design.get("parameters", [])
        if p.get("owner") == feature["uid"] and "expression" in p
    }

    def values(value):
        if isinstance(value, dict):
            return {k: values(v) for k, v in value.items()}
        if isinstance(value, list):
            return [values(v) for v in value]
        if isinstance(value, str) and value in own:
            return own[value]
        return value

    timeline = ("uid", "name", "suppressed", "suppressed_when", "component", "visible",
                "display_size", "import_note", "acknowledged_warning", "split_pieces")
    definition = {k: values(v) for k, v in feature.items() if k not in timeline}
    definition["suppressed_elements"] = suppressed
    return definition


def preview(cli, work, case, design, command):
    """mitcad-cli run of an empty script on the design with the command
    previewed; the preview's answer."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": "mitcad#3152: the pattern's edit previewed, nothing else."}], f)
    request = os.path.join(work, f"{case}-command.json")
    with open(request, "w", encoding="utf-8") as f:
        json.dump(command, f, indent=1)
    answer = os.path.join(work, f"{case}-preview.json")
    done = subprocess.run([cli, "run", script, "--open", design, "--preview", request, answer],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    with open(answer, encoding="utf-8") as f:
        report = json.load(f)
    check(report.get("status") == "ok",
          f"{case}: the preview is {report.get('status')}: {report.get('error')}")
    return report


def points_of(case, report):
    points = report.get("element_points")
    check(isinstance(points, list) and len(points) == COUNT,
          f"{case}: {len(points or [])} element points, not {COUNT}")
    for number, point in enumerate(points):
        check(isinstance(point, list) and len(point) == 3,
              f"{case}: element {number} has no point ({point})")
    return points


def moved(rows, point):
    """A point moved by an element's transform (3 rows of 4)."""
    return [sum(rows[i][j] * point[j] for j in range(3)) + rows[i][3] for i in range(3)]


def outline_distance(point):
    """How far a point is from the wall's sharp outer outline, in plan."""
    best = math.inf
    for a, b in zip(OUTLINE, OUTLINE[1:] + OUTLINE[:1]):
        ab = (b[0] - a[0], b[1] - a[1])
        t = ((point[0] - a[0]) * ab[0] + (point[1] - a[1]) * ab[1]) / (ab[0] ** 2 + ab[1] ** 2)
        t = max(0.0, min(1.0, t))
        best = min(best, math.dist(point[:2], (a[0] + ab[0] * t, a[1] + ab[1] * t)))
    return best


def text(point):
    return "(" + ", ".join(f"{v:.3f}" for v in point) + ")"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work)
    if design is None:
        return 0
    with open(design, encoding="utf-8") as f:
        stored = json.load(f)
    pattern = next((f for f in stored["features"] if f.get("name") == PATTERN), None)
    check(pattern is not None, f"the design has no {PATTERN}")
    check(pattern.get("type") == "path_pattern", f"{PATTERN} is a {pattern.get('type')}")
    check(pattern.get("suppressed_elements") == SUPPRESSED,
          f"{PATTERN} suppresses {pattern.get('suppressed_elements')}, not {SUPPRESSED}")
    edit = {"cmd": "edit_feature", "uid": pattern["uid"]}

    # As saved: a point for every element, each at its copy.
    case = "as-saved"
    report = preview(options.cli, work, case, design, {**edit, "def": edited(stored, pattern, SUPPRESSED)})
    points = points_of(case, report)
    elements = report.get("elements")
    check(isinstance(elements, list) and len(elements) == COUNT,
          f"{case}: {len(elements or [])} element transforms, not {COUNT}")
    for number, point in enumerate(points):
        what = f"element {number}{' (suppressed)' if number in SUPPRESSED else ''} at {text(point)}"
        check(abs(point[2] - HEIGHT) <= AT_HEIGHT, f"{what}: not at the pin's mid-height {HEIGHT}")
        off = outline_distance(point)
        check(off <= AT_OUTLINE, f"{what}: {off:.3f} mm off the wall's outline")
        where = moved(elements[number], points[0])
        check(math.dist(point, where) <= AT_TRANSFORM,
              f"{what}: {math.dist(point, where):.3f} mm from where its transform moves the "
              f"original's point, {text(where)}")
    for number in range(1, COUNT):
        step = math.dist(points[number - 1], points[number])
        check(CLOSEST <= step <= FARTHEST,
              f"elements {number - 1} and {number}: {step:.3f} mm apart, the spacing is {SPACING:.3f}")
    print(f"ok   {COUNT} element points along the wall's outline, each at its copy, "
          f"{SPACING:.3f} mm apart or a little less across the corners")
    for number in SUPPRESSED:
        nearest = min(math.dist(points[number], points[other])
                      for other in range(COUNT) if other != number)
        check(nearest >= CLOSEST,
              f"the suppressed element {number}'s point is {nearest:.3f} mm from another one")
    print(f"ok   the suppressed {', '.join(map(str, SUPPRESSED))} have points of their own, "
          f"where their copies would be")

    # Only 32 suppressed: 16 and 38 come back where their dots were.
    case = "restored"
    again = preview(options.cli, work, case, design, {**edit, "def": edited(stored, pattern, [32])})
    restored = points_of(case, again)
    for number in (16, 38):
        apart = math.dist(points[number], restored[number])
        check(apart <= KEPT,
              f"element {number}: its copy's point {text(restored[number])} is {apart:.3f} mm from "
              f"its suppressed point {text(points[number])}")
    print("ok   16 and 38 restored: their copies are where their dots were")
    return 0


if __name__ == "__main__":
    sys.exit(main())

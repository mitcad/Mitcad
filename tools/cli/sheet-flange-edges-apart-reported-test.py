# SPDX-License-Identifier: MIT
"""One Flange on four edges that do not meet, on the reported design of
MitCad Cloud report #1531 (mitcad#4051; never committed), built by the real
kernel.

The design is the reporter's in `cloud-1531/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. Its sheet (Face1, body F3.b3) is one flat
plate of five panels in one plane; SheetFlange1 to SheetFlange4 are four
single flanges (90 degrees, Inner Length 22 mm, Bend Line, offsets 0 mm,
corner Open) on the two ends of each side flap (panels 5 and 7). The
report: the four edges picked into one Flange failed with "Select a
straight edge of a flat face of the sheet."

The checks, by mitcad-cli run on the design:

- before the flanges, every edge of the body along one of the four walls
  on the sheet's front or back is that wall's boundary, straight, in the
  `sheet_reference` answer, with the point picked and without: the kernel
  joins the coplanar caps of the five panels into one face named after
  one of them, and the edge named by that face and a wall of another
  panel was the pick that had no boundary;
- SheetFlange1 to SheetFlange4 build; the body's volume with them;
- SheetFlange1 to SheetFlange4 deleted, one Flange on their four edges
  (90 degrees, Inner Length 22 mm, Bend Line) builds in preview and on OK,
  one wall on each edge with free ends, and the body's volume equals the
  four single flanges' within 0.000001 mm3;
- the sheet unfolds: the Flat Pattern is valid and holds the new flange's
  four bends.

Skipped when the folder or the design is not there.

  python3 sheet-flange-edges-apart-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1531"
DESIGN = "22ee50d2"
ARCHIVE = "5d6d7e3e"  # the report's archive that holds it
SKIP = "sheet flange edges apart reported: skipped"

BODY = "F3.b3"
SINGLES = ["SheetFlange1", "SheetFlange2", "SheetFlange3", "SheetFlange4"]
NAME = "FlangeOnFourEdges"
# The features before the flanges: Sketch1, the rules, Face1, Sketch2's
# plane and Sketch2; the four flanges after them.
BEFORE = 5
SAME = 1e-6  # mm3


def wall_name(boundary):
    """The face name of the wall along a stored boundary."""
    panel, curve = boundary["panel"], boundary["curve"]
    key = f"{curve['sketch']}:sheet_curve({curve['segment']})"
    return f"{panel['feature']}:sheet_side{panel['slot']}({key})"


def body_volume(case, answer):
    """The volume of BODY in a `bodies` query's answer with properties."""
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    check(isinstance(bodies, list), f"{case}: the bodies query answered {answer}")
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: {len(found)} bodies {BODY} in {[b.get('uid') for b in bodies]}")
    check(found[0].get("kind") == "solid", f"{case}: {BODY} is {found[0].get('kind')}, not a solid")
    return float(found[0]["volume"])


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
    singles = [feature(stored, name) for name in SINGLES]
    names = [f.get("name") for f in stored["features"]]
    check(names[BEFORE:BEFORE + 4] == SINGLES,
          f"the design's features from the {BEFORE + 1}th are {names[BEFORE:BEFORE + 4]}")
    for single in singles:
        check(single.get("type") == "sheet_flange" and single.get("body") == BODY,
              f"{single['name']} is a {single.get('type')} on {single.get('body')}")
        check(not single.get("boundaries"), f"{single['name']} has several edges")
        check(abs(value(stored, single["angle"]) - math.pi / 2.0) <= 1e-12,
              f"{single['name']}'s angle is {single['angle']}")
        check(single["length"].get("mode") == "inner"
              and abs(value(stored, single["length"]["value"]) - 22.0) <= 1e-12,
              f"{single['name']}'s length is {single['length']}")
        check(single.get("position") == "bend_line", f"{single['name']} is {single.get('position')}")
    boundaries = [single["boundary"] for single in singles]

    # 1. The picks: the edges along the four walls on the sheet's front or
    # back, before the flanges. Face1 is not expected "ok": the design as
    # saved holds a warning on it (a region of Sketch1 found again after a
    # change), which the flanges do not depend on.
    _, edges = run(options.cli, work, "edges", design,
                   [{"cmd": "set_marker", "position": BEFORE}],
                   query={"query": "edges", "body": BODY, "geometry": True})
    edges = edges.get("edges", edges) if isinstance(edges, dict) else edges
    check(isinstance(edges, list), f"the edges query answered {edges}")
    steps = [{"cmd": "set_marker", "position": BEFORE}]
    picked = 0
    for boundary in boundaries:
        wall = wall_name(boundary)
        along = [e for e in edges if isinstance(e.get("name"), str) and wall in e["name"]
                 and (":sheet_front(" in e["name"] or ":sheet_back(" in e["name"])]
        surfaces = {kind for kind in ("sheet_front", "sheet_back")
                    for e in along if f":{kind}(" in e["name"]}
        check(len(surfaces) == 2,
              f"the wall {wall} has edges on {sorted(surfaces)} of the sheet's surfaces, not on both: "
              f"{[e['name'] for e in along]}")
        for edge in along:
            middle = [(edge["start"][i] + edge["end"][i]) / 2.0 for i in range(3)]
            caps = sorted(set(part.split("(", 1)[1].split(")", 1)[0]
                              for part in edge["name"].split("|") if ":sheet_front(" in part
                              or ":sheet_back(" in part))
            print(f"note the edge of {wall} on the cap named after panel {', '.join(caps)}")
            for at in (middle, None):
                asked = {"query": "sheet_reference", "body": BODY, "edge": edge["name"]}
                if at is not None:
                    asked["at"] = at
                steps.append({"expect": {"query": asked, "result": {
                    "straight": True,
                    "boundary": {"panel": boundary["panel"], "curve": boundary["curve"]}}}})
            picked += 1
    run(options.cli, work, "picks", design, steps)
    print(f"ok   the {picked} edges along the four walls are their straight boundaries, the point "
          f"picked or not")

    # 2. The four single flanges.
    _, answer = run(options.cli, work, "singles", design,
                    [{"cmd": "set_marker", "position": BEFORE + 4}]
                    + [{"expect": {"feature": name, "status": "ok", "body": BODY}} for name in SINGLES],
                    query=BODIES)
    four = body_volume("singles", answer)
    print(f"ok   SheetFlange1 to SheetFlange4 build: {four:.9f} mm3")

    # 3. One Flange on the four edges in their place.
    definition = {"type": "sheet_flange", "body": BODY, "boundary": boundaries[0],
                  "boundaries": boundaries[1:], "angle": math.pi / 2.0,
                  "length": {"mode": "inner", "value": 22.0}, "position": "bend_line"}
    steps = [{"cmd": "set_marker", "position": BEFORE + 4}]
    steps += [{"cmd": "delete_feature", "uid": single["uid"]} for single in reversed(singles)]
    steps += [{"cmd": "set_marker", "position": BEFORE},
              {"preview": {"cmd": "add_feature", "def": definition}},
              {"cmd": "add_feature", "def": definition, "name": NAME},
              {"expect": {"feature": NAME, "status": "ok", "body": BODY}}]
    saved = os.path.join(work, "one-flange.mitcad")
    _, answer = run(options.cli, work, "one", design, steps, query=BODIES, save=saved)
    one = body_volume("one", answer)
    check(abs(one - four) <= SAME,
          f"one Flange on the four edges: {one:.9f} mm3, the four single flanges {four:.9f} mm3 "
          f"({one - four:+.3e})")
    print(f"ok   one Flange on the four edges builds: {one:.9f} mm3, as the four single flanges")

    # 4. The sheet unfolds with the new flange's four bends.
    uid = next((f["uid"] for f in load(saved)["features"] if f.get("name") == NAME), None)
    check(uid is not None, f"no {NAME} in the saved design")
    _, pattern = run(options.cli, work, "unfolded", saved,
                     [{"expect": {"feature": NAME, "status": "ok", "body": BODY}},
                      {"cmd": "set_flat_pattern", "body": BODY}],
                     query={"query": "flat_pattern", "body": BODY})
    check(pattern.get("status") == "valid",
          f"the Flat Pattern is {pattern.get('status')}: {pattern.get('diagnostics')}")
    bends = [b for b in pattern.get("bends", []) if b.get("bend", {}).get("feature") == uid]
    check(len(bends) == 4, f"the Flat Pattern holds {len(bends)} bends of {NAME}, not 4")
    print(f"ok   the sheet unfolds with the four bends of {NAME}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

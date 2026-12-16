# SPDX-License-Identifier: MIT
"""An Extrude Join in a flange wall's plane keeps the body sheet metal, on
the reported design of MitCad Cloud report #1965 (mitcad#5114; never
committed), built by the real kernel.

The design is the reporter's in `cloud-1965/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. Its marker stands after Extrude1: Face1 (132 x
210, 2 mm), SheetContourFlange1 on the 132 mm edge (a 60 mm wall at 30
degrees), SheetFlange1 on part of the 210 mm edge (90 degrees, inner length
30, its own round relief) and Extrude1, which joins the region between
SheetFlange1's wall end and SheetContourFlange1's outside surface to the
wall, by the thickness into it. The report: a Flange on the free part of
the 210 mm edge beside SheetFlange1 was refused, the body being no longer
sheet metal after Extrude1.

The checks, by mitcad-cli run on the design:

- Extrude1 builds and keeps Body1 sheet metal (its sheet valid), with no
  remark;
- the report's Flange (90 degrees, inner length 10, at the edge) on the
  free part of the 210 mm edge, named by a point of Face1's chart (its
  sketch's coordinates) on that part, builds on the sheet's body;
- the Flat Pattern of the whole part is valid and holds the new Flange's
  bend.

Skipped when the folder or the design is not there.

  python3 sheet-extrude-join-wall-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1965"
DESIGN = "6de36c30"  # the reported design
ARCHIVE = "5526c87c"  # the report's archive that holds it
SKIP = "sheet extrude join wall reported: skipped"
NAME = "FreeStretchFlange"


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
    face = feature(stored, "Face1")
    flange = feature(stored, "SheetFlange1")
    join = feature(stored, "Extrude1")
    check(join.get("type") == "extrude" and join.get("operation") == "join",
          f"Extrude1 is a {join.get('type')} ({join.get('operation')}), not a Join")
    check(flange.get("type") == "sheet_flange", f"SheetFlange1 is a {flange.get('type')}")
    body = flange["body"]
    boundary = flange["boundary"]
    check(boundary.get("panel", {}).get("feature") == face["uid"],
          f"SheetFlange1 is on {boundary.get('panel')}, not on Face1 ({face['uid']})")
    curve = boundary.get("curve", {})
    check(curve.get("type") == "sketch", f"SheetFlange1's edge is {curve}")

    # The 210 mm edge in Face1's chart (its sketch's coordinates) and the
    # stretch SheetFlange1's wall covers on it: its profile's bend line, in
    # the plane's coordinates along the edge, read from the wall's outline
    # as Sketch17 projects it (along the edge from -71 to -0.536).
    sketch = next((f for f in stored["features"] if f.get("uid") == curve["sketch"]), None)
    check(sketch is not None, f"the design has no sketch {curve['sketch']}")
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    line = entities.get(curve["segment"].split("[", 1)[0])
    check(line is not None and line.get("type") == "line",
          f"the edge {curve['segment']} is no line of {sketch.get('name')}")
    start = entities[line["start"]]["at"]
    end = entities[line["end"]]["at"]
    length = math.dist(start, end)
    check(abs(length - 210.0) <= 1e-6, f"the edge is {length} mm long, not 210")
    check(abs(value(stored, "Thickness") - 2.0) <= 1e-9, "the sheet is not 2 mm thick")
    # Two thirds of the way from the edge's end at the contour flange (the
    # end nearer SheetFlange1's wall, which covers its first 71 mm): on
    # the free part, clear of the wall's relief.
    corner, far = (end, start) if abs(end[1]) < abs(start[1]) else (start, end)
    at = [corner[i] + (far[i] - corner[i]) * 2.0 / 3.0 for i in range(2)]
    definition = {"type": "sheet_flange", "body": body,
                  "boundary": {"panel": boundary["panel"], "curve": curve, "at": at},
                  "angle": math.pi / 2.0, "length": {"mode": "inner", "value": 10},
                  "position": "edge"}

    steps = [{"expect": {"feature": "Extrude1", "status": "ok", "body": body}},
             {"expect": {"query": {"query": "sheet_state", "body": body},
                         "result": {"status": "valid"}}},
             {"preview": {"cmd": "add_feature", "def": definition}},
             {"cmd": "add_feature", "def": definition, "name": NAME},
             {"expect": {"feature": NAME, "status": "ok", "body": body}},
             {"expect": {"query": {"query": "sheet_state", "body": body},
                         "result": {"status": "valid"}}},
             {"cmd": "set_flat_pattern", "body": body}]
    saved = os.path.join(work, "flanged.mitcad")
    _, answers = run(options.cli, work, "flange", design, steps,
                     query=[{"query": "feature", "uid": join["uid"]},
                            {"query": "flat_pattern", "body": body}],
                     save=saved)
    remarks = answers[0].get("remarks") or []
    check(not remarks, f"Extrude1 has the remarks {remarks}")
    uid = next((f["uid"] for f in load(saved)["features"] if f.get("name") == NAME), None)
    check(uid is not None, f"the Flange {NAME} was not saved")
    pattern = answers[1]
    check(pattern.get("status") == "valid",
          f"the Flat Pattern is {pattern.get('status')}: {pattern.get('diagnostics')}")
    bends = [b for b in pattern.get("bends", []) if b.get("bend", {}).get("feature") == uid]
    check(bends, f"the Flat Pattern has no bend of the new Flange {uid}")
    print("ok   Extrude1 keeps Body1 sheet metal without a remark; the Flange on the free part of "
          "the edge builds; the Flat Pattern is valid with its bend")
    return 0


if __name__ == "__main__":
    sys.exit(main())

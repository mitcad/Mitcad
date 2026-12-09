# SPDX-License-Identifier: MIT
"""A Flange on the free stretch beside a partial contour flange, on the
reported design of MitCad Cloud report #1363 (mitcad#3748, after
mitcad#3726; never committed), built by the real kernel.

The design is the reporter's in `cloud-1363/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it
(mitcad#3774), copied into the work folder. It has SheetContourFlange1 on
an edge of SheetFace1 with offsets (35 mm at its start and 25 mm at its
end), which leaves the edge as two free stretches, one on each side of the
contour flange. The report: Flange on Edge, Angle
90 degrees, Length 10 mm, Position Inside, Width Whole Edge, on the free
stretch beside the contour flange, was refused as ambiguous.

The Flange's edge is the contour flange's boundary with a point of
SheetFace1's chart (its sketch's coordinates) in the middle of each
stretch's first half (`at`, as a pick in the view writes it). The checks,
by mitcad-cli run on the design:

- the Flange on the stretch at the edge's start builds, in preview and on
  OK, and so does one on the stretch at its end, both on the sheet's body;
- the Flat Pattern is valid and holds both Flanges' bends; neither bend is
  longer than its stretch (35 mm, 25 mm), so neither went onto the
  contour flange's part of the edge;
- the design saved and opened again: both Flanges build on their own
  stretches, and the Flat Pattern holds the same bends at the same
  lengths.

Skipped when the folder or the design is not there.

  python3 sheet-flange-beside-contour-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1363"
DESIGN = "3870e082"  # 09 Sheetmetal Oefening.mitcad
ARCHIVE = "4998686b"  # the report's archive that holds it
SKIP = "sheet flange beside contour reported: skipped"

NAMES = ["StretchFlangeStart", "StretchFlangeEnd"]
LONG = 0.01  # mm


def flange(body, boundary, at):
    """The report's Flange: Edge, 90 degrees, Length 10, Inside, the whole
    stretch the point `at` names."""
    edge = dict(boundary)
    edge.pop("range", None)
    edge["at"] = at
    return {"type": "sheet_flange", "body": body, "boundary": edge,
            "angle": math.pi / 2.0, "length": {"mode": "tangent", "value": 10},
            "position": "inside"}


def bend_lengths(case, answer, uids):
    """Each Flange's bend length in a valid Flat Pattern: its centre lines
    added up."""
    check(answer.get("status") == "valid",
          f"{case}: the Flat Pattern is {answer.get('status')}: {answer.get('diagnostics')}")
    lengths = {}
    for bend in answer.get("bends", []):
        uid = bend.get("bend", {}).get("feature")
        if uid in uids:
            lengths[uid] = lengths.get(uid, 0.0) + sum(
                math.dist(line["start"], line["end"]) for line in bend.get("centerlines", []))
    for uid in uids:
        check(lengths.get(uid, 0.0) > 0.0, f"{case}: the Flat Pattern has no bend of {uid}")
    return lengths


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
    contour = feature(stored, "SheetContourFlange1")
    face = feature(stored, "SheetFace1")
    check(contour.get("type") == "sheet_contour_flange",
          f"SheetContourFlange1 is a {contour.get('type')}")
    extent = contour.get("extent") or {}
    check(extent.get("type") == "offsets", f"SheetContourFlange1's extent is {extent}")
    offsets = (value(stored, extent["start"]), value(stored, extent["end"]))
    check(abs(offsets[0] - 35.0) <= 1e-9 and abs(offsets[1] - 25.0) <= 1e-9,
          f"SheetContourFlange1's offsets are {offsets}, not 35 and 25")
    boundary = contour["boundary"]
    check(boundary.get("panel", {}).get("feature") == face["uid"],
          f"SheetContourFlange1 is on {boundary.get('panel')}, not on SheetFace1 ({face['uid']})")
    curve = boundary.get("curve", {})
    check(curve.get("type") == "sketch", f"SheetContourFlange1's edge is {curve}")

    # The edge in SheetFace1's chart, its sketch's coordinates: the line
    # the segment lies on, from its start to its end.
    sketch = next((f for f in stored["features"] if f.get("uid") == curve["sketch"]), None)
    check(sketch is not None, f"the design has no sketch {curve['sketch']}")
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    segment = curve["segment"]
    line = entities.get(segment.split("[", 1)[0])
    check(line is not None and line.get("type") == "line",
          f"the edge {segment} is no line of {sketch.get('name')}")
    start = entities[line["start"]]["at"]
    end = entities[line["end"]]["at"]
    length = math.dist(start, end)
    check(length > offsets[0] + offsets[1], f"the edge is {length} mm long")
    way = [(end[i] - start[i]) / length for i in range(2)]
    # The middle of the first half of each free stretch, whichever end the
    # offsets are measured from: farther than the contour flange's relief
    # from it.
    reach = min(offsets) / 4.0
    points = [[start[i] + reach * way[i] for i in range(2)],
              [end[i] - reach * way[i] for i in range(2)]]
    body = contour["body"]
    definitions = [flange(body, boundary, at) for at in points]

    steps = [{"expect": {"feature": "SheetContourFlange1", "status": "ok"}}]
    for name, definition in zip(NAMES, definitions):
        steps += [{"preview": {"cmd": "add_feature", "def": definition}},
                  {"cmd": "add_feature", "def": definition, "name": name},
                  {"expect": {"feature": name, "status": "ok", "body": body}}]
    steps.append({"cmd": "set_flat_pattern", "body": body})
    saved = os.path.join(work, "flanged.mitcad")
    _, answer = run(options.cli, work, "flanges", design, steps,
                    query={"query": "flat_pattern", "body": body}, save=saved)
    uids = [f["uid"] for f in load(saved)["features"] if f.get("name") in NAMES]
    check(len(uids) == 2, f"{len(uids)} of the Flanges saved, not 2")
    lengths = bend_lengths("flanges", answer, uids)
    stretch = max(offsets)
    for uid in uids:
        check(lengths[uid] <= stretch + LONG,
              f"the bend of {uid} is {lengths[uid]:.3f} mm long, longer than a free stretch "
              f"({stretch:g} mm): it reaches the contour flange's part of the edge")
    check(sum(lengths.values()) <= offsets[0] + offsets[1] + LONG,
          f"the Flanges' bends are {sum(lengths.values()):.3f} mm long together, more than the "
          f"two stretches")
    print("ok   a Flange on each free stretch beside SheetContourFlange1 builds; the Flat Pattern "
          "is valid with their bends of " + ", ".join(f"{lengths[u]:.3f}" for u in uids) + " mm")

    steps = [{"expect": {"feature": name, "status": "ok", "body": body}} for name in NAMES]
    _, answer = run(options.cli, work, "reopened", saved, steps,
                    query={"query": "flat_pattern", "body": body})
    again = bend_lengths("reopened", answer, uids)
    for uid in uids:
        check(abs(again[uid] - lengths[uid]) <= LONG,
              f"reopened: the bend of {uid} is {again[uid]:.3f} mm long, not {lengths[uid]:.3f}")
    print("ok   saved and opened again: each Flange on its own stretch, the same Flat Pattern bends")
    return 0


if __name__ == "__main__":
    sys.exit(main())

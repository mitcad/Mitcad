# SPDX-License-Identifier: MIT
"""A Tear bend relief on the reported design of MitCad Cloud report #1507
(mitcad#4052; never committed), built by the real kernel.

The design is the reporter's in `cloud-1507/` under MITCAD_MITCAD_REPORTED,
found by its content id (or its archive's), copied into the work folder.
Its SheetContourFlange1 is a section of two lines (Sketch2) on the
sheet's edge with Offsets from the Ends (Start Offset d27 = 35 mm, End
Offset d28 = 50 mm) on rules of 3 mm thickness, 1 mm bend radius and a
Round bend relief 1 wide and 2 deep. The report: Relief Width and Relief
Depth of 0 were refused ("None" wished for: a relief that removes no
material), and the offsets were not shown in the view.

mitcad-cli run opens the design (the timeline marker after the contour
flange, so that only it and what comes before are evaluated):

- the preview of its edit reports Start Offset and End Offset along the
  edge and the relief's Width and Depth, no Angle or Length (the
  section's are its sketch's dimensions); with a Tear, no relief sizes;
  Relief Depth starts on the bend's start line, `a` mm inside the edge;
- with its own Tear (`slit`, width and depth 0) it builds; its volume is
  the Round relief's plus the Round's material, `w (d - w/2 + a) + pi w^2
  / 8` times the thickness at each end, less the Tear's, `c (c + a)`
  times the thickness (c = 0.00001 mm), within 0.000001 mm3;
- the Flat Pattern lists two tears, each one cut line `a + c` long;
- Unfold of the contour flange's two bends holding the base and Refold
  give the same body; saved and opened again, the Tear stays;
- Rectangular and Round reliefs of size 0 are refused in words that
  name the shape and Tear.

Skipped when the folder or the design is not there.

  python3 sheet-tear-relief-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import math
import os
import sys

from reported_designs import (along, check, fail, feature, find_design, load, off_line, run,
                              value)

FOLDER = "cloud-1507"
DESIGN = "aafb6dbc"  # the design
ARCHIVE = "b03d517e"  # the report's archive
SKIP = "sheet tear relief reported: skipped"
BODY = "F3.b0"
CLEARANCE = 1e-5  # mm, the Tear's slit (TEAR_CLEARANCE)
AT = 1e-6  # mm, mm3


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def with_relief(d, relief):
    changed = copy.deepcopy(d)
    changed["relief"] = relief
    return changed


TEAR = {"type": "slit", "width": 0, "depth": 0}


def sizes(cli, work, case, design, uid, definition):
    """The contour flange's sizes in the preview of its edit."""
    preview, _ = run(cli, work, case, design, [],
                     preview={"cmd": "edit_feature", "uid": uid, "def": definition})
    check(preview.get("status") == "ok",
          f"{case}: the preview is {preview.get('status')}: {preview.get('error')}")
    found = preview.get("flange_sizes")
    check(isinstance(found, dict), f"{case}: the preview reports no sizes")
    for size in ("angle", "length"):
        check(size not in found, f"{case}: the section's {size} is drawn: {sorted(found)}")
    return found


def volume(answer, case):
    bodies = [b for b in answer if b.get("uid") == BODY]
    check(len(bodies) == 1 and "volume" in bodies[0], f"{case}: no volume of {BODY}: {answer}")
    return float(bodies[0]["volume"])


def find_uid(answer, kind):
    """The uid of the feature of type `kind` in a timeline answer."""
    stack = [answer]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            if item.get("type") == kind and isinstance(item.get("uid"), str):
                return item["uid"]
            stack.extend(item.values())
        elif isinstance(item, list):
            stack.extend(item)
    fail(f"no {kind} in the timeline: {answer}")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    contour = feature(stored, "SheetContourFlange1")
    check(contour.get("type") == "sheet_contour_flange",
          f"SheetContourFlange1 is a {contour.get('type')}")
    uid = contour["uid"]
    names = [f.get("name") for f in stored.get("features", [])]
    marker = {"cmd": "set_marker", "position": names.index("SheetContourFlange1") + 1}
    rules = feature(stored, "SheetRules1")
    thickness = value(stored, rules["thickness"])
    relief = rules["bend_relief"]
    check(relief.get("type") == "round", f"the rules' bend relief is {relief}")
    width = value(stored, relief["width"])
    depth = value(stored, relief["depth"])

    # Its definition as an edit takes it (parameters by name).
    _, answer = run(cli, work, "definition", design,
                    [{"expect": {"feature": uid, "status": "ok"}}],
                    query={"query": "feature", "uid": uid})
    d = answer.get("def")
    check(isinstance(d, dict) and d.get("type") == "sheet_contour_flange",
          f"the feature query gives no contour flange definition: {answer}")
    check(d.get("relief") is None, f"SheetContourFlange1 has a relief of its own: {d.get('relief')}")
    extent = d.get("extent") or {}
    check(extent.get("type") == "offsets", f"SheetContourFlange1's extent is {extent}")
    start_offset = value(stored, extent["start"])
    end_offset = value(stored, extent["end"])
    check(abs(start_offset - 35.0) <= 1e-9 and abs(end_offset - 50.0) <= 1e-9,
          f"the offsets are {start_offset} and {end_offset}")

    # 1. The sizes in the view: the offsets along the edge from its ends
    # and the rules' relief; no Angle or Length.
    found = sizes(cli, work, "sizes-as-saved", design, uid, d)
    for size in ("start", "end", "relief_width", "relief_depth"):
        check(isinstance(found.get(size), dict), f"as saved: {size} is missing: {sorted(found)}")
    edge = found["start"]
    line, way = edge["origin"], edge["direction"]
    end = found["end"]
    check(off_line(end["origin"], line, way) <= AT, "End Offset starts off the edge")
    check(abs(dot(end["direction"], way) + 1.0) <= AT, "End Offset does not run back along the edge")
    first, last = along(edge, start_offset), along(end, end_offset)
    check(dot([last[i] - first[i] for i in range(3)], way) > 0.0,
          "the contour flange's ends are the wrong way round")
    setback = off_line(found["relief_depth"]["origin"], line, way)
    check(0.0 < setback < 10.0, f"the bend starts {setback} mm inside the edge")
    print(f"ok   Start Offset {start_offset:g} and End Offset {end_offset:g} mm along the edge, "
          f"the relief from the bend's start line {setback:.6f} mm inside it; no Angle or Length")
    found = sizes(cli, work, "sizes-tear", design, uid, with_relief(d, TEAR))
    check(isinstance(found.get("start"), dict) and isinstance(found.get("end"), dict),
          f"with a Tear: the offsets are missing: {sorted(found)}")
    check("relief_width" not in found and "relief_depth" not in found,
          f"with a Tear: relief sizes are drawn: {sorted(found)}")
    print("ok   with a Tear: the offsets, no relief sizes")

    # 2. The volume: the Round relief's, plus what the Round takes, less
    # what the Tear takes.
    bodies = {"query": "bodies", "volumes": True}
    _, answer = run(cli, work, "round", design,
                    [marker, {"expect": {"feature": uid, "status": "ok"}}], query=bodies)
    round_volume = volume(answer, "round")
    tear_steps = [
        marker,
        {"cmd": "edit_feature", "uid": uid, "def": with_relief(d, TEAR)},
        {"expect": {"feature": uid, "status": "ok"}},
        {"expect": {"query": {"query": "sheet_state", "body": BODY},
                    "result": {"status": "valid"}}},
    ]
    _, answer = run(cli, work, "tear", design, tear_steps, query=bodies)
    tear_volume = volume(answer, "tear")
    round_area = width * (depth - width / 2.0 + setback) + math.pi * width * width / 8.0
    tear_area = CLEARANCE * (CLEARANCE + setback)
    expected = round_volume + 2.0 * thickness * (round_area - tear_area)
    check(abs(tear_volume - expected) <= AT,
          f"with a Tear the body is {tear_volume:.9f} mm3, not {expected:.9f} (the Round's "
          f"{round_volume:.9f} plus 2 x {thickness:g} x ({round_area:.9f} - {tear_area:.12f}))")
    print(f"ok   a Tear at both ends: {tear_volume:.9f} mm3, the Round's plus its material less "
          f"the clearance's {2.0 * thickness * tear_area:.9f} mm3")

    # 3. The Flat Pattern: two tears, each one cut line.
    _, answer = run(cli, work, "flat", design, tear_steps,
                    query={"query": "flat_pattern", "body": BODY})
    check(answer.get("status") == "valid", f"the Flat Pattern is {answer.get('status')}: "
                                           f"{answer.get('diagnostics')}")
    tears = answer.get("tears")
    check(isinstance(tears, list) and len(tears) == 2, f"the Flat Pattern's tears: {tears}")
    for tear in tears:
        check(abs(tear["length"] - (setback + CLEARANCE)) <= AT,
              f"a tear is {tear['length']} long, not {setback + CLEARANCE}")
    print(f"ok   the Flat Pattern: two tears, each one cut line {setback + CLEARANCE:.6f} long")

    # 4. Unfold of the contour flange's two bends holding the base, and
    # Refold: the same body.
    unfold = {"cmd": "add_feature", "def": {
        "type": "sheet_unfold", "body": BODY, "stationary": {"feature": "F3", "slot": 0},
        "bends": [{"feature": uid, "slot": 0}, {"feature": uid, "slot": 1}]}}
    _, answer = run(cli, work, "unfold", design, tear_steps + [unfold],
                    query={"query": "timeline"})
    unfolded = find_uid(answer, "sheet_unfold")
    steps = tear_steps + [
        {"expect": {"body": BODY, "keep": "tear"}},
        unfold,
        {"expect": {"feature": unfolded, "status": "ok"}},
        {"cmd": "add_feature", "def": {"type": "sheet_refold", "body": BODY, "unfold": unfolded}},
        {"expect": {"body": BODY, "volume_kept": "tear", "tolerance": 1e-10}},
        {"expect": {"query": {"query": "sheet_state", "body": BODY},
                    "result": {"status": "valid", "opened": []}}},
        {"expect": {"query": {"query": "flat_pattern", "body": BODY},
                    "result": {"status": "valid", "tears": [{}, {}]}}},
    ]
    run(cli, work, "refold", design, steps)
    print("ok   Unfold and Refold: the same body, both tears")

    # 5. Saved and opened again: the Tear stays.
    saved = os.path.join(work, "tear.mitcad")
    run(cli, work, "save", design, tear_steps, save=saved)
    _, answer = run(cli, work, "reopened", saved, [{"expect": {"feature": uid, "status": "ok"}}],
                    query={"query": "feature", "uid": uid})
    kept = (answer.get("def") or {}).get("relief") or {}
    check(kept.get("type") == "slit", f"reopened: the relief is {kept}")
    _, answer = run(cli, work, "reopened-volume", saved, [], query=bodies)
    check(abs(volume(answer, "reopened") - tear_volume) <= AT, "reopened: another volume")
    print("ok   saved and opened again: the Tear and its body")

    # 6. Rectangular and Round of size 0: refused in words.
    refused = [marker]
    for shape, words, sized in (
            ("rectangular", "A Rectangular bend relief needs a width and a depth above 0", (0, 0)),
            ("round", "A Round bend relief needs a width and a depth above 0", (0, 0))):
        refused += [
            {"cmd": "edit_feature", "uid": uid, "def": with_relief(
                d, {"type": shape, "width": sized[0], "depth": sized[1]})},
            {"expect": {"feature": uid, "status": "error", "error_contains": words}},
            {"expect": {"feature": uid, "status": "error", "error_contains": "choose Tear"}},
            {"cmd": "undo"},
        ]
    refused.append({"expect": {"feature": uid, "status": "ok"}})
    run(cli, work, "refused", design, refused)
    print("ok   Rectangular and Round of size 0: refused, naming the size and Tear")
    return 0


if __name__ == "__main__":
    sys.exit(main())

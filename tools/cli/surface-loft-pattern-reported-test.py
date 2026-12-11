# SPDX-License-Identifier: MIT
"""The Circular Pattern of a surface loft in the reporter's design of MitCad
Cloud report #1556 (mitcad#4198, after mitcad#4049 and mitcad#4151; never
committed), with the real kernel.

The design is the report's in `cloud-1556/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. All its features are in a component: Sketch1
(F1) and Sketch2 (F2), a half circle of radius 25 mm each, in two planes at
right angles 50 mm from the origin; Extrude1 (F4) and Extrude2 (F5), a
surface extrusion of each (F4.b0, F5.b0); Loft1 (F6), a Surface Loft of the
two half circles, its sections with Chain Selection and its ends
Perpendicular (F6.b0, a surface body); CircularPattern1 (F7), Pattern Type
Features, Objects Loft1, the Z axis, Quantity 4, Total Angle 360 deg,
Compute Adjust. The report (before mitcad#4049): the pattern made no
copies and said nothing.

The checks, each by mitcad-cli run on the design:

- as saved: Loft1 and CircularPattern1 succeed; six bodies, the two
  extrusions, the loft and the pattern's three copies, each copy a surface
  body of the loft's area, the middle of its box the loft's turned 90, 180
  and 270 degrees about Z;
- the saved pattern edited to Identical, then back to Adjust, each in
  preview and on OK, and to Quantity 3: the copies kept, as before (two
  with Quantity 3);
- the pattern deleted and made again, as the reporter did, with Adjust and
  with Identical: the preview lists the three copies as new bodies and OK
  makes them as above.

Skipped when the folder or the design is not there.

  python3 surface-loft-pattern-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, turned

FOLDER = "cloud-1556"
DESIGN = "a572e06b"  # design.mitcad in the report's archive
ARCHIVE = "9dc68615"  # the report's archive
SKIP = "surface loft pattern reported: skipped"

LOFT = "F6"
LOFT_BODY = "F6.b0"
PATTERN = "F7"
NAME = "CircularPattern1"
# The surface extrusions beside the loft, which the pattern leaves alone.
OTHERS = {"F4.b0", "F5.b0"}
COPIES = 4
# Where a copy is: its box's middle within 0.01 mm (the import's geometric
# tolerance) of the loft's turned there; the copies are tens of millimetres
# apart.
PLACE = 0.01
# A copy's area relative to the loft's.
AREA = 1e-5

BODIES = {"query": "bodies", "properties": True}


def pattern(compute, quantity=COPIES):
    """The pattern as its command panel sends it."""
    return {"type": "circular_pattern",
            "objects": {"type": "features", "features": [LOFT]},
            "axis": {"type": "origin", "axis": "z"}, "quantity": quantity,
            "angle": 2.0 * math.pi, "compute": compute, "cell_names": True}


def built(what, bodies):
    """The script's expectations of the patterned design."""
    return [{"comment": what},
            {"expect": {"feature": "Loft1", "status": "ok"}},
            {"expect": {"feature": NAME, "status": "ok"}},
            {"expect": {"bodies": bodies}}]


def body_list(answer):
    return answer.get("bodies", answer) if isinstance(answer, dict) else answer


def middle(body):
    box = body["bbox"]
    return [(box["min"][i] + box["max"][i]) / 2.0 for i in range(3)]


def sheets(case, answer, quantity=COPIES, places=True):
    """The bodies of a `bodies` query with their properties: the
    extrusions, the loft and `quantity - 1` copies of one pattern, each a
    surface body of the loft's area; with `places`, the copies' middles the
    loft's turned by every step of the full turn. Returns the copies'
    pattern uid."""
    bodies = {b.get("uid"): b for b in body_list(answer)}
    check(OTHERS <= set(bodies) and LOFT_BODY in bodies,
          f"{case}: the bodies are {sorted(bodies)}, without {sorted(OTHERS | {LOFT_BODY})}")
    copies = {uid: b for uid, b in bodies.items() if uid not in OTHERS and uid != LOFT_BODY}
    check(len(copies) == quantity - 1,
          f"{case}: {len(copies)} copies of Loft1 ({sorted(copies)}), not {quantity - 1}")
    owners = {uid.split(".")[0] for uid in copies}
    check(len(owners) == 1, f"{case}: the copies come from {sorted(owners)}, not one pattern")
    loft = bodies[LOFT_BODY]
    check(loft.get("kind") == "sheet", f"{case}: Loft1's body is {loft.get('kind')}, not a surface")
    area = float(loft["area"])
    check(area > 100.0, f"{case}: Loft1's area is {area} mm2")
    for uid, body in sorted(copies.items()):
        check(body.get("kind") == "sheet", f"{case}: the copy {uid} is {body.get('kind')}, not a surface")
        check(abs(float(body["area"]) - area) <= AREA * area,
              f"{case}: the copy {uid}'s area is {body['area']}, the loft's {area}")
    for uid in OTHERS:
        check(bodies[uid].get("kind") == "sheet", f"{case}: {uid} is {bodies[uid].get('kind')}, not a surface")
    if places:
        centre = middle(loft)
        wanted = [turned(centre, [0.0, 0.0, 1.0], 2.0 * math.pi * k / quantity) for k in range(1, quantity)]
        for uid, body in sorted(copies.items()):
            at = middle(body)
            near = [w for w in wanted if math.dist(w, at) <= PLACE]
            check(near, f"{case}: the copy {uid} is at {at}, at none of {wanted} (Loft1 at {centre})")
            wanted.remove(near[0])
    return owners.pop()


def previewed(case, answer, known, copies=None):
    """A preview's answer: ok, the bodies `known` and three copies of the
    loft: the bodies `copies` (an edited pattern's own), or without them
    three bodies besides `known`, new ones (a pattern added)."""
    check(answer.get("status") == "ok", f"{case}: the preview's status is {answer.get('status')}: "
                                        f"{answer.get('error')}")
    bodies = {b["uid"]: b for b in answer.get("bodies", [])}
    check(set(known) <= set(bodies), f"{case}: the preview's bodies are {sorted(bodies)}")
    made = {uid: b for uid, b in bodies.items() if uid not in known}
    if copies is None:
        check(len(made) == COPIES - 1 and all(b.get("changed") for b in made.values()),
              f"{case}: the preview makes {sorted(made)}, not {COPIES - 1} new bodies")
    else:
        check(sorted(made) == sorted(copies),
              f"{case}: the preview's copies are {sorted(made)}, not {sorted(copies)}")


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
    check(names == ["Sketch1", "Sketch2", "Extrude1", "Extrude2", "Loft1", NAME],
          f"the design's features are {names}")
    loft = feature(stored, "Loft1")
    check(loft.get("uid") == LOFT and loft.get("surface") is True, f"Loft1 is {loft}")
    saved_pattern = feature(stored, NAME)
    check(saved_pattern.get("uid") == PATTERN
          and saved_pattern.get("objects") == {"type": "features", "features": [LOFT]},
          f"{NAME} is {saved_pattern}")

    # As saved: the reporter's pattern, Adjust by default.
    _, answer = run(options.cli, work, "saved", design, built("As saved", 6), query=BODIES)
    uid = sheets("as saved", answer)
    check(uid == PATTERN, f"as saved: the copies are {uid}'s, not {PATTERN}'s")
    loft_body = next(b for b in body_list(answer) if b.get("uid") == LOFT_BODY)
    print(f"ok   as saved: Loft1 a surface of {loft_body['area']:.3f} mm2 at {middle(loft_body)}, "
          f"{NAME} three surface copies turned about Z")

    # The saved pattern edited: Identical, then Adjust again, each in
    # preview and on OK; then Quantity 3.
    before = sorted(OTHERS | {LOFT_BODY})
    own = [f"{PATTERN}.b{n}" for n in range(COPIES - 1)]
    identical = os.path.join(work, "identical.mitcad")
    edit = {"cmd": "edit_feature", "uid": PATTERN, "def": pattern("identical")}
    back = {"cmd": "edit_feature", "uid": PATTERN, "def": pattern("adjust")}
    preview, answer = run(options.cli, work, "edited-identical", design,
                          [{"preview": edit}, edit] + built("Identical on OK", 6),
                          preview=back, query=BODIES, save=identical)
    check(sheets("edited to Identical", answer) == PATTERN, "edited to Identical: other copies")
    previewed("Adjust previewed after Identical", preview, before, own)
    preview, answer = run(options.cli, work, "edited-adjust", identical,
                          [{"preview": back}, back] + built("Adjust on OK", 6),
                          preview=edit, query=BODIES)
    check(sheets("edited back to Adjust", answer) == PATTERN, "edited back to Adjust: other copies")
    previewed("Identical previewed after Adjust", preview, before, own)
    three = {"cmd": "edit_feature", "uid": PATTERN, "def": pattern("adjust", 3)}
    _, answer = run(options.cli, work, "edited-quantity", design,
                    [{"preview": three}, three] + built("Quantity 3 on OK", 5), query=BODIES)
    sheets("Quantity 3", answer, quantity=3, places=False)
    print(f"ok   {NAME} edited to Identical, back to Adjust and to Quantity 3: its copies kept, "
          "in preview and on OK")

    # Made again, as the reporter did: deleted, then added with each
    # Compute option.
    delete = {"cmd": "delete_feature", "uid": PATTERN}
    for compute in ("adjust", "identical"):
        add = {"cmd": "add_feature", "def": pattern(compute)}
        preview, _ = run(options.cli, work, f"anew-{compute}-preview", design, [delete], preview=add)
        previewed(f"made again with {compute}, previewed", preview, before)
        _, answer = run(options.cli, work, f"anew-{compute}", design,
                        [delete, {"preview": add}, dict(add, name=NAME)]
                        + built(f"Made again with {compute} on OK", 6),
                        query=BODIES)
        uid = sheets(f"made again with {compute}", answer)
        print(f"ok   made again with {compute.capitalize()}: the preview shows three new bodies, "
              f"OK makes three surface copies ({uid})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

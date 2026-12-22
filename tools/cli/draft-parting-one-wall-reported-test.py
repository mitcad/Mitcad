# SPDX-License-Identifier: MIT
"""A Parting Line draft of one curved wall whose neighbour across the
parting line falls away from it on the same side (mitcad#5808) on the
reporter's design of MitCad Cloud report #2253 (never committed), with the
real kernel.

The design lies in `cloud-2253/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 4b47eb79, SHA-256 4b47eb7934cab03d...), the
design in it by its own content id (1141dfcd, SHA-256 1141dfcdc51b46cc...),
copied into the work folder. Body1 (F2.b0) has a raised block joined on
(Extrude3, F35, from a sketch on XY up to a plane tilted 20 degrees about a
line along X; Combine2) whose top, the tilted cap, meets the block's short
curved end wall (a cylinder of radius 50 about a line along Z, from the
sketch's arc) along a curved rim. Draft1 and Draft2 draft the block's
straight side next to it. Along the rim both the cap (towards the inside)
and the wall (towards the base) run down from the rim.

The reporter wanted the wall alone drafted 15 degrees from the rim with the
XY plane as the pull direction. The checks, each by mitcad-cli run on the
design, a Draft added after Draft2 as the panel writes it (Parting Line,
One Side, Tangent Chain off, `pull` "xy"):

- the rim, the cap and the wall are found by their geometry: the one edge
  between the radius-50 cylinder and a planar face tilted 20 degrees;
- without faces the draft cannot tell which face to draft: the default
  side, Other Side and Flip Pull Direction are each refused in words that
  point to Faces;
- with the wall as its faces the preview and the draft build (status ok),
  Body1 stays one valid body that grows (the wall leans out going down),
  as the preview showed; the rim stays where it was, the cap keeps its
  plane and its box, and the wall's normal at both ends of the rim makes
  15 degrees with the XY plane (a construction axis normal to the drafted
  wall at each end);
- Flip Pull Direction with the wall given builds a valid body that shrinks
  (the wall leans in going down; mitcad#5871, refused by the trim before);
- the design saved keeps the faces, the edge and the pull direction as
  written; reopened and recomputed it gives the same body, and an edit of
  the angle to 10 degrees builds with the same face and direction.

Skipped when the folder or the design is not there.

  python3 draft-parting-one-wall-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2253"
ARCHIVE = "4b47eb79"  # the report's archive
DESIGN = "1141dfcd"  # the design in it
SKIP = "draft parting one wall reported: skipped"

BODY = "F2.b0"  # Body1
NEW = "F90"  # the draft added after the design's features
POINT = "F91"  # a construction point at an end of the rim
AXIS = "F92"  # the axis normal to the drafted wall there
ANGLE = "15 deg"
WALL_RADIUS = 50.0
WALL_CENTRE = (0.0, -25.0)
TILT = math.radians(20.0)
CLOSE = 1e-4  # mm and unit-vector parts: the geometry found
STAYS = 1e-6  # mm: the rim and the cap after the draft
ANGLE_OFF = 2e-3  # the sine of the wall's angle at the rim


def items_of(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def edge_faces(name):
    """The two faces of an edge's name "E{a|b}", split at its '|' outside
    brackets; None when the name does not tell them."""
    close = name.rfind("}")
    if not name.startswith("E{") or close < 2:
        return None
    faces, depth, start = [], 0, 2
    for i in range(2, close):
        c = name[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "|" and depth == 0:
            faces.append(name[start:i])
            start = i + 1
    faces.append(name[start:close])
    return faces if len(faces) == 2 else None


def is_wall(face):
    if face.get("surface") != "cylinder" or abs(face.get("radius", 0.0) - WALL_RADIUS) > CLOSE:
        return False
    axis = face.get("axis") or [0, 0, 0]
    origin = face.get("origin") or [1e9, 1e9, 0]
    return (abs(abs(axis[2]) - 1.0) < CLOSE and abs(origin[0] - WALL_CENTRE[0]) < CLOSE
            and abs(origin[1] - WALL_CENTRE[1]) < CLOSE)


def is_cap(face):
    if face.get("surface") != "plane":
        return False
    n = face.get("normal") or [0, 0, 0]
    return abs(n[0]) < CLOSE and abs(abs(n[1]) - math.sin(TILT)) < CLOSE and abs(n[2] - math.cos(TILT)) < CLOSE


def geometry_queries(drafted=False):
    """The body's faces and edges with geometry: before the draft only the
    edges between a cylinder and a plane (the rim among them); after it
    every edge, the drafted wall being a free-form face then."""
    edges = {"query": "edges", "body": BODY, "geometry": True}
    if not drafted:
        edges["between"] = ["cylinder", "plane"]
    return [{"query": "faces", "body": BODY, "geometry": True}, edges]


def find_rim(faces, edges):
    """(the rim's edge item, the wall's face item, the cap's face item)."""
    walls = [f for f in faces if is_wall(f)]
    caps = [f for f in faces if is_cap(f)]
    check(walls, f"no cylinder of radius {WALL_RADIUS:g} about a line along Z through {WALL_CENTRE}")
    check(caps, "no planar face tilted 20 degrees about a line along X")
    found = []
    for e in edges:
        sides = edge_faces(e.get("name") or "")
        if sides is None:
            continue
        for wall in walls:
            for cap in caps:
                if (sides[0] in wall["names"] and sides[1] in cap["names"]) or \
                        (sides[1] in wall["names"] and sides[0] in cap["names"]):
                    found.append((e, wall, cap))
    check(len(found) == 1, f"{len(found)} edges between the curved wall and the tilted cap, not 1: "
                           f"{[f[0].get('name') for f in found]}")
    return found[0]


def draft_def(edge, faces=None, other_side=False, flip=False, angle=ANGLE):
    """The definition the Draft panel writes for it."""
    d = {"type": "draft", "body": BODY, "parting_edges": [edge], "pull": "xy", "angle": angle,
         "tangent_chain": False}
    if faces:
        d["faces"] = faces
    if other_side:
        d["other_side"] = True
    if flip:
        d["flip"] = True
    return d


def body_volume(case, answer):
    bodies = items_of(answer, "bodies")
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: the bodies are {bodies}")
    return found[0]["volume"]


def check_valid(case, answer):
    check(isinstance(answer, dict), f"{case}: the check answered {str(answer)[:400]}")
    found = answer.get("bodies", [])
    check(len(found) == 1 and found[0].get("valid") is True,
          f"{case}: Body1 is not valid: {found} {str(answer.get('findings'))[:600]}")


def same_point(a, b, tolerance):
    return math.dist(a, b) <= tolerance


def wall_normal_z(cli, work, design, case, steps, wall, point):
    """|z| of the drafted wall's normal at the point (the axis normal to the
    face there)."""
    more = steps + [
        {"cmd": "add_feature", "uid": POINT, "def": {"type": "construction_point",
                                                     "definition": {"type": "fixed", "point": point}}},
        {"cmd": "add_feature", "uid": AXIS, "def": {"type": "construction_axis", "definition": {
            "type": "normal_to_face_at_point", "face": {"body": BODY, "face": wall}, "point": POINT}}}]
    _, answer = run(cli, work, case, design, more, query={"query": "datum", "uid": AXIS})
    check(isinstance(answer, dict) and answer.get("direction"), f"{case}: the axis is {str(answer)[:400]}")
    d = answer["direction"]
    return abs(d[2]) / math.sqrt(sum(x * x for x in d))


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
    kinds = {f.get("uid"): f.get("type") for f in stored.get("features", [])}
    check(kinds.get("F35") == "extrude" and kinds.get("F39") == "draft" and kinds.get("F40") == "draft",
          f"the design's features are {kinds}")
    for uid in (NEW, POINT, AXIS):
        check(uid not in kinds, f"the design already has a feature {uid}")

    _, answers = run(cli, work, "before", design, [],
                     query=[{"query": "bodies", "volumes": True}] + geometry_queries())
    before = body_volume("before", answers[0])
    faces_before = items_of(answers[1], "faces")
    rim, wall_face, cap_face = find_rim(faces_before, items_of(answers[2], "edges"))
    edge = rim["name"]
    wall = wall_face["names"][0]
    cap = cap_face["names"][0]
    print(f"ok   the rim between the curved wall and the tilted cap found; Body1 {before:.4f} mm3")

    # Without faces: refused in words that point to Faces.
    for case, other_side, flip in (("auto", False, False), ("auto-other-side", True, False),
                                   ("auto-flip", False, True)):
        steps = [{"cmd": "add_feature", "uid": NEW, "def": draft_def(edge, other_side=other_side, flip=flip)}]
        _, answer = run(cli, work, case, design, steps, query={"query": "feature", "uid": NEW})
        check(isinstance(answer, dict), f"{case}: the feature query answered {str(answer)[:400]}")
        error = answer.get("error") or ""
        check(answer.get("status") == "error", f"{case}: the draft is {answer.get('status')}: {answer}")
        check("both faces" in error and "face to draft in" in error,
              f"{case}: the refusal does not point to Faces: {error}")
        print(f"ok   {case}: refused, pointing to Faces")

    # The wall given: preview and OK agree.
    wall_def = draft_def(edge, faces=[wall])
    preview, _ = run(cli, work, "wall-preview", design, [], preview={"cmd": "add_feature", "def": wall_def})
    check(isinstance(preview, dict) and preview.get("status") == "ok", f"wall: the preview is {str(preview)[:600]}")
    steps = [{"cmd": "add_feature", "uid": NEW, "def": wall_def}]
    saved = os.path.join(work, "drafted.mitcad")
    _, answers = run(cli, work, "wall", design, steps,
                     query=[{"query": "feature", "uid": NEW},
                            {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                            {"query": "bodies", "volumes": True}] + geometry_queries(drafted=True),
                     save=saved)
    feature = answers[0]
    check(feature.get("status") == "ok", f"wall: the draft did not build ({feature.get('status')}): "
                                         f"{feature.get('error')}")
    check_valid("wall", answers[1])
    after = body_volume("wall", answers[2])
    check(after - before > 1.0, f"wall: Body1 changed by {after - before:.4f} mm3, not grown")
    shown = [b for b in items_of(preview, "bodies") if isinstance(b, dict) and b.get("uid") == BODY]
    if shown and "volume" in shown[0]:
        check(abs(shown[0]["volume"] - after) <= 1e-6 * after,
              f"wall: the preview showed {shown[0]['volume']} mm3, OK made {after} mm3")
    print(f"ok   wall: builds, one valid body, {after - before:+.4f} mm3, as the preview showed")

    faces_after = items_of(answers[3], "faces")
    edges_after = items_of(answers[4], "edges")
    rims = [e for e in edges_after if e.get("name") == edge]
    check(len(rims) == 1, f"wall: {len(rims)} rims after the draft")
    ends_before = sorted([rim["start"], rim["end"]])
    ends_after = sorted([rims[0]["start"], rims[0]["end"]])
    check(all(same_point(a, b, STAYS) for a, b in zip(ends_before, ends_after)),
          f"wall: the rim moved from {ends_before} to {ends_after}")
    caps = [f for f in faces_after if cap in f.get("names", [])]
    check(len(caps) == 1 and caps[0].get("surface") == "plane", f"wall: the cap is {caps}")
    check(same_point(caps[0]["normal"], cap_face["normal"], STAYS)
          and same_point(caps[0]["origin"], cap_face["origin"], STAYS),
          f"wall: the cap's plane changed: {caps[0]} from {cap_face}")
    box_before, box_after = cap_face.get("bbox") or {}, caps[0].get("bbox") or {}
    check(box_before and box_after and same_point(box_before["min"], box_after["min"], STAYS)
          and same_point(box_before["max"], box_after["max"], STAYS),
          f"wall: the cap's box changed from {box_before} to {box_after}")
    print("ok   wall: the rim stays where it was, the cap is not drafted")
    for k, end in enumerate((rims[0]["start"], rims[0]["end"])):
        z = wall_normal_z(cli, work, design, f"wall-normal-{k}", steps, wall, end)
        check(abs(z - math.sin(math.radians(15.0))) < ANGLE_OFF,
              f"wall: the wall's normal at the rim's end {end} has z {z:.6f}, not sin 15 deg")
    print("ok   wall: 15 degrees from the XY plane's normal at both ends of the rim")

    # Flip Pull Direction: the wall leans in going down.
    flipped = [{"cmd": "add_feature", "uid": NEW, "def": draft_def(edge, faces=[wall], flip=True)}]
    _, answers = run(cli, work, "wall-flip", design, flipped,
                     query=[{"query": "feature", "uid": NEW},
                            {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                            {"query": "bodies", "volumes": True}])
    # The trim refused it while the drafted surface was continued past
    # where its rulings meet (mitcad#5871).
    check(answers[0].get("status") == "ok",
          f"wall-flip: the draft did not build: {answers[0].get('error') or answers[0]}")
    check_valid("wall-flip", answers[1])
    leaning_in = body_volume("wall-flip", answers[2])
    check(before - leaning_in > 1.0, f"wall-flip: Body1 changed by {leaning_in - before:.4f} mm3, not shrunk")
    print(f"ok   wall-flip: builds, one valid body, {leaning_in - before:+.4f} mm3")

    # Saved, reopened, recomputed and edited: the face and the direction kept.
    written = [f for f in load(saved).get("features", []) if f.get("uid") == NEW]
    check(len(written) == 1, f"saved: {len(written)} features {NEW}")
    w = written[0]
    check(w.get("faces") == [wall] and w.get("parting_edges") == [edge] and w.get("pull") == "xy"
          and not w.get("flip") and not w.get("other_side"),
          f"saved: the draft is {w}")
    _, answers = run(cli, work, "reopen", saved, [{"cmd": "recompute", "all": True}],
                     query=[{"query": "feature", "uid": NEW}, {"query": "bodies", "volumes": True}])
    check(answers[0].get("status") == "ok", f"reopen: the draft is {answers[0]}")
    again = body_volume("reopen", answers[1])
    check(abs(again - after) <= 1e-6 * after, f"reopen: Body1 {again} mm3, not {after}")
    edited = draft_def(edge, faces=[wall], angle="10 deg")
    _, answers = run(cli, work, "edit", saved, [{"cmd": "edit_feature", "uid": NEW, "def": edited}],
                     query=[{"query": "feature", "uid": NEW}, {"query": "bodies", "volumes": True}])
    check(answers[0].get("status") == "ok", f"edit: the draft is {answers[0]}")
    ten = body_volume("edit", answers[1])
    check(before < ten < after, f"edit: Body1 {ten} mm3 at 10 degrees, not between {before} and {after}")
    print(f"ok   saved, reopened and edited: the wall and XY kept; 10 degrees {ten - before:+.4f} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())

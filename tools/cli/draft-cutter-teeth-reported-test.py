# SPDX-License-Identifier: MIT
"""The two face drafts of a side milling cutter (mitcad#6375) on the
reporter's design of MitCad Cloud report #2401 (never committed), with the
real kernel.

The design lies in `cloud-2401/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 5fd122c0, SHA-256 5fd122c0b7bd5a2c...), the
design in it by its own content id (b8fa8bb3, SHA-256 b8fa8bb3946882e2...),
copied into the work folder. An imported part: a disc with 24 teeth
(Extrusion5, Extrusion4 and Extrusion3, CircularPattern1), the timeline
marker right after the pattern (position 12), then FaceDraft1 (F17) and
FaceDraft2 (F18), each a stand-in that holds the body the file stores after
that draft.

What the stand-ins hold (read from their faces): FaceDraft1 turns the inner
wall of the teeth, the cylinder of radius 35 between z = 4 (the disc's face)
and the teeth's sides at z = 7, into a cone of 45 degrees about the disc's
face, FaceDraft2 the same wall on the other side (z = -4 to -7). So the
reporter's setting was the file's: Fixed Plane, the disc's face as the
Plane, the wall as Faces, the axis as the Pull Direction, One Side, 45 deg,
Tangent Chain on. It failed with "the draft produced an invalid shape": the
wall's seam ended at a corner of a tooth, which turns round the axis as the
wall leans.

The body the two drafts start from is not the file's: the reporter took the
imported pattern away and made CircularPattern1 (F20) of the three
extrusions alone, so that the two chamfers of a tooth (Chamfer2 and
Chamfer3) are on the first tooth only, in the file on all 24. The other 23
teeth are larger there, and so is the drafted wall.

The checks, by mitcad-cli run on the design:

- the first draft, as the reporter set it, builds one valid body; its cone
  leans and reaches as FaceDraft1's stand-in's, and the planar faces it
  changes that the missing chamfers do not touch are that stand-in's: a
  flank and a slot's floor at each of the 24 teeth, and three more at the
  tooth with the chamfers;
- the second draft after it, on the other side, does the same there: the
  two cones are mirror images;
- the second draft on FaceDraft1's own body, the exact body the file drafts
  next (its wall's seam ends at a tooth's corner too), gives FaceDraft2's
  body: the volume, the area, the cone and every face.

Skipped when the folder or the design is not there.

  python3 draft-cutter-teeth-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2401"
ARCHIVE = "5fd122c0"  # the report's archive
DESIGN = "b8fa8bb3"  # the design in it
SKIP = "draft cutter teeth reported: skipped"

BODY = "F2.b0"  # Body1
MARKER = 12  # after CircularPattern1, before the two stand-ins
STAND_INS = (("F17", 13), ("F18", 14))  # each with the marker right after it
NEW = ("F90", "F91", "F92")  # the drafts added
TEETH = 24
WALL = 35.0  # the inner wall's radius, mm
NEAR = 0.01  # the import's geometric tolerance, mm
# The bodies' volumes agree within the tolerance over the drafted
# walls: a drafted cone's area (about 500 mm2) times NEAR.
VOLUME = 5.0  # mm3


def state(cli, work, design, case, steps, features=()):
    """The body after `steps`: its volume, area, cones and planar faces,
    checked to be one valid body, the features `features` built."""
    queries = [{"query": "bodies", "properties": True},
               {"query": "check_geometry", "bodies": [BODY], "intersections": False},
               {"query": "faces", "body": BODY, "geometry": True}]
    queries += [{"query": "feature", "uid": uid} for uid in features]
    _, answers = run(cli, work, case, design, steps, query=queries)
    bodies, checked, faces = answers[:3]
    for uid, answer in zip(features, answers[3:]):
        check(answer.get("status") == "ok",
              f"{case}: the draft {uid} did not build ({answer.get('status')}): {answer.get('error')}")
    check(isinstance(bodies, list) and len(bodies) == 1 and bodies[0].get("uid") == BODY,
          f"{case}: the bodies are {str(bodies)[:400]}")
    found = checked.get("bodies", [])
    check(len(found) == 1 and found[0].get("valid") is True,
          f"{case}: Body1 is not valid: {found} {str(checked.get('findings'))[:600]}")
    print(f"     {case}: {bodies[0]['volume']:.4f} mm3, {bodies[0]['area']:.4f} mm2, {len(faces)} faces")
    return {"volume": bodies[0]["volume"], "area": bodies[0]["area"], "faces": faces}


def one(faces, what, wanted):
    """The one face for which `wanted` holds."""
    found = [f for f in faces if wanted(f)]
    check(len(found) == 1, f"{len(found)} faces are {what}, not 1")
    return found[0]


def heights(face):
    return face["bbox"]["min"][2], face["bbox"]["max"][2]


def wall(faces, side):
    """The inner wall of the teeth on the side `side` (1 above, -1 below)."""
    return one(faces, f"the teeth's inner wall on side {side}",
               lambda f: f["surface"] == "cylinder" and abs(f["radius"] - WALL) < NEAR
               and side * (heights(f)[0] + heights(f)[1]) > 0)


def disc_face(faces, side):
    """The disc's face at the foot of that wall, z = 4 or -4."""
    return one(faces, f"the disc's face on side {side}",
               lambda f: f["surface"] == "plane" and all(abs(z - 4.0 * side) < NEAR for z in heights(f)))


def cone(faces, side):
    """The drafted wall on that side: the cone whose foot is at z = 4 or -4
    and that reaches the teeth's side (the bore's chamfers lie inside it)."""
    return one(faces, f"the drafted wall on side {side}",
               lambda f: f["surface"] == "cone" and f["bbox"]["max"][0] > WALL
               and side * (heights(f)[0] + heights(f)[1]) > 0)


def same_cone(case, made, stored):
    """The cone's lean and reach (its area only where the teeth are the
    file's: same_faces)."""
    check(abs(abs(made["half_angle"]) - math.pi / 4) < 1e-6, f"{case}: the cone leans by {made['half_angle']}")
    for end in ("min", "max"):
        for i in range(3):
            check(abs(made["bbox"][end][i] - stored["bbox"][end][i]) < NEAR,
                  f"{case}: the cone reaches {made['bbox']}, the file's {stored['bbox']}")


def twin(face, faces):
    """Whether one of `faces` is the face: its surface, area and reach."""
    return any(f["surface"] == face["surface"] and abs(f["area"] - face["area"]) < 1e-3 * face["area"]
               and all(abs(f["bbox"][end][i] - face["bbox"][end][i]) < NEAR
                       for end in ("min", "max") for i in range(3))
               for f in faces)


def changed_as_stored(case, before, after, stored):
    """The planar faces a draft changed that are the file's."""
    changed = [f for f in after if f["surface"] == "plane" and not twin(f, before)]
    same = [f for f in changed if twin(f, stored)]
    print(f"     {case}: {len(same)} of the {len(changed)} planar faces it changed are the file's")
    check(len(same) == 2 * TEETH + 3,
          f"{case}: {len(same)} of the planar faces it changed are the file's, not {2 * TEETH + 3}")


def same_faces(case, made, stored):
    lost = [f for f in stored if not twin(f, made)]
    check(len(made) == len(stored) and not lost,
          f"{case}: {len(made)} faces, the file's {len(stored)}, of which not found: {str(lost)[:600]}")


def same_body(case, made, stored):
    check(abs(made["volume"] - stored["volume"]) < VOLUME,
          f"{case}: the volume is {made['volume']}, the file's {stored['volume']}")
    check(abs(made["area"] - stored["area"]) < 1e-4 * stored["area"],
          f"{case}: the area is {made['area']}, the file's {stored['area']}")
    print(f"ok   {case}: as the file's ({made['volume'] - stored['volume']:+.4f} mm3, "
          f"{made['area'] - stored['area']:+.4f} mm2)")


def draft(uid, face, plane, flip):
    return {"cmd": "add_feature", "uid": uid, "def": {
        "type": "draft", "body": BODY, "faces": [face["names"][0]],
        "plane": {"body": BODY, "face": plane["names"][0]}, "pull": "z", "angle": "45 deg",
        "symmetric": False, "angle2": None, "flip": flip, "tangent_chain": True}}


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
    kinds = {f.get("uid"): f.get("type") for f in stored.get("features", [])}
    check(kinds.get("F20") == "circular_pattern" and all(kinds.get(uid) == "base" for uid, _ in STAND_INS)
          and stored.get("marker") == MARKER, f"the design's features are {kinds}, the marker {stored.get('marker')}")
    check(not set(NEW) & set(kinds), f"the design already has one of the features {NEW}")

    files = [state(options.cli, work, design, uid, [{"cmd": "set_marker", "position": position}])
             for uid, position in STAND_INS]
    before = state(options.cli, work, design, "before", [])

    steps = [draft(NEW[0], wall(before["faces"], 1), disc_face(before["faces"], 1), False)]
    first = state(options.cli, work, design, "first", steps, NEW[:1])
    same_cone("the first draft", cone(first["faces"], 1), cone(files[0]["faces"], 1))
    changed_as_stored("the first draft", before["faces"], first["faces"], files[0]["faces"])

    # The other wall by its names on the drafted body, pulled the other way.
    steps.append(draft(NEW[1], wall(first["faces"], -1), disc_face(first["faces"], -1), True))
    second = state(options.cli, work, design, "second", steps, NEW[:2])
    for side in (1, -1):
        same_cone(f"both drafts, side {side}", cone(second["faces"], side), cone(files[1]["faces"], side))
    areas = [cone(second["faces"], side)["area"] for side in (1, -1)]
    check(abs(areas[0] - areas[1]) < 1e-4 * areas[0], f"both drafts: the cones' areas are {areas}")

    # The second draft on the body the file made it on.
    after_first = STAND_INS[0][1]
    steps = [{"cmd": "set_marker", "position": after_first},
             draft(NEW[2], wall(files[0]["faces"], -1), disc_face(files[0]["faces"], -1), True)]
    own = state(options.cli, work, design, "file", steps, NEW[2:])
    same_cone("the file's second draft", cone(own["faces"], -1), cone(files[1]["faces"], -1))
    same_faces("the file's second draft", own["faces"], files[1]["faces"])
    same_body("the file's second draft", own, files[1])
    return 0


if __name__ == "__main__":
    sys.exit(main())

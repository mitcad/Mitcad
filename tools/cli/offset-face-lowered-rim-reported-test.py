# SPDX-License-Identifier: MIT
"""Offset Face lowering the rim of a patterned shelled cylinder (mitcad#3852,
GitHub mitcad/Mitcad#1342) on the reporter's design (never committed),
with the real kernel.

The design is the reporter's `.mitcad` inside the report's archive in
`github-1342/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's, copied into the work folder. Body1 (F2.b0) is a cylinder of
100 mm diameter, 86 mm high (Extrude1), hollowed 2 mm inside with its top
open (Shell1), with two tapered Emboss features on its side patterned 20
times around (CircularPattern1) and six times up (RectangularPattern1):
hundreds of faces on the side, below a plain band under the top. The rim
is the narrow ring at the top between the outer wall (radius 50) and the
inner wall (radius 48).

The report's case: Offset Face with that rim, Distance -2 mm, Tangent
Chain on (the panel's default, left out of its definition). In 0.83.0 the
preview ran until the 300 s time limit: the offset of the whole body
rebuilt every face of the patterned side. The rim lies between walls along
its normal, so the ring it sweeps is removed instead (offset_faces,
between_walls_along): the same body.

The runs, each timed and the times printed (the stages: opening the design
with the faces query, the preview, the committed feature with Recompute
All):

- the faces of the body as opened (their names, the rim found as the
  planar face facing up at the top, a ring of 615.75 mm2);
- the preview of the Offset Face panel's command (status ok);
- the command committed: Offset Face ok, the body one valid solid
  (`check_geometry`), its volume the design's own less the ring of 2 mm
  (392 pi mm3), the rim at z 84 facing up with its name and its area, every
  face name of the body as opened still there and as many faces; then
  Recompute All, the same;
- Press Pull with Continue set to Offset (its definition with
  `tangent_chain` true): the same body and faces; then Tangent Chain off,
  the same (the rim's edges are sharp, the chain is the rim alone).

Skipped when the folder or the design is not there.

  python3 offset-face-lowered-rim-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import time

from reported_designs import check, find_design, run

FOLDER = "github-1342"
DESIGN = "51a6d292"  # the design in the archive
ARCHIVE = "63293b86"  # the report's archive
SKIP = "offset face lowered rim reported: skipped"

BODY = "F2.b0"
TOP = 86.0
OUTER = 50.0
INNER = 48.0
DISTANCE = -2.0
RING = math.pi * (OUTER * OUTER - INNER * INNER)
REMOVED = RING * -DISTANCE
# Where a plane lies (mm) and relative slack of areas and volumes.
LEVEL = 1e-6
TOLERANCE = 1e-6


def timed(cli, work, case, design, steps, preview=None, query=None):
    start = time.monotonic()
    answers = run(cli, work, case, design, steps, preview=preview, query=query)
    took = time.monotonic() - start
    print(f"time {case}: {took:.1f} s")
    return answers, took


def names_of(faces):
    found = set()
    for face in faces:
        found.update(face.get("names") or [])
    return found


def rim_of(faces, z, case):
    """The planar face facing up at height z: the rim."""
    found = [f for f in faces if f.get("surface") == "plane" and f.get("normal")
             and abs(f["normal"][2] - 1.0) <= 1e-9 and f.get("bbox")
             and abs(f["bbox"]["min"][2] - z) <= LEVEL and abs(f["bbox"]["max"][2] - z) <= LEVEL]
    check(len(found) == 1, f"{case}: {len(found)} planar faces facing up at z {z}, not the rim alone")
    rim = found[0]
    check(abs(rim["area"] - RING) <= TOLERANCE * RING,
          f"{case}: the rim's area is {rim['area']:.6f}, not the ring's {RING:.6f}")
    check(rim.get("names"), f"{case}: the rim has no name")
    return rim


def moved(definition, rim):
    """The script committing `definition`: the feature ok, the body one
    valid solid of the design's volume less the ring, holding the rim's
    name; then Recompute All, the same."""
    expectations = [
        {"expect": {"feature": "F9", "status": "ok"}},
        {"expect": {"body": BODY, "volume_kept": "opened", "added": -REMOVED, "tolerance": TOLERANCE,
                    "has_face": rim}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
    ]
    return ([{"expect": {"body": BODY, "keep": "opened"}},
             {"cmd": "add_feature", "def": definition}] + expectations +
            [{"cmd": "recompute", "all": True}] + expectations)


def check_after(before, after, rim_name, case):
    rim = rim_of(after, TOP + DISTANCE, case)
    check(rim_name in rim["names"], f"{case}: the rim at its new place is {rim['names']}, not {rim_name}")
    check(len(after) == len(before), f"{case}: {len(after)} faces, the body as opened had {len(before)}")
    lost = sorted(names_of(before) - names_of(after))
    check(not lost, f"{case}: {len(lost)} face names of the body are gone, such as {lost[:5]}")
    print(f"ok   {case}: the rim at z {TOP + DISTANCE:g}, {len(after)} faces, every face name kept")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return
    faces = {"query": "faces", "body": BODY, "geometry": True}

    (_, before), opened = timed(args.cli, args.work, "opened", design, [], query=faces)
    check(isinstance(before, list) and before, f"the faces query answered {str(before)[:400]}")
    rim = rim_of(before, TOP, "opened")
    rim_name = rim["names"][0]
    print(f"ok   opened: {len(before)} faces, the rim {rim_name} at z {TOP:g}")

    # The Offset Face panel's command: Tangent Chain on is its default,
    # which it leaves out.
    offset = {"type": "offset_face", "body": BODY, "faces": [rim_name], "distance": DISTANCE}
    (previewed, _), took = timed(args.cli, args.work, "preview", design, [],
                                 preview={"cmd": "add_feature", "def": offset})
    check(isinstance(previewed, dict) and previewed.get("status") == "ok",
          f"the preview answered {str(previewed)[:600]}")
    print(f"ok   preview: ok, about {max(0.0, took - opened):.1f} s more than opening the design")

    (_, after), _ = timed(args.cli, args.work, "offset-face", design, moved(offset, rim_name), query=faces)
    check_after(before, after, rim_name, "Offset Face")

    # Press Pull with Continue set to Offset: an offset_face with Tangent
    # Chain given; then Tangent Chain off.
    pressed = dict(offset, tangent_chain=True)
    unchained = dict(offset, tangent_chain=False)
    steps = moved(pressed, rim_name) + [{"cmd": "edit_feature", "uid": "F9", "def": unchained}] + \
        moved(unchained, rim_name)[2:]
    (_, after), _ = timed(args.cli, args.work, "press-pull", design, steps, query=faces)
    check_after(before, after, rim_name, "Press Pull and Tangent Chain off")
    print("ok   the reported rim lowered 2 mm by Offset Face and Press Pull, preview, commit and recompute")


if __name__ == "__main__":
    main()

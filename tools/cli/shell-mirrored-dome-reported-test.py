# SPDX-License-Identifier: MIT
"""Shell of a reporter's mirrored, rounded dome (mitcad#7287, MitCad Cloud
report #2563; the design is never committed), with the real kernel.

The design is the reporter's `.mitcad` inside the report's archive in
`cloud-2563/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's. Body1 (F2.b0): half a dome about z (a sphere of radius 64 on
a cone of 5 degrees, its bottom in z = 0), cut down on one side to a step
that leans by 5 degrees along a wall that leans by 10, the corner between
them rounded 20 mm, the rim between the sphere and the cone 20 mm and the
edge along the wall 5 mm, then mirrored across y = 0 and joined.

The report: the design had a ninth feature, a Shell, which ran into the
geometry kernel's time limit of 300 s when the design was opened and at each
recompute. The reporter deleted it, picked the bottom again and switched
Shell Type from Sharp to Rounded while the first preview ran; Rounded ran
into the limit too. The settings of that retry are used here: the bottom
open, Tangent Chain on, 2 mm Inside. The deleted Shell's own type and faces
are not known (its tooltip gave 2 mm Inside).

- Rounded and Sharp are each previewed on the design as it opens.
- The Rounded one is committed as the ninth feature and saved; the saved
  design, opened anew (every feature evaluated, no results kept), gives the
  same body; there the Shell is edited to Sharp, which is checked alike.

Each committed one:
- its status is ok and it is one valid solid, by the geometry check, of
  VOLUME;
- every face of the body but the bottom is there as it was (its name and
  its area): the outside is unchanged. Shell splits a face whose surface has
  a crease there (the 5 mm rounding's end at the wall, on both halves): its
  pieces, named with `#k`, have its area together;
- in the bottom's plane only the wall's end is left, the ring between the
  cone's circle and its inside's, of the exact area: the opening is clear;
- the inside of the wall is there 2 mm from the sphere, from the cone, from
  the two walls and from the two steps, by Measure (the sphere's and the
  cone's inside within the tolerance of its edges, ROUND_LEVEL), and the
  sphere's inside has the radius 62.

The runs print the time of the Shell and of its steps (MITCAD_SHELL_TRACE),
each step as it starts and why one failed, so that the log of a run that does
not end shows the step it is in. The first run's body and wall, as the kernel
gets and gives them, are written into `dump` in the work folder
(MITCAD_SHELL_DUMP) for the OCCT lab.

Skipped when the folder or the design is not there.

  python3 shell-mirrored-dome-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import re

from reported_designs import check, find_design, run

FOLDER = "cloud-2563"
DESIGN = "43533003"  # the design in the archive
ARCHIVE = "b784fcc2"  # the report's archive
SKIP = "shell mirrored dome reported: skipped"

BODY = "F2.b0"
NEW = "F900"  # the shell's uid (the design's own end at F18)
PICKED = "F18:inst1(F2:side(c2[c6,c4]))"  # the face the reporter picked
WALL = 2.0
FOOT = 57.72324537977629  # the cone's radius in the bottom's plane
LEAN = math.radians(85.0)  # the cone's side to the bottom's plane
SPHERE = 64.0
LEVEL = 1e-5
# Measure takes the least distance of two faces, their edges included. The
# geometry kernel makes the edges between the inside's sphere or cone and its
# roundings as approximated curves of tolerance 1.0e-4 mm; they lie up to
# 3.0e-5 mm off the sphere and the cone (which are exact), towards the outside
# too.
ROUND_LEVEL = 1e-4
AREA = 1e-5  # relative
TRACE = {"MITCAD_SHELL_TRACE": "1"}
ECHO = ("shell trace:",)

# The body's volume and the wall's: the body less the same construction with
# every face 2 mm inside (the sphere of 62, the roundings of 22, 18 and 3),
# both made and measured with the geometry kernel alone, without an offset
# (365973.305 less 320962.729).
OPENED = 365973.305
VOLUME = 45010.576
VOLUME_TOLERANCE = 1e-5  # relative


def shell(rounded):
    return {"type": "shell", "body": BODY, "faces": [PICKED], "inside": WALL, "tangent_chain": True,
            "rounded": rounded}


def expectations():
    return [
        {"expect": {"feature": NEW, "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"body": BODY, "volume": VOLUME, "tolerance": VOLUME_TOLERANCE}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
    ]


def in_bottom(face):
    return (face.get("surface") == "plane" and face.get("bbox")
            and abs(face["bbox"]["min"][2]) <= LEVEL and abs(face["bbox"]["max"][2]) <= LEVEL)


def named(faces, name):
    """The faces that hold the name `name`, or a piece's of it (`name#k`)."""
    piece = re.compile(re.escape(name) + r"(#\d+)?")
    return [f for f in faces if any(piece.fullmatch(n) for n in f.get("names") or [])]


def wall_pairs(before):
    """(what, face name) of the faces whose inside is measured: the sphere,
    the cone and the planes other than the bottom."""
    pairs = []
    for kind in ("sphere", "cone", "plane"):
        for face in before:
            if face.get("surface") == kind and not in_bottom(face) and face.get("names"):
                pair = (kind, face["names"][0])
                if pair not in pairs:
                    pairs.append(pair)
    return pairs


def faces_query():
    return {"query": "faces", "body": BODY, "geometry": True}


def check_wall(case, before, answers, pairs):
    after, measured = answers[0], answers[1:]
    # The outside as it was.
    for face in before:
        if in_bottom(face):
            continue
        name = face["names"][0]
        area, was = (sum(f["area"] for f in named(faces, name)) for faces in (after, before))
        check(abs(area - was) <= AREA * was, f"{case}: the face {name} has {area:.6f} mm2, {was:.6f} before the shell")
    # The opening clear.
    inner = FOOT - WALL / math.sin(LEAN)
    ring = math.pi * (FOOT**2 - inner**2)
    left = sum(f["area"] for f in after if in_bottom(f))
    check(abs(left - ring) <= AREA * ring,
          f"{case}: {left:.6f} mm2 left in the bottom's plane, not the wall's end of {ring:.6f}")
    # The inside of the wall.
    spheres = [f for f in after
               if f.get("surface") == "sphere" and abs(f.get("radius", 0.0) - (SPHERE - WALL)) <= LEVEL]
    check(spheres, f"{case}: no inside of the sphere at radius {SPHERE - WALL:g}")
    for (kind, name), answer in zip(pairs, measured):
        distance = (answer.get("between") or {}).get("distance") if isinstance(answer, dict) else None
        level = LEVEL if kind == "plane" else ROUND_LEVEL
        check(distance is not None and abs(distance - WALL) <= level,
              f"{case}: the inside of the {kind} {name} lies {distance} mm from it, not {WALL:g}: {str(answer)[:300]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return

    dump = os.path.join(args.work, "dump")
    os.makedirs(dump, exist_ok=True)

    def session(case, opened, steps, env=None, **asked):
        return run(args.cli, args.work, case, opened, steps, env=dict(TRACE, **(env or {})), echo=ECHO, **asked)

    # The panel's previews on the design as it opens, each type alone.
    opened = [{"expect": {"body": BODY, "volume": OPENED, "tolerance": VOLUME_TOLERANCE}}]
    previewed, before = session("preview-rounded", design, opened,
                                preview={"cmd": "add_feature", "def": shell(True)}, query=faces_query(),
                                env={"MITCAD_SHELL_DUMP": dump})
    check(isinstance(previewed, dict) and previewed.get("status") == "ok",
          f"the Rounded preview answered {str(previewed)[:600]}")
    picked = [f for f in before if in_bottom(f)]
    check(picked and any(PICKED in (f.get("names") or []) for f in picked),
          f"the reported face is not in the bottom: {[f.get('names') for f in picked]}")
    pairs = wall_pairs(before)
    kinds = [kind for kind, _ in pairs]
    check("sphere" in kinds and "cone" in kinds and kinds.count("plane") >= 4, f"the design's faces are {kinds}")
    print(f"ok   opened: {len(before)} faces; the reported Shell previews, Rounded")
    previewed, _ = session("preview-sharp", design, [], preview={"cmd": "add_feature", "def": shell(False)})
    check(isinstance(previewed, dict) and previewed.get("status") == "ok",
          f"the Sharp preview answered {str(previewed)[:600]}")
    print("ok   the same, Sharp")

    queries = [faces_query()] + [
        {"query": "measure", "a": {"body": BODY, "face": name}, "b": {"body": BODY, "face": f"{NEW}:offset({name})"}}
        for _, name in pairs]

    # Committed as the ninth feature and saved; opened anew, all of it
    # evaluated again; there edited to Sharp.
    saved = os.path.join(args.work, "shelled.mitcad")
    _, answers = session("rounded", design, [{"cmd": "add_feature", "uid": NEW, "def": shell(True)}] + expectations(),
                         query=queries, save=saved)
    check_wall("Rounded", before, answers, pairs)
    print(f"ok   {WALL:g} mm inside, Rounded: one valid solid of {VOLUME:.3f} mm3, the bottom open")
    _, answers = session("reopened", saved, expectations(), query=queries)
    check_wall("reopened", before, answers, pairs)
    print("ok   saved and opened again: the same body")
    _, answers = session("sharp", saved, [{"cmd": "edit_feature", "uid": NEW, "def": shell(False)}] + expectations(),
                         query=queries)
    check_wall("Sharp", before, answers, pairs)
    print("ok   edited to Sharp: the same body")


if __name__ == "__main__":
    main()

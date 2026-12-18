# SPDX-License-Identifier: MIT
"""Draft of the flat ends of a swept body (mitcad#4642, follow-up of
mitcad#4499) on the reporter's design of MitCad Cloud report #1746 (never
committed), with the real kernel.

The design lies in `cloud-1746/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id ef6bd6c6, SHA-256 ef6bd6c6ab5c3983...), the
design in it by its own content id (c5a41a88, SHA-256 c5a41a8892999653...),
copied into the work folder. Its features: Sketch1 (F1, the path: a tangent
chain of three arcs in the YZ plane), Sketch2 (F2, the profile in the XY
plane: an arc of radius 32 on top from x = 16 round to x = -16, two lines 4
down, the line across), Sweep1 (F25, Body1 F25.b0: a sphere, a torus and a
nose turned from the profile's arc), Sketch3 (F26) and Extrude1 (F27, the
slab under the sweep, extruded symmetric across x = -16..16 and joined to
Body1). Body1 is symmetric about the YZ plane; its two flat ends, x = 16
and x = -16, are each one planar face.

The reporter drafted the ends 15 degrees about the XY plane, One Side, with
Tangent Chain on, and the draft failed ("the draft produced an invalid
shape"; port patch 4499 fixed it). The checks, each by mitcad-cli run on the
design, a Draft added after Extrude1 as the reporter's panel was set:

- each end alone and both, 15 degrees (leaning in, the end narrower higher
  up), and each end alone and both with Flip Pull Direction (leaning out):
  the draft builds (status ok), Body1 stays one body and the kernel's
  checker finds it valid (check_geometry);
- Body1 loses volume leaning in and gains volume leaning out; both ends
  change it by the sum of what each end alone does (they are 32 apart and
  meet no face of each other's);
- the two ends alone are each other's mirror images: their volumes agree
  within 1e-6 of Body1's (mitcad#4642: they differed by 148 mm3, 0.21 %,
  leaning out, see core/model-api/src/reference/face-features.md "Draft: features,
  roundings and hollows in the way").

Skipped when the folder or the design is not there.

  python3 draft-swept-ends-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1746"
ARCHIVE = "ef6bd6c6"  # the report's archive
DESIGN = "c5a41a88"  # the design in it
SKIP = "draft swept ends reported: skipped"

BODY = "F25.b0"  # Body1
NEW = "F90"  # the draft added after the design's features
ANGLE = "15 deg"
# The two ends alone, mirror images: their volumes agree within this share
# of Body1's volume.
MIRRORED = 1e-6
# Both ends together against the sum of each end alone, a share of Body1's.
SUMMED = 1e-6


def end_faces(cli, work, design):
    """The names of Body1's flat ends, x = 16 and x = -16 (one name each)."""
    ends = []
    for normal in ([1, 0, 0], [-1, 0, 0]):
        _, answer = run(cli, work, f"end-{normal[0]}", design, [],
                        query={"query": "faces", "body": BODY, "normal": normal, "geometry": True})
        check(isinstance(answer, dict), f"the faces query answered {str(answer)[:400]}")
        faces = answer.get("faces", [])
        check(len(faces) == 1, f"Body1 has {len(faces)} planar faces facing {normal}, not 1: {faces}")
        face = faces[0]
        box = face.get("bbox") or {}
        x = 16.0 * normal[0]
        check(abs(box.get("min", [0])[0] - x) < 1e-6 and abs(box.get("max", [0])[0] - x) < 1e-6,
              f"the end facing {normal} does not lie at x = {x}: {box}")
        check(face.get("names"), f"the end at x = {x} has no name")
        ends.append(face["names"][0])
    return ends


def drafted(cli, work, design, case, faces, flip):
    """Body1's volume after the draft of `faces`; checks the draft built
    and Body1 is one valid body."""
    steps = [{"cmd": "add_feature", "uid": NEW, "def": {
        "type": "draft", "body": BODY, "faces": faces, "plane": "xy", "angle": ANGLE,
        "symmetric": False, "angle2": None, "flip": flip, "tangent_chain": True}}]
    _, answer = run(cli, work, case, design, steps, query={"query": "feature", "uid": NEW})
    check(isinstance(answer, dict), f"{case}: the feature query answered {str(answer)[:400]}")
    check(answer.get("status") == "ok",
          f"{case}: the draft did not build ({answer.get('status')}): {answer.get('error')}")
    _, checked = run(cli, work, case + "-check", design, steps,
                     query={"query": "check_geometry", "bodies": [BODY], "intersections": False})
    check(isinstance(checked, dict), f"{case}: the check answered {str(checked)[:400]}")
    found = checked.get("bodies", [])
    check(len(found) == 1 and found[0].get("valid") is True,
          f"{case}: Body1 is not valid: {found} {str(checked.get('findings'))[:600]}")
    _, bodies = run(cli, work, case + "-bodies", design, steps, query={"query": "bodies", "volumes": True})
    check(isinstance(bodies, list), f"{case}: the bodies query answered {str(bodies)[:400]}")
    check(len(bodies) == 1 and bodies[0].get("uid") == BODY, f"{case}: the bodies are {bodies}")
    return bodies[0]["volume"]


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
    check(kinds.get("F25") == "sweep" and kinds.get("F27") == "extrude",
          f"the design's features are {kinds}")
    check(NEW not in kinds, f"the design already has a feature {NEW}")

    _, bodies = run(options.cli, work, "before", design, [], query={"query": "bodies", "volumes": True})
    check(isinstance(bodies, list) and len(bodies) == 1 and bodies[0].get("uid") == BODY,
          f"the design's bodies are {bodies}")
    before = bodies[0]["volume"]
    right, left = end_faces(options.cli, work, design)
    print(f"Body1: {before:.3f} mm3")

    for flip, way in ((False, "in"), (True, "out")):
        volumes = {}
        for case, faces in (("right", [right]), ("left", [left]), ("both", [right, left])):
            tag = f"{case}-{way}"
            volumes[case] = drafted(options.cli, work, design, tag, faces, flip)
            change = volumes[case] - before
            print(f"ok   {tag}: builds valid, Body1 {volumes[case]:.3f} mm3 ({change:+.3f})")
            if way == "in":
                check(change < -1.0, f"{tag}: leaning in, Body1 changed by {change:.3f} mm3")
            else:
                check(change > 1.0, f"{tag}: leaning out, Body1 changed by {change:.3f} mm3")
        apart = abs(volumes["right"] - volumes["left"])
        check(apart <= MIRRORED * before,
              f"{way}: the two ends alone differ by {apart:.3f} mm3, mirror images of each other")
        summed = (volumes["right"] - before) + (volumes["left"] - before)
        both = volumes["both"] - before
        check(abs(both - summed) <= SUMMED * before,
              f"{way}: both ends change Body1 by {both:.3f} mm3, each alone by {summed:.3f} together")
        print(f"ok   {way}: the ends alone {apart:.6f} mm3 apart, both {both:.3f} = {summed:.3f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

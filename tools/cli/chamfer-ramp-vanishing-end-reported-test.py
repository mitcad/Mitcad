# SPDX-License-Identifier: MIT
"""A Chamfer of two edges along a narrow sloped face, Tangent Chain off, on
the reporter's design of MitCad Cloud report #1463 (mitcad#4087; never
committed).

The design is in `cloud-1463/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's, copied or unpacked into the work folder. Body1 (F2.b0) has a
sloped face (Extrude7, a ramp from Z14 up to Z20, F9's top) beside a wall
whose line runs tangentially into a rounding of radius 2. The ramp's side
edges there are a line (22.62 long, Z14 to Z19.6) and an ellipse on the
rounding (Z19.6 to Z20), tangent to each other; the ellipse reaches the
top at Z20 tangent to the top's edges, so the ramp's face narrows to
nothing there, and the edge between the top and the wall past the rounding
continues the ellipse smoothly. The design was saved without the chamfer
(its last feature the sketch CAM Chamfer Trim 3mm).

The checks, each by mitcad-cli run on the design:

- the two edges chamfered 0.2 and 0.5 (Equal Distance) with Tangent Chain
  off: the chamfer builds, Body1 one valid solid with bevel faces of those
  two edges and of no other, ending flat at the top (one face of its own,
  `runout_end`), the volume taken away between half and twice that of a
  bevel of that size along the two edges' length (the bevel runs over the
  narrow face onto the top near its end);
- with Tangent Chain on at 0.5 (the whole smooth chain, over the top's
  edges too): it builds, one valid solid, or it is refused in words that
  say the bevel is wider than the face beside its edge, and do not call the
  smooth joint of the two edges a corner of bevels.
- each edge alone, 0.2 and 0.5, Tangent Chain off (mitcad#4156): the line
  runs on into the ellipse, which turns away from the material there (the
  rounding is an inner corner of the walls), and the ellipse runs on back
  into the line and reaches the top where the ramp's face vanishes. The
  chamfer builds, Body1 one valid solid with bevel faces of that edge and
  of no other, the other edge kept sharp, ending flat in the plane normal
  to the edge where it meets the other (and the ellipse's at the top too:
  one and two faces `runout_end`), the bevel's faces between half and
  twice the area of a 90 degree bevel of that size along the edge.

Skipped when the folder or the design is not there.

  python3 chamfer-ramp-vanishing-end-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import re
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1463"
DESIGN = "b21ca05e"  # the design in the report's archive
ARCHIVE = "48233b86"  # the report's archive
SKIP = "chamfer ramp vanishing end reported: skipped"

BODY = "F2.b0"
UID = "F74"
RAMP = "F23:side(c1[c9,c10])#1"
LINE = "E{" + RAMP + "|F2:side(c53[c48,c59])}"
ELLIPSE = "E{" + RAMP + "|F2:side(c59[c53,c58])}"
JOINT = "V{" + RAMP + "|F2:side(c53[c48,c59])|F2:side(c59[c53,c58])}"
LINE_LENGTH = 22.62
ELLIPSE_LENGTH = 2.57
LAST = "CAM Chamfer Trim 3mm"
BODIES = {"query": "bodies", "properties": True}


def chamfer(distance, chain, edges=(LINE, ELLIPSE)):
    return {"type": "chamfer", "body": BODY,
            "sets": [{"edges": list(edges),
                      "size": {"type": "equal_distance", "distance": distance},
                      "tangent_chain": chain}]}


def valid():
    return {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                       "result": {"bodies": [{"kind": "solid", "valid": True}]}}}


def volume_of(case, answer):
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: no single {BODY} in the bodies: {bodies}")
    volume = found[0].get("volume")
    if volume is None:
        volume = found[0].get("properties", {}).get("volume")
    check(isinstance(volume, (int, float)), f"{case}: {BODY} has no volume: {found[0]}")
    return float(volume)


def whole_name(name):
    """A face's name without its piece's `#k` after the closing bracket (the
    names inside hold `#k` of their own, as `V{F23:side(c1[c9,c10])#1|...}`)."""
    return re.sub(r"\)#\d+$", ")", name)


def names_of(answer):
    faces = answer.get("faces", answer) if isinstance(answer, dict) else answer
    return [name for face in faces for name in face.get("names", [])]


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
    features = stored.get("features", [])
    check(features and features[-1].get("name") == LAST, f"the design's last feature is {features[-1:]}")
    check(not any(f.get("type") == "chamfer" for f in features), "the design holds a chamfer already")
    check(all(f.get("uid") != UID for f in features), f"the design has a feature {UID}")

    # The design as saved: the two edges, and Body1's volume.
    steps = [{"expect": {"body": BODY, "has_edge": LINE}},
             {"expect": {"body": BODY, "has_edge": ELLIPSE}},
             {"expect": {"query": {"query": "measure", "a": {"body": BODY, "edge": LINE}},
                         "result": {"a": {"length": LINE_LENGTH}}, "tolerance": 1e-3}},
             {"expect": {"query": {"query": "measure", "a": {"body": BODY, "edge": ELLIPSE}},
                         "result": {"a": {"length": ELLIPSE_LENGTH}}, "tolerance": 2e-2}}]
    _, answer = run(options.cli, work, "plain", design, steps, query=BODIES)
    plain = volume_of("plain", answer)
    print(f"ok   {BODY} {plain:.4f} mm3, the line and the ellipse along the ramp")

    for distance in (0.2, 0.5):
        case = f"off-{distance}"
        steps = [{"preview": {"cmd": "add_feature", "def": chamfer(distance, False)}},
                 {"cmd": "add_feature", "uid": UID, "def": chamfer(distance, False)},
                 {"expect": {"feature": UID, "status": "ok"}},
                 {"expect": {"body": BODY, "no_edge": LINE}},
                 {"expect": {"body": BODY, "no_edge": ELLIPSE}},
                 valid()]
        _, answer = run(options.cli, work, case, design, steps, query={"query": "faces", "body": BODY})
        names = names_of(answer)
        own = [f"{UID}:chamfer({LINE})", f"{UID}:chamfer({ELLIPSE})"]
        for name in own:
            check(any(n == name or n.startswith(name + "#") for n in names),
                  f"{case}: no bevel face {name}: {[n for n in names if n.startswith(UID)]}")
        others = [n for n in names if n.startswith(f"{UID}:chamfer(")
                  and not any(n == o or n.startswith(o + "#") for o in own)]
        check(not others, f"{case}: bevels of edges not selected: {others}")
        ends = {whole_name(n) for n in names if n.startswith(f"{UID}:runout_end(")}
        check(len(ends) == 1, f"{case}: the flat ends are {sorted(ends)}")
        _, answer = run(options.cli, work, case + "-volume", design, steps[1:3], query=BODIES)
        taken = plain - volume_of(case, answer)
        bevel = 0.5 * distance * distance * (LINE_LENGTH + ELLIPSE_LENGTH)
        check(0.5 * bevel < taken < 2.0 * bevel,
              f"{case}: the chamfer takes {taken} mm3, not between {0.5 * bevel} and {2.0 * bevel}")
        print(f"ok   {distance} mm, Tangent Chain off: one valid solid, bevels on the two edges only, "
              f"ending flat at the top; {taken:.4f} mm3 taken")

    # Tangent Chain on, 0.5: built, or refused in words.
    steps = [{"cmd": "add_feature", "uid": UID, "def": chamfer(0.5, True)}]
    _, answer = run(options.cli, work, "on-0.5", design, steps, query={"query": "feature", "uid": UID})
    status = answer.get("status")
    if status == "ok":
        run(options.cli, work, "on-0.5-valid", design, steps + [valid()])
        print("ok   0.5 mm, Tangent Chain on: built, one valid solid")
    else:
        error = answer.get("error") or ""
        check(status == "error", f"Tangent Chain on: the chamfer is {status}: {answer}")
        check("wider than the face beside its edge" in error or "is wider than face" in error,
              f"Tangent Chain on: the refusal does not say why: {error}")
        check(JOINT not in error, f"Tangent Chain on: the refusal names the smooth joint as a corner: {error}")
        print("ok   0.5 mm, Tangent Chain on: refused in words (the bevel wider than the face beside its edge)")

    # Each edge alone, Tangent Chain off (mitcad#4156).
    for edge, length, flat_ends, what in ((LINE, LINE_LENGTH, 1, "the line"),
                                          (ELLIPSE, ELLIPSE_LENGTH, 2, "the ellipse")):
        for distance in (0.2, 0.5):
            case = f"alone-{'line' if edge == LINE else 'ellipse'}-{distance}"
            made = chamfer(distance, False, edges=(edge,))
            steps = [{"preview": {"cmd": "add_feature", "def": made}},
                     {"cmd": "add_feature", "uid": UID, "def": made},
                     {"expect": {"feature": UID, "status": "ok"}},
                     {"expect": {"body": BODY, "no_edge": edge}},
                     valid()]
            _, answer = run(options.cli, work, case, design, steps,
                            query={"query": "faces", "body": BODY, "geometry": True})
            faces = answer.get("faces", answer) if isinstance(answer, dict) else answer
            names = [name for face in faces for name in face.get("names", [])]
            own = f"{UID}:chamfer({edge})"
            mine = [face for face in faces
                    if any(n == own or n.startswith(own + "#") for n in face.get("names", []))]
            check(mine, f"{case}: no bevel face {own}: {[n for n in names if n.startswith(UID)]}")
            others = [n for n in names if n.startswith(f"{UID}:chamfer(")
                      and not (n == own or n.startswith(own + "#"))]
            check(not others, f"{case}: bevels of edges not selected: {others}")
            ends = {whole_name(n) for n in names if n.startswith(f"{UID}:runout_end(")}
            check(len(ends) == flat_ends, f"{case}: the flat ends are {sorted(ends)}, not {flat_ends}")
            # (One at the joint V; the ellipse's other at the top, where the
            # ramp's face vanishes.)
            check(f"{UID}:runout_end({JOINT})" in ends, f"{case}: no flat end at the joint: {sorted(ends)}")
            # (The other edge kept sharp: no bevel of it above; its pieces
            # may carry new names where the planes cut its faces.)
            area = sum(float(face.get("area", 0.0)) for face in mine)
            bevel = 2.0 ** 0.5 * distance * length
            check(0.5 * bevel < area < 2.0 * bevel,
                  f"{case}: the bevel's faces have {area} mm2, not between {0.5 * bevel} and {2.0 * bevel}")
            print(f"ok   {what} alone, {distance} mm, Tangent Chain off: one valid solid, bevelled on it only, "
                  f"ending flat ({flat_ends}); {area:.4f} mm2 of bevel")
    return 0


if __name__ == "__main__":
    sys.exit(main())

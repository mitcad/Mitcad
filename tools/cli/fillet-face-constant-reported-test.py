# SPDX-License-Identifier: MIT
"""A thin wedge's end face rounded at a constant 0.95 mm, on the reported
design (W-379, split from mitcad#8064, GitHub mitcad/Mitcad#2131; never
committed).

The report's archive lies in `github-2131/` under MITCAD_MITCAD_REPORTED, found
by its content id. Its body F42.b1 is a thin wedge, and the picked face is the
wedge's end: 2.2 mm wide at the front, its two long sides run into each other
at the trailing edge through a bend of 0.02 to 0.025 mm. A ball of 0.95 mm
touches the face 0.909 mm from each side, so that the roundings of the two
sides meet from where the face is narrower than about 1.82 mm.

The reporter's Fillet, the face alone at Constant 0.95 mm, Tangent Chain off,
is previewed, committed, saved, opened again and computed anew. Then:

- the preview and the feature are ok, and the preview changes this body alone;
- the body is one valid closed solid without crossing faces, the bodies are the
  same ones, every other one has the volume it had and this one has less;
- every edge of the face has its rounding and none of them is left sharp;
- opened again it is the same body to 1e-6.

On the result opened again the roundings are measured (`check_roundings`):

- the ball's radius at the vertices of each rounding's mesh, from the exact
  normal there and the distance to the mesh of the face as it was (`ball_radii`): 0.95 mm;
- the two long sides' roundings go from the front to the trailing edge;
- each rounding is tangent to both faces of its edge, but in the trailing edge's
  bend, which turns away from the ball, and no edge around a rounding is open
  or has a gap.

cli.fillet_tapered_face_reported has the tapers of the same report,
geometry.fillet_wing_ridge the same roundings on a made-up wedge.

Skipped when the folder or the design is not there.

  python3 fillet-face-constant-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import shutil
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "github-2131"
ARCHIVE = "25c0c5d8"
SKIP = "fillet face constant reported: skipped"

BODY = "F42.b1"
FACE = "F24:split(F24:side(c17))#9#1#2"
FILLET = "F379"
RADIUS = 0.95
SAME = 1e-6  # relative: volumes of one body
AT = 1e-5  # mm: two edges' ends at one corner
RADIUS_OFF = 2e-3  # mm: a measured radius from the one asked for
FACE_MESH = 5e-5  # mm: of the picked face, along its edges (`nearest`)
ROUNDING_MESH = 1e-3  # mm
# The ball's radius is told by how far the rounding has turned from the face:
# 1 - cos of the angle, about 0.96 at the far side.
LEAST_TURN = 0.2
# mm: the trailing edge's own bend (0.02 to 0.025) ends the roundings. They
# have to get as near to it as this, and are measured up to there.
RUN_OUT = 0.25
# mm: how long that bend is at the most, along a long side: up to where it bends
# with twice RADIUS. Beyond that a rounding is tangent to its side.
BEND = 0.5
GAP = 1e-3  # mm: between two faces along their edge
TANGENT = 0.5  # degrees: (a sharp edge of this body turns by 87 or more)


def items(answer, key):
    return answer.get(key) or [] if isinstance(answer, dict) else answer or []


def session(cli, work, name, design, steps, save=None):
    """One mitcad-cli run of `steps`, each (its key, the step): the answers by
    key and the run's timing lines. A run that fails ends the test with what
    mitcad-cli said last."""
    script = os.path.join(work, f"{name}-script.json")
    answers = os.path.join(work, f"{name}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([step for _, step in steps], f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers,
                 "--result-store", os.path.join(work, "store"), "--persist-min-ms", "0"]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(name, arguments)
    if done.returncode != 0:
        lines = [line for line in (done.stdout + done.stderr).splitlines() if line.strip()]
        print("\n".join(lines[-30:]))
        own = [line for line in lines if line.startswith("mitcad-cli:")]
        fail(f"{name}: ended with {done.returncode}: {(own or lines or ['it said nothing'])[-1]}")
    return {key: answer for (key, _), answer in zip(steps, load(answers))}, done.timing


def fillet(uid=None):
    """The reporter's command; a preview's has no uid, the feature is not made
    yet."""
    command = {"cmd": "add_feature", "name": uid or FILLET,
               "def": {"type": "fillet", "body": BODY, "rolling_ball_corners": True,
                       "sets": [{"faces": [FACE], "size": {"type": "constant", "radius": RADIUS},
                                 "tangent_chain": False}]}}
    return dict(command, uid=uid) if uid else command


def state(when):
    return [((when, "bodies"), {"query": {"query": "bodies", "volumes": True}}),
            ((when, "geometry"), {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": True}}),
            ((when, "faces"), {"query": {"query": "faces", "body": BODY, "geometry": True}}),
            ((when, "edges"), {"query": {"query": "edges", "body": BODY, "geometry": True}})]


def mesh_of(names, deviation):
    """The mesh of faces with the exact outward normal at each vertex, in the
    design's coordinates."""
    return {"query": {"query": "surface_analysis", "deviation": deviation,
                      "analysis": {"type": "environment", "faces": [{"body": BODY, "face": n} for n in names]}}}


def met(names):
    """How the faces meet the others along each of their edges."""
    return {"query": {"query": "edge_continuity", "bodies": [{"body": BODY, "faces": names}],
                      "gap": GAP, "angle": TANGENT}}


def vertices(what, answer):
    """(point, normal) of each vertex of a mesh asked for with `mesh_of`."""
    check("error" not in answer, f"{what}: not meshed: {answer.get('error')}")
    found = []
    for body in items(answer, "bodies"):
        p, n = body["mesh"]["positions"], body["mesh"]["normals"]
        found += [(p[i:i + 3], n[i:i + 3]) for i in range(0, len(p), 3)]
    check(found, f"{what}: its mesh has no vertex")
    return found

def triangles(what, answer):
    """The triangles of a mesh asked for with `mesh_of`, each three `vertices`."""
    found = vertices(what, answer)
    corners, first = [], 0
    for body in items(answer, "bodies"):
        corners += [first + i for i in body["mesh"]["indices"]]
        first += len(body["mesh"]["positions"]) // 3
    return [tuple(found[i] for i in corners[k:k + 3]) for k in range(0, len(corners), 3)]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def minus(a, b):
    return [x - y for x, y in zip(a, b)]


def faces_of(edge):
    """The names of the faces an edge's name gives: E{a|b}, E{a|b}#2."""
    inner = re.fullmatch(r"E\{(.*)\}(#\d+)*", edge)
    check(inner is not None, f"an edge's name reads otherwise: {edge}")
    parts, depth = [""], 0
    for c in inner.group(1):
        if c == "|" and depth == 0:
            parts.append("")
            continue
        depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0)
        parts[-1] += c
    return parts


def is_face(name, of):
    """Whether a name is that of the face `of` or of a piece of it."""
    return name == of or name.startswith(f"{of}#")


def rounds(name, edge):
    return name.startswith(f"{FILLET}:fillet({edge})")


def rounding_names(faces, edge):
    return [n for f in items(faces, "faces") for n in f.get("names") or [] if rounds(n, edge)]


def check_body(when, given, before, sides):
    """The body and the others after the fillet, against `before`; its volume."""
    valid = items(given["geometry"], "bodies")
    check(len(valid) == 1 and valid[0].get("kind") == "solid" and valid[0].get("valid"),
          f"{when}: not one valid solid: {str(valid)[:600]}")
    wrong = [f for f in items(given["geometry"], "findings")
             if f.get("kind") in ("opening", "intersecting_faces", "self_intersecting_face")]
    check(not wrong, f"{when}: the body is open or faces cross: {str(wrong)[:600]}")
    old, new = ({b["uid"]: b.get("volume") for b in items(s["bodies"], "bodies")} for s in (before, given))
    check(old.keys() == new.keys(), f"{when}: the bodies are {sorted(new)}, not {sorted(old)}")
    for uid, volume in old.items():
        if uid != BODY and volume is not None:
            check(new[uid] is not None and abs(new[uid] - volume) <= SAME * max(1.0, abs(volume)),
                  f"{when}: {uid} changed: {volume} to {new[uid]}")
    check(new[BODY] < old[BODY], f"{when}: the rounding takes no material: {old[BODY]} to {new[BODY]}")
    for side in sides:
        check(rounding_names(given["faces"], side), f"{when}: {side} has no rounding")
        sharp = [e["name"] for e in items(given["edges"], "edges")
                 if all(any(is_face(n, of) for n in faces_of(e["name"])) for of in faces_of(side))]
        check(not sharp, f"{when}: {side} is still there: {sharp}")
    return new[BODY]


def balls_round(triangles):
    """Each triangle of a mesh with a ball round it: (middle, reach, triangle)."""
    found = []
    for t in triangles:
        middle = [sum(v[0][i] for v in t) / 3.0 for i in range(3)]
        found.append((middle, max(math.dist(middle, v[0]) for v in t), t))
    return found


def nearest(face, p):
    """The point of a mesh (its `balls_round`) nearest to p, put onto the
    surface, the normal there and how far it was moved. Between the vertices a
    triangle lies under a bent face, and the mesher keeps its deviation along the
    edges only. The vertices and their normals are exact: half the mean height of
    the planes at them, each by its share, is the way from the triangle to the
    surface (exactly so for a surface of second degree)."""
    least, found = math.inf, None

    def take(corners, shares):
        nonlocal least, found
        q, normal = ([sum(s * c[k][i] for s, c in zip(shares, corners)) for i in range(3)] for k in (0, 1))
        distance = math.dist(p, q)
        if distance < least:
            normal = [x / math.hypot(*normal) for x in normal]
            up = 0.5 * sum(s * dot(minus(c[0], q), c[1]) for s, c in zip(shares, corners))
            least, found = distance, ([x + up * y for x, y in zip(q, normal)], normal, up)

    no_nearer = sorted((math.dist(p, middle) - reach, i) for i, (middle, reach, _) in enumerate(face))
    for at_least, i in no_nearer:
        if at_least >= least:
            break
        a, b, c = face[i][2]
        ab, ac, ap = minus(b[0], a[0]), minus(c[0], a[0]), minus(p, a[0])
        bb, bc, cc, pb, pc = dot(ab, ab), dot(ab, ac), dot(ac, ac), dot(ap, ab), dot(ap, ac)
        area = bb * cc - bc * bc
        if area > 0.0:
            v, w = (cc * pb - bc * pc) / area, (bb * pc - bc * pb) / area
            if v >= 0.0 and w >= 0.0 and v + w <= 1.0:
                take((a, b, c), (1.0 - v - w, v, w))
                continue
        for s, e in ((a, b), (b, c), (c, a)):
            way = minus(e[0], s[0])
            along = dot(way, way)
            t = min(1.0, max(0.0, dot(minus(p, s[0]), way) / along)) if along > 0.0 else 0.0
            take((s, e), (1.0 - t, t))
    return found

def ball_radii(rounding, face):
    """The radius of the ball at each vertex of a rounding that has turned far
    enough from the face, with the vertex and how far the face's mesh was off
    there. The ball lies inside along the
    normal n and touches the face, whose normal is N. A ball of RADIUS put to
    the vertex would have its centre `deep` below the face; the real one, r,
    has it r below, so deep = r - (r - RADIUS) n·N. The face is taken where its
    mesh's triangles are nearest to that centre, as a plane there: its mesh has
    no vertices but on the outline, up to 1 mm away, and over that way the face
    turns enough to tell 0.955 mm for an exact 0.95."""
    found, face = [], balls_round(face)
    for p, n in rounding:
        centre = [x - RADIUS * y for x, y in zip(p, n)]
        q, normal, up = nearest(face, centre)
        turn = 1.0 - dot(n, normal)
        if turn >= LEAST_TURN:
            deep = dot(minus(q, centre), normal)
            found.append((RADIUS + (deep - RADIUS) / turn, p, up))
    return found


def check_roundings(face, sides, long_sides, answers):
    """The ball's radius on every rounding, how far the long sides' go, and how
    each meets its neighbours. All that is wrong is told at once."""
    wrong = []

    def expect(condition, message):
        if not condition:
            wrong.append(message)

    for side in sides:
        rounding = vertices(side, answers["mesh", side])
        if side in long_sides:
            # Along the side, from its front end to the trailing edge.
            front, tip = long_sides[side]
            length = math.dist(front, tip)
            way = [w / length for w in minus(tip, front)]
            at = [dot(minus(p, front), way) for p, _ in rounding]
            print(f"  {side}: its rounding from {min(at):.3f} to {max(at):.3f} of {length:.3f} mm")
            expect(min(at) <= 2 * RADIUS and max(at) >= length - RUN_OUT,
                   f"{side}: its rounding goes from {min(at):.3f} to {max(at):.3f} mm, not along all {length:.3f}")
            rounding = [v for v, s in zip(rounding, at) if s <= length - RUN_OUT]
        radii = ball_radii(rounding, face)
        expect(radii, f"{side}: its rounding turns nowhere from the face")
        if not radii:
            continue
        least, most = min(radii), max(radii)
        print(f"  {side}: a radius of {least[0]:.5f} to {most[0]:.5f} mm at {len(radii)} points, "
              f"the face's mesh up to {max(abs(up) for _, _, up in radii):.1e} mm off")
        for radius, p, _ in (least, most):
            expect(abs(radius - RADIUS) <= RADIUS_OFF, f"{side}: a radius of {radius:.5f} mm, not {RADIUS}, at {p}")

    joins = items(answers["met"], "edges")
    expect(joins, "no edge around the roundings")
    for e in joins:
        expect(e["sides"] != "open" and e["class"] != "none",
               f"the faces do not meet at {e['edge']}: {e['sides']}, {e['class']}, a gap of {e.get('gap')} mm")
    for side in sides:
        for of in faces_of(side):
            shared = [e for e in joins if any(rounds(n, side) for n in faces_of(e["edge"]))
                      and any(is_face(n, of) for n in faces_of(e["edge"]))]
            tangent = [e for e in shared if e["class"] in ("g1", "g2")]
            expect(tangent, f"the rounding of {side} is not tangent to {of}")
            for e in shared:
                if e in tangent:
                    continue
                # The bend at the trailing edge turns away from the ball, which
                # touches the side up to there: only within it may they meet at an angle.
                where = f"{e.get('angle')} degrees at {e.get('angle_at')}"
                if side not in long_sides:
                    wrong.append(f"the rounding of {side} is not tangent to {of}: {where}")
                    continue
                front, tip = long_sides[side]
                length = math.dist(front, tip)
                way = [w / length for w in minus(tip, front)]
                begins = min(dot(minus(p, front), way) for p in e["points"])
                print(f"  {side}: at an angle to {of} from {begins:.3f} of {length:.3f} mm")
                expect(begins >= length - BEND,
                       f"the rounding of {side} is not tangent to {of} from {begins:.3f} of {length:.3f} mm on: {where}")
    check(not wrong, "\nFAIL: ".join(wrong))


def long_sides_of(before, joins):
    """The two long sides of the face, each with its front end and the end at
    the trailing edge, which they share, in the design's coordinates."""
    lengths = {e["name"]: e["length"] for e in items(before["edges"], "edges")}
    points = {e["edge"]: e["points"] for e in items(joins, "edges")}
    first, second = sorted(points, key=lambda name: -lengths[name])[:2]
    a, b = ((points[name][0], points[name][-1]) for name in (first, second))
    i, j = min(((i, j) for i in (0, 1) for j in (0, 1)), key=lambda ij: math.dist(a[ij[0]], b[ij[1]]))
    check(math.dist(a[i], b[j]) <= AT, f"the face's long sides do not meet: {a}, {b}")
    return {first: (a[1 - i], a[i]), second: (b[1 - j], b[j])}


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return
    shutil.rmtree(os.path.join(work, "store"), ignore_errors=True)
    saved = os.path.join(work, "filleted.mitcad")

    # One opening for the design as it was, the preview and the fillet: its
    # evaluation is most of the time, and the store keeps it for the second.
    built = [("built", {"expect": {"feature": FILLET, "status": "ok"}})] + state("after")
    first, _ = session(args.cli, work, "constant", design,
                       state("before") + [("face", mesh_of([FACE], FACE_MESH)), ("sides", met([FACE])),
                                          ("preview", {"preview": fillet()}), ("fillet", fillet(FILLET))] + built,
                       save=saved)

    def of(answers, when):
        return {key[1]: answer for key, answer in answers.items() if isinstance(key, tuple) and key[0] == when}

    before = of(first, "before")
    sides = [e["name"] for e in items(before["edges"], "edges") if FACE in faces_of(e["name"])]
    check(len(sides) == 4, f"the picked face has {len(sides)} edges, not 4: {sides}")
    shown = [b["uid"] for b in items(first["preview"], "bodies") if b.get("changed")]
    check(shown == [BODY], f"the preview changes {shown}, not {BODY} alone")
    volume = check_body("committed", of(first, "after"), before, sides)

    roundings = {side: rounding_names(first["after", "faces"], side) for side in sides}
    measures = [(("mesh", side), mesh_of(names, ROUNDING_MESH)) for side, names in roundings.items()]
    measures.append(("met", met([n for names in roundings.values() for n in names])))
    again, timing = session(args.cli, work, "reopened", saved, built + measures)
    # (Not taken from the store: a script's feature is not kept there.)
    check(any(line.startswith(f"Timing evaluate {FILLET} ") for line in timing.splitlines()),
          "opened again the fillet was not computed anew")
    volume_again = check_body("opened again", of(again, "after"), before, sides)
    check(abs(volume_again - volume) <= SAME * volume,
          f"opened again the body has {volume_again} mm3, not {volume}")
    check_roundings(triangles("the picked face", first["face"]), sides, long_sides_of(before, first["sides"]), again)
    print(f"ok: previewed, committed and opened again: one valid solid of {volume} mm3, rounded with {RADIUS} mm")


if __name__ == "__main__":
    main()

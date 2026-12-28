# SPDX-License-Identifier: MIT
"""A rounding of the chain where a slanted cylinder meets a loft, on a
reported design (mitcad#5447 and mitcad#5595, MitCad Cloud reports #2038
and #2094; never committed).

The designs lie in `cloud-2038/` under MITCAD_MITCAD_REPORTED, found by their
content ids (the first 8 hex digits of their SHA-256): DESIGNS, the
reporter's body (BODY) a join of a plate, a sphere, a loft (LOFT) and a
slanted cylinder (CYLINDER, with the extrusion joined to it). The test picks
the edges between the loft's faces and the cylinder's (the chain the
reporter rounded: six edges on the first design) by their names, adds a
constant fillet of them with Tangent Chain on and Rolling Ball corners, and
asks the fillet's feature:

- where BUILT names the design and the radius: built (status ok or
  warning), the body still a valid solid (check_geometry), its volume
  within VOLUME_TOLERANCE mm3 of BUILT's and its faces BUILT's (the
  rounding is concave: it adds material). On the first design the chain
  runs on along the edges where the sphere meets the loft, up to two
  vertices where the sphere and the loft meet at 1.7 degrees and go on
  tangent; the rounding vanishes there. Before mitcad#5595 the kernel could
  not end it at those vertices at 1 mm ("the rounding's surface and the
  face at the end do not intersect": no face there besides the rounding's
  own two, and the corner cut the rounding with one of its own faces).
- elsewhere built, or refused in words: the message a person reads holds
  none of the geometry kernel's raw text (a name of the kernel's own such
  as "TopoDS_Builder::Add", mitcad#5447's first picture); where it says the
  rounding is wider than a face beside its edge, it paints the edge and the
  face, and where it names several faces also the place of the edge where
  the rounding reaches past a face's far edge (a point among its places,
  or the vertex where it meets the rounding of another edge: the narrow
  faces are looked for with the reach at each place of the edge, not with
  the largest reach of the whole chain), and at 1 mm it names no
  more faces than the faces beside the edges the rounding reaches across
  there (before mitcad#5447 a spot where the cylinder runs nearly tangent
  into the loft made every face beside the chain narrow: "(and 11 more such
  faces)").

On the simplified design (two intersecting cylinders, the reporter's third
file) the curve where the two cylinders meet (TUBES: the edges between
their faces) is rounded with 1 and 3 mm too, built (a valid solid with
the rounding's faces, the volume it adds TUBES_ADDED's) or refused in words
as above.

On the cleaned design (BUILT) the chain must be built at 1 and 3 mm
(mitcad#5695): status ok or warning, the body still a valid solid
(check_geometry), its volume within VOLUME_TOLERANCE mm3 of BUILT's and
its faces BUILT's (the rounding is concave: it adds material). There the
cylinder's and the sphere's sections in the loft's flat end run within 5
and 2 micrometres of the end's outline, leaving two pieces of that end
beside the chain, 1.2 and 1.5 mm long and at most 0.008 mm wide, on which
the geometry kernel's walk failed. Fillet now takes such faces, narrower
than the import's tolerance of 0.01 mm, out and sews the faces round them
into the edges they stand for (geometry/src/dressup.cpp,
sew_narrow_faces), and the rounding runs between the cylinder and the
loft. Before mitcad#5695 both radii were refused in words.

The design is opened twice: for its edges, and for every rounding of it in
turn, each asked and taken back with undo before the next. Each case's
outcome is printed. Skipped when the folder or the design is
not there. Each design is a test of its own (`--design`, mitcad#6363).

  python3 fillet-sharp-spot-chain-reported-test.py --cli <mitcad-cli> --work <folder>
      --design first|cleaned|simplified
"""

import argparse
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, fail, find_design, run  # noqa: E402

FOLDER = "cloud-2038"
SKIP = "fillet sharp spot chain reported: skipped"
BODY = "F30.b0"
LOFT = ("F99:",)
CYLINDER = ("F100:", "F103:")
# The simplified design's two cylinders: the joint tube and the end tube.
TUBES = (("F96:",), ("F100:",))
# --design: (the design's content id, its label, the radii rounded)
DESIGNS = {"first": ("304b9caa", "the first design", (1.0, 3.0)),
           "cleaned": ("0274fbc8", "the cleaned design", (1.0, 3.0)),
           "simplified": ("edc5c150", "the simplified design", (1.0, 3.0))}
# The chain's roundings that must be built: (design, radius) to the body's
# volume (mm3) and faces after it. The first design and the simplified one
# (mitcad#5595), before: 58430.2277 mm3 and 22 faces, 74175.9520 and 16. The
# cleaned design (mitcad#5695), before: 64656.7383 mm3 and 16 faces (14 with
# its narrow pieces sewn); the geometry kernel's rounding alone gives 20
# faces at both radii, the fillet's result 18, two of its faces joined with
# their neighbours (the volume the same).
BUILT = {("304b9caa", 1.0): (58432.6902, 37),
         ("304b9caa", 3.0): (58452.3918, 37),
         ("0274fbc8", 1.0): (64659.3420, 18),
         ("0274fbc8", 3.0): (64680.0713, 18),
         ("edc5c150", 1.0): (74176.4768, 20),
         ("edc5c150", 3.0): (74180.6599, 20)}
VOLUME_TOLERANCE = 0.05
# The radii of the simplified design's cylinders' curve.
TUBE_RADII = (1.0, 3.0)
# What each adds (mm3), worked out from the design's sizes: two cylinders of
# radius R = 19.05 whose axes meet at 45 degrees. The ball's centre runs on
# the half ellipse in the plane between them, R + r from both axes; summed
# along it, in the plane across its way, is the space between the ball's
# section and the cylinders. The sphere of the same radius in the joint lies
# 0.34 mm off the first cylinder's axis, which changes the sum by less than
# 1e-6 and what the rounding does at the curve's flat ends a little: within
# TUBES_WITHIN of it, at least VOLUME_TOLERANCE.
TUBES_ADDED = {1.0: 0.5391, 3.0: 4.8458}
TUBES_WITHIN = 0.05
NARROW = "is wider than the face beside its edge"
MORE_FACES = re.compile(r"\(and (\d+) more such faces?\)")
# A name of the geometry kernel's own: a word with an underscore that does
# not start in lower case ("TopoDS_Builder", "BRep_API", "StdFail_NotDone").
KERNEL_NAME = re.compile(r"(?<![A-Za-z0-9_])[A-Z][A-Za-z0-9]*_[A-Za-z0-9_]+")
# At 1 mm the faces the rounding reaches across at the sharp spot only.
MOST_FACES_AT_1 = 4
BODIES = {"query": "bodies", "properties": True}
CHECK = {"query": "check_geometry", "bodies": [BODY], "intersections": False}


def between(names, first, second):
    """The names of the edges between a face of `first`'s features and one
    of `second`'s."""
    return [n for n in names if any(p in n for p in first) and any(p in n for p in second)]


def body_state(case, bodies, checked):
    """BODY's volume and faces, and whether the checker finds it a valid
    solid."""
    listed = bodies.get("bodies", bodies) if isinstance(bodies, dict) else bodies
    found = [b for b in listed or [] if isinstance(b, dict) and b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: no single {BODY} in the bodies: {listed}")
    volume = found[0].get("volume")
    if volume is None:
        volume = (found[0].get("properties") or {}).get("volume")
    check(isinstance(volume, (int, float)), f"{case}: {BODY} has no volume: {found[0]}")
    body = (checked or {}).get("bodies", [{}])[0]
    return float(volume), body.get("faces"), body.get("kind") == "solid" and bool(body.get("valid")), body


def edges_and_body(cli, work, design, label):
    """The names of BODY's edges, and BODY's volume, faces and validity."""
    _, (edges, bodies, checked) = run(cli, work, f"{label} edges".replace(" ", "-"), design, [],
                                      query=[{"query": "edges", "body": BODY}, BODIES, CHECK])
    check(isinstance(edges, list), f"{label}: the edges query gave {edges!r}")
    return [e.get("name") or "" for e in edges], body_state(label, bodies, checked)


def chain_edges(names, label):
    """The names of the edges between the loft's and the cylinder's faces."""
    chain = between(names, LOFT, CYLINDER)
    check(chain, f"{label}: no edge of {BODY} between the loft and the cylinder; the loft's edges: "
                 f"{[n for n in names if any(p in n for p in LOFT)][:40]}")
    return chain


def tube_edges(names, label):
    """The names of the edges between the two cylinders' faces."""
    curve = between(names, TUBES[0], TUBES[1])
    check(curve, f"{label}: no edge of {BODY} between the two cylinders; the edges of either: "
                 f"{[n for n in names if any(p in n for p in TUBES[0] + TUBES[1])][:40]}")
    return curve


def rounding(edges, radius):
    """The steps of a fillet of `edges` with `radius`: made, its feature,
    the bodies and the checker asked, and taken back."""
    return [{"cmd": "add_feature", "uid": "F5447",
             "def": {"type": "fillet", "body": BODY, "edges": edges, "radius": radius}},
            {"query": {"query": "feature", "uid": "F5447"}}, {"query": BODIES}, {"query": CHECK},
            {"cmd": "undo"}]


def rounded(case, answers, edges, radius, before, expected=None, added=None):
    """The fillet of `edges` with `radius` from the `answers` of its steps
    (`rounding`); with `expected` (BODY's volume and faces after it,
    BUILT's) it must be built (mitcad#5595), `before` BODY's volume and
    faces before it; with `added` the volume it adds where it is built."""
    _, feature, bodies, checked, _ = answers
    check(isinstance(feature, dict), f"{case}: the feature query gave {feature!r}")
    status = feature.get("status")
    errors = [n for n in feature.get("notices") or [] if n.get("level") == "error"]
    if expected is not None:
        check(status in ("ok", "warning"),
              f"{case}: the rounding of the chain is not built ({status}): "
              f"{[e.get('message') for e in errors] or feature}")
        volume, faces, valid, body = body_state(case, bodies, checked)
        volume0, faces0, _, _ = before
        check(valid, f"{case}: {BODY} is not a valid solid after the rounding: {body}")
        check(abs(volume - expected[0]) <= VOLUME_TOLERANCE,
              f"{case}: {BODY}'s volume after the rounding is {volume:.4f} mm3 (before {volume0:.4f}), "
              f"not {expected[0]:.4f}")
        check(faces == expected[1],
              f"{case}: {BODY} has {faces} faces after the rounding (before {faces0}), not {expected[1]}")
        print(f"ok   {case}: the chain of {len(edges)} edges rounded ({status}), {volume0:.4f} to "
              f"{volume:.4f} mm3, {faces0} to {faces} faces, valid")
        return
    if status in ("ok", "warning"):
        volume, faces, valid, body = body_state(case, bodies, checked)
        volume0, faces0, _, _ = before
        check(valid, f"{case}: {BODY} is not a valid solid after the rounding: {body}")
        check(faces > faces0, f"{case}: {BODY} has {faces} faces after the rounding, {faces0} before: none is its own")
        within = max(VOLUME_TOLERANCE, TUBES_WITHIN * added)
        check(abs(volume - volume0 - added) <= within,
              f"{case}: the rounding adds {volume - volume0:.4f} mm3 to {volume0:.4f}, not {added:.4f} "
              f"(within {within:.3f})")
        print(f"ok   {case}: the {len(edges)} edges rounded ({status}), {volume - volume0:.4f} mm3 added, "
              f"{faces0} to {faces} faces, valid")
        return
    check(errors, f"{case}: status {status!r} without an error notice: {feature}")
    message = errors[0].get("message") or ""
    places = errors[0].get("places") or []
    raw = KERNEL_NAME.findall(message)
    check(not raw and "::" not in message,
          f"{case}: the message holds the geometry kernel's raw text {raw}: {message!r}")
    if NARROW in message:
        more = MORE_FACES.search(message)
        kinds = {p.get("kind") for p in places}
        check({"edge", "face"} <= kinds,
              f"{case}: the narrow face's words paint no edge and face: {message!r} {places}")
        # A point of the edge is painted where the rounding's reach changes
        # along it, the vertex where the face stops it at its corner with
        # the rounding of another edge; where the face is narrower than the
        # rounding all along the edge (the reach there is the radius
        # itself), the edge is the place, and then one face only is named.
        check(kinds & {"point", "vertex"} or not more,
              f"{case}: several faces named narrow, but no place of the edge painted: {message!r} {places}")
        if radius <= 1.0 and more:
            check(int(more.group(1)) + 1 <= MOST_FACES_AT_1,
                  f"{case}: {int(more.group(1)) + 1} faces named narrow for a rounding of 1 mm: {message!r}")
    print(f"ok   {case}: refused in words: {message}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--design", required=True, choices=sorted(DESIGNS))
    args = parser.parse_args()
    design_id, label, radii = DESIGNS[args.design]
    work = os.path.join(args.work, design_id)
    design = find_design(work, FOLDER, SKIP, ids=(design_id,))
    if design is None:
        return 0
    names, before = edges_and_body(args.cli, work, design, label)
    check(before[2], f"{label}: {BODY} is not a valid solid before the rounding: {before[3]}")
    edges = chain_edges(names, label)
    print(f"{label}: {len(edges)} edges between the loft and the cylinder; {BODY} {before[0]:.4f} mm3, "
          f"{before[1]} faces")
    cases = [(f"{label} {radius:g} mm", edges, radius, BUILT[(design_id, radius)], None) for radius in radii]
    if args.design == "simplified":
        curve = tube_edges(names, label)
        print(f"{label}: {len(curve)} edges between the two cylinders")
        cases += [(f"{label} cylinders {radius:g} mm", curve, radius, None, TUBES_ADDED[radius])
                  for radius in TUBE_RADII]
    steps = [step for _, picked, radius, _, _ in cases for step in rounding(picked, radius)]
    answers = run(args.cli, work, f"{label} rounded".replace(" ", "-"), design, steps, answers=True)[2]
    each = len(steps) // len(cases)
    for k, (case, picked, radius, expected, added) in enumerate(cases):
        rounded(case, answers[k * each:(k + 1) * each], picked, radius, before, expected, added)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

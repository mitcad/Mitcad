# SPDX-License-Identifier: MIT
"""A rounding of the chain where a slanted cylinder meets a loft, on a
reported design (mitcad#5447, MitCad Cloud reports #2038 and #2094; never
committed).

The designs lie in `cloud-2038/` under MITCAD_MITCAD_REPORTED, found by their
content ids (the first 8 hex digits of their SHA-256): DESIGNS, the
reporter's body (BODY) a join of a plate, a sphere, a loft (LOFT) and a
slanted cylinder (CYLINDER, with the extrusion joined to it). The test picks
the edges between the loft's faces and the cylinder's (the chain the
reporter rounded: six edges on the first design) by their names, adds a
constant fillet of them with Tangent Chain on and Rolling Ball corners, and
asks the fillet's feature:

- built (status ok), or
- refused in words: the message a person reads holds none of the geometry
  kernel's raw text (a name of the kernel's own such as
  "TopoDS_Builder::Add", mitcad#5447's first picture); where it says the
  rounding is wider than a face beside its edge, it paints the edge and the
  face, and where it names several faces also the place of the edge where
  the rounding reaches past a face's far edge (a point among its places:
  the narrow faces are looked for with the reach at each place of the edge,
  not with the largest reach of the whole chain), and at 1 mm
  it names no more faces than the faces beside the edges the rounding
  reaches across there (before mitcad#5447 a spot where the cylinder runs
  nearly tangent into the loft made every face beside the chain narrow:
  "(and 11 more such faces)").

Each case's outcome is printed. Skipped when the folder or a design is not
there.

  python3 fillet-sharp-spot-chain-reported-test.py --cli <mitcad-cli> --work <folder>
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
# (design's content id, its label, the radii rounded)
DESIGNS = (("304b9caa", "the first design", (1.0, 3.0)),
           ("edc5c150", "the simplified design", (1.0,)))
NARROW = "is wider than the face beside its edge"
MORE_FACES = re.compile(r"\(and (\d+) more such faces?\)")
# A name of the geometry kernel's own: a word with an underscore that does
# not start in lower case ("TopoDS_Builder", "BRep_API", "StdFail_NotDone").
KERNEL_NAME = re.compile(r"(?<![A-Za-z0-9_])[A-Z][A-Za-z0-9]*_[A-Za-z0-9_]+")
# At 1 mm the faces the rounding reaches across at the sharp spot only.
MOST_FACES_AT_1 = 4


def chain_edges(cli, work, design, label):
    """The names of the edges between the loft's and the cylinder's faces."""
    _, edges = run(cli, work, f"{label} edges".replace(" ", "-"), design, [], query={"query": "edges", "body": BODY})
    check(isinstance(edges, list), f"{label}: the edges query gave {edges!r}")
    names = [e.get("name") or "" for e in edges]
    chain = [n for n in names if any(p in n for p in LOFT) and any(p in n for p in CYLINDER)]
    check(chain, f"{label}: no edge of {BODY} between the loft and the cylinder; the loft's edges: "
                 f"{[n for n in names if any(p in n for p in LOFT)][:40]}")
    return chain


def rounded(cli, work, design, label, edges, radius):
    case = f"{label} {radius:g} mm"
    steps = [{"cmd": "add_feature", "uid": "F5447",
              "def": {"type": "fillet", "body": BODY, "edges": edges, "radius": radius}}]
    _, feature = run(cli, work, case.replace(" ", "-"), design, steps,
                     query={"query": "feature", "uid": "F5447"})
    check(isinstance(feature, dict), f"{case}: the feature query gave {feature!r}")
    status = feature.get("status")
    if status in ("ok", "warning"):
        print(f"ok   {case}: the chain of {len(edges)} edges rounded ({status})")
        return
    errors = [n for n in feature.get("notices") or [] if n.get("level") == "error"]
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
        # along it; where the face is narrower than the rounding all along
        # the edge (the reach there is the radius itself), the edge is the
        # place, and then one face only is named.
        check("point" in kinds or not more,
              f"{case}: several faces named narrow, but no place of the edge painted: {message!r} {places}")
        if radius <= 1.0 and more:
            check(int(more.group(1)) + 1 <= MOST_FACES_AT_1,
                  f"{case}: {int(more.group(1)) + 1} faces named narrow for a rounding of 1 mm: {message!r}")
    print(f"ok   {case}: refused in words: {message}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    for design_id, label, radii in DESIGNS:
        work = os.path.join(args.work, design_id)
        design = find_design(work, FOLDER, SKIP, ids=(design_id,))
        if design is None:
            return 0
        edges = chain_edges(args.cli, work, design, label)
        print(f"{label}: {len(edges)} edges between the loft and the cylinder")
        for radius in radii:
            rounded(args.cli, work, design, label, edges, radius)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

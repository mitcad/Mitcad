# SPDX-License-Identifier: MIT
"""Fillets with a tangent chain on a reported design whose body has a face
with no normal at an edge's end (mitcad#5921, MitCad Cloud report #2276;
never committed).

The design lies in `cloud-2276/` under MITCAD_MITCAD_REPORTED, found by its
content id (DESIGN; the report's archive ARCHIVE holds the same design). At
the end of its timeline (after its nine fillets and two holes) the
reporter rounded one edge (PICK) with 2 mm, Tangent Chain on and Rolling
Ball corners.

Before mitcad#5921 the tangent chain rule met a face with no normal at an
edge's end and its error ("a face has no normal at an edge") ended the
body's tangent chain query (the hover's), the Fillet panel's preview and
the fillet. The reporter's first session is run: in one opening the hover's
queries (the body's chains and the pick's chain, answered without an error,
the pick in its own chain) and the pick's preview as the Fillet panel asks
it; in a second the fillet added (OK). Neither may report the normal's
error, and the preview and the fillet agree.

The pick's edge runs along the slanted side at the slot's ceiling
(Extrude4's top face). At the one end it runs on tangentially along
Fillet8's rounding of the boss's foot (Extrude7), which narrows to a point
where the boss touches that side; at the other it ends in a point where
Fillet3's rounding of the corner beyond takes its place, tangent to the side
and to the ceiling's bend. The geometry kernel has no corner for such an
end, and the fillet was refused as wider than the ceiling until mitcad#6050:
the ball rolls on past the point along the side and the bend until Fillet3's
corner face is as wide as it is. So the pick is rounded at 2 mm (a face of
the fillet named after it, no notice in its place), with the volume and the
faces of EXPECTED.

Fillet8 itself is checked on the way (mitcad#7535): the boss's foot, its edge
cut by the boss's seam near one of the arm's walls, ends alike at both walls,
and leaves the arm's underside, the boss's end and the rounding one face each
(WHOLE_FACES, FOOT_ROUNDING).

Skipped when the folder or the design is not there.

  python3 fillet-undefined-normal-chain-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import reported_designs  # noqa: E402
from reported_designs import check, fail, find_design, run  # noqa: E402

# The fillets' trace (MITCAD_DRESSUP_TRACE, which the ctest sets): its lines
# with why a way was refused are printed with each run.
reported_designs.TRACED_STEPS += ("dressup-trace: ",)

FOLDER = "cloud-2276"
SKIP = "fillet undefined normal chain reported: skipped"
DESIGN = "a3c8064e"
ARCHIVE = "e1860098"
BODY = "F3.b0"
UID = "F5921"
RADIUS = 2.0
END_FACE = "F4:end(r{c1[c15,c4+c24],c15[c16+c24,c1],c24[c15+c16,c1+c4]})"
PICK = "E{F3:side(c15[c26,c14])|F7:side(c3[c2,c4])}"
# The arm's underside (the slot's ceiling) and the end of the boss under it,
# after Fillet8's rounding of the boss's foot: one face each (mitcad#7535).
# The rounding's end at one of the walls left a flap beside the boss before,
# and with it a second piece of either and of the rounding (0.270, 0.417 and
# 1.455 mm2).
WHOLE_FACES = ("F7:side(c3[c2,c4])", "F13:end(r{c10})")
FOOT_ROUNDING = "F21:fillet("
SIX = [
    PICK,
    "E{F4:side(c3[c4+c16,c2])|F9:side(c3[c2,c4])}",
    "E{" + END_FACE + "|F4:side(c1[c2,c15])}",
    "E{F14:fillet(E{F3:side(c15[c26,c14])|F4:side(c1[c2,c15])})|" + END_FACE + "}",
    "E{F3:side(c15[c26,c14])|" + END_FACE + "}",
    "E{F3:side(c13[c14,c26])|" + END_FACE + "}",
]
NORMAL_ERROR = "no normal"
# (name, edges, whether every edge must be rounded; else one may be named in
# a notice)
CASES = (("the single pick", [PICK], True),
         ("the five edges beside the pick", SIX[1:], False),
         ("the six edges", SIX, True))
# By case: the volume the fillet takes away (mm3) and the body's faces after
# it; the volume within VOLUME_NEAR. The pick's was worked out apart from the
# program, by summing what lies between the ball's path and the walls, the
# ceiling, the boss's foot and the earlier rounding: 16.010 along the ceiling,
# 2.311 along the boss's foot and 2.401 past the point on the bend; 20.7214 in
# all, 20.721398 measured. The five other edges take 159.062 (built before
# mitcad#6050 already) and lie clear of it. The pick adds a face on each of
# those three stretches. (Three faces less since mitcad#7535: the flap's piece
# of the ceiling, of the boss's end and of the foot's rounding.)
EXPECTED = {"the single pick": (20.7214, 53), "the six edges": (179.7836, 63)}
VOLUME_NEAR = 0.01


def definition(edges):
    """The Fillet panel's definition: one set, constant 2 mm, Tangent Chain
    on, Rolling Ball corners."""
    return {"type": "fillet", "body": BODY, "rolling_ball_corners": True,
            "sets": [{"edges": edges, "size": {"type": "constant", "radius": RADIUS}, "tangent_chain": True}]}


def slug(case, step):
    return f"{case}-{step}".replace(" ", "-")


def body_volume(bodies, case):
    found = [b for b in bodies or [] if b.get("uid") == BODY]
    check(len(found) == 1 and found[0].get("volume") is not None, f"{case}: no volume of {BODY} in {bodies!r}")
    return float(found[0]["volume"])


def notices_of(answer):
    return [n for n in answer.get("notices") or [] if isinstance(n, dict)]


def said_of(answer):
    return [str(n.get("message") or "") for n in notices_of(answer)] + [str(answer.get("error") or "")]


def check_no_normal_error(case, what, answer):
    said = said_of(answer)
    check(not any(NORMAL_ERROR in s for s in said), f"{case}: the {what} reports the normal's error: {said}")


def check_rounded(case, edges, feature, faces, every):
    names = [n for f in faces or [] for n in f.get("names", [])]
    placed = {p.get("name") for n in notices_of(feature) for p in n.get("places") or [] if isinstance(p, dict)}
    for edge in edges:
        rounded = any(f"{UID}:fillet({edge})" in n for n in names)
        check(rounded or (edge in placed and not every),
              f"{case}: the edge {edge} is not rounded{'' if every else ' nor named in a notice'}: "
              f"{notices_of(feature)}")
        if not rounded:
            print(f"     {case}: {edge} left sharp, said in a notice")


def check_whole_faces(faces):
    """The faces of WHOLE_FACES and the foot's rounding are in one piece each
    on the design's body."""
    names = [n for f in faces or [] for n in f.get("names", [])]
    for whole in WHOLE_FACES:
        pieces = [n for n in names if n.startswith(whole + "#")]
        check(names.count(whole) == 1 and not pieces,
              f"the face {whole} is not one face on the design's body: {names.count(whole)} by that name, {pieces}")
    foot = [f.get("names") for f in faces or [] if any(n.startswith(FOOT_ROUNDING) for n in f.get("names", []))]
    check(len(foot) == 1, f"the rounding of the boss's foot is {len(foot)} faces, not one: {foot}")
    print(f"ok   Fillet8: the ceiling, the boss's end and the rounding one face each, {len(faces)} faces")


def check_preview(case, preview):
    """The preview as the panel shows it: built, without the normal's
    error."""
    check(isinstance(preview, dict), f"{case}: the preview answered {preview!r}")
    check_no_normal_error(case, "preview", preview)
    shown = preview.get("status")
    check(shown in ("ok", "warning"), f"{case}: the preview failed ({shown}): {preview.get('error')} {notices_of(preview)}")
    print(f"ok   {case}: preview built ({shown})")


def check_added(cli, work, design, case, edges, every, before, preview):
    """The fillet added (OK) and the design saved: rounded as EXPECTED and
    of the status of the `preview` (None when it was not asked); returns the saved design, the fillet's status and the
    body's volume."""
    saved = os.path.join(work, slug(case, "saved") + ".mitcad")
    _, (feature, faces, bodies) = run(
        cli, work, slug(case, "added"), design,
        [{"cmd": "add_feature", "uid": UID, "def": definition(edges)}],
        query=[{"query": "feature", "uid": UID}, {"query": "faces", "body": BODY},
               {"query": "bodies", "volumes": True}],
        save=saved)
    check(isinstance(feature, dict), f"{case}: the feature query answered {feature!r}")
    check_no_normal_error(case, "fillet", feature)
    status = feature.get("status")
    check(status in ("ok", "warning"),
          f"{case}: {'the preview built but ' if preview else ''}the fillet failed ({status}): "
          f"{feature.get('error')} {notices_of(feature)}")
    check(preview is None or status == preview.get("status"), f"{case}: the preview is {(preview or {}).get('status')}, the fillet {status}")
    volume = body_volume(bodies, case)
    print(f"     {case}: {before - volume:.6f} mm3 taken away, {len(faces or [])} faces")
    for n in notices_of(feature):
        print(f"     notice ({n.get('level')}): {n.get('message')}")
    check_rounded(case, edges, feature, faces, every)
    if case in EXPECTED:
        taken, count = EXPECTED[case]
        check(abs(before - volume - taken) <= VOLUME_NEAR,
              f"{case}: the fillet takes {before - volume:.6f} mm3 away, not {taken}")
        check(len(faces or []) == count, f"{case}: the body has {len(faces or [])} faces, not {count}")
    print(f"ok   {case}: the fillet built ({status}), volume {volume:.4f} mm3")
    return saved, status, volume


def first_session(args):
    """The reporter's first session: in one opening of the design
    (mitcad#6054) the pick previewed as the panel does and the hover's
    queries, which are asked after the preview is cleared; in a second the
    fillet added, its volume and faces as EXPECTED."""
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    case, edges, every = CASES[0]
    preview, (chains, own, bodies, faces) = run(
        args.cli, args.work, "first-session", design, [],
        preview={"cmd": "add_feature", "def": definition(edges)},
        query=[{"query": "tangent_chains", "body": BODY},
               {"query": "tangent_chains", "body": BODY, "edge": PICK},
               {"query": "bodies", "volumes": True},
               {"query": "faces", "body": BODY}])
    check_whole_faces(faces)
    check(isinstance(chains, dict) and chains.get("chains"), f"the body's tangent chains answered {chains!r}")
    check(isinstance(own, dict) and PICK in (own.get("chain") or []),
          f"the pick's tangent chain answered {own!r}")
    print(f"ok   hover: {len(chains['chains'])} chains on the body, the pick's of {len(own['chain'])} edges")
    check_preview(case, preview)
    check_added(args.cli, args.work, design, case, edges, every, body_volume(bodies, case), preview)
    return 0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    return first_session(parser.parse_args())


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

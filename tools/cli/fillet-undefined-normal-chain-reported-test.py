# SPDX-License-Identifier: MIT
"""Fillets with a tangent chain on a reported design whose body has a face
with no normal at an edge's end (mitcad#5921, MitCad Cloud report #2276;
never committed).

The design lies in `cloud-2276/` under MITCAD_MITCAD_REPORTED, found by its
content id (DESIGN; the report's archive ARCHIVE holds the same design). At
the end of its timeline (after its nine fillets and two holes) the
reporter rounded, with 2 mm, Tangent Chain on and Rolling Ball corners:

- the single pick (PICK, the first session's), and
- the six edges of the second session in their order (SIX: the pick, an
  edge between two extrusions' sides, and four edges on an end face, one
  of them against an earlier rounding).

Before mitcad#5921 the tangent chain rule met a face with no normal at an
edge's end and its error ("a face has no normal at an edge") ended the
body's tangent chain query (the hover's), the Fillet panel's preview and
the fillet. The hover's queries are asked once (the body's chains and the
pick's chain, answered without an error, the pick in its own chain); every
case then asks the preview as the Fillet panel asks it, the fillet added (OK) and the
design saved and opened again; none may report the normal's error, and the
preview, the fillet and the fillet opened again agree.

The pick's edge runs along the slanted side at the slot's ceiling
(Extrude4's top face). At the one end it runs on tangentially along
Fillet8's rounding of the boss's foot (Extrude7), which narrows to a point
where the boss touches that side; at the other it ends in a point where
Fillet3's rounding of the corner beyond takes its place, tangent to the side
and to the ceiling's bend. The geometry kernel has no corner for such an
end, and the fillet was refused as wider than the ceiling until mitcad#6050:
the ball rolls on past the point along the side and the bend until Fillet3's
corner face is as wide as it is. So:

- the single pick and the six edges: built at 2 mm, every edge rounded (a
  face of the fillet named after it, no notice in its place), the volume
  and the faces of EXPECTED;
- the five other edges of the second session (SIX without the pick): each
  rounded or named in a notice (no silent omission);
- in every case the preview is built, and the design opened again holds the
  same fillet and volume.

Each case's outcome is printed. Skipped when the folder or the design is
not there.

All of that opens and computes the design ten times over, some 500 s, so it
runs twice a day (`--part whole`, mitcad#6054). `--part session` is the
reporter's first session: the hover's queries and the pick's preview, as the
Fillet panel asks them, in one opening, and the pick's fillet added in a
second, expected as above.

  python3 fillet-undefined-normal-chain-reported-test.py --cli <mitcad-cli> --work <folder>
      [--part whole|session]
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
PICK = "E{F3:side(c15[c26,c14])|F7:side(c3[c2,c4])#0}"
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
# those three stretches.
EXPECTED = {"the single pick": (20.7214, 56), "the six edges": (179.7836, 66)}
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


def check_hover(cli, work, design):
    """The hover's queries (the same for every case: asked once); returns
    the body's volume before the fillet."""
    case = "every case"
    _, (chains, own, bodies) = run(cli, work, "hover", design, [], query=[
        {"query": "tangent_chains", "body": BODY},
        {"query": "tangent_chains", "body": BODY, "edge": PICK},
        {"query": "bodies", "volumes": True}])
    check(isinstance(chains, dict) and isinstance(chains.get("chains"), list),
          f"{case}: the body's tangent chains answered {chains!r}")
    check(isinstance(own, dict) and PICK in (own.get("chain") or []),
          f"{case}: the pick's tangent chain answered {own!r}")
    print(f"ok   {case}: hover: {len(chains['chains'])} chains on the body, the pick's of {len(own['chain'])} edges")
    return body_volume(bodies, case)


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


def check_preview(case, preview):
    """The preview as the panel shows it: built, without the normal's
    error."""
    check(isinstance(preview, dict), f"{case}: the preview answered {preview!r}")
    check_no_normal_error(case, "preview", preview)
    shown = preview.get("status")
    check(shown in ("ok", "warning"), f"{case}: the preview failed ({shown}): {preview.get('error')} {notices_of(preview)}")
    print(f"ok   {case}: preview built ({shown})")


def check_case(cli, work, design, case, edges, every, before):
    # (A preview's command takes no uid: the panel previews the definition.)
    preview, _ = run(cli, work, slug(case, "preview"), design, [],
                     preview={"cmd": "add_feature", "def": definition(edges)})
    check_preview(case, preview)
    saved, status, volume = check_added(cli, work, design, case, edges, every, before, preview)

    _, (again, bodies_again) = run(cli, work, slug(case, "reopened"), saved, [], query=[
        {"query": "feature", "uid": UID}, {"query": "bodies", "volumes": True}])
    check(isinstance(again, dict) and again.get("status") == status,
          f"{case}: opened again, the fillet is {again.get('status') if isinstance(again, dict) else again!r}, "
          f"not {status}")
    check_no_normal_error(case, "fillet opened again", again)
    reopened = body_volume(bodies_again, case)
    check(abs(reopened - volume) <= 1.0e-6 * max(1.0, abs(volume)),
          f"{case}: opened again, the body's volume is {reopened:.6f}, not {volume:.6f}")
    print(f"ok   {case}: opened again, the same fillet")


def check_added(cli, work, design, case, edges, every, before, preview):
    """The fillet added (OK) and the design saved: rounded as EXPECTED and
    as the preview; returns the saved design, the fillet's status and the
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
          f"{case}: the preview built but the fillet failed ({status}): {feature.get('error')} {notices_of(feature)}")
    check(status == preview.get("status"), f"{case}: the preview is {preview.get('status')}, the fillet {status}")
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
    preview, (chains, own, bodies) = run(
        args.cli, args.work, "first-session", design, [],
        preview={"cmd": "add_feature", "def": definition(edges)},
        query=[{"query": "tangent_chains", "body": BODY},
               {"query": "tangent_chains", "body": BODY, "edge": PICK},
               {"query": "bodies", "volumes": True}])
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
    parser.add_argument("--part", choices=("whole", "session"), default="whole")
    args = parser.parse_args()
    if args.part == "session":
        return first_session(args)
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    before = check_hover(args.cli, args.work, design)
    for case, edges, every in CASES:
        check_case(args.cli, args.work, design, case, edges, every, before)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

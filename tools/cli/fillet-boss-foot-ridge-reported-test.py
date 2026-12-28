# SPDX-License-Identifier: MIT
"""A 2 mm rounding of a boss's foot across the ridge of a symmetric draft
(mitcad#6953, MitCad Cloud report #2525; never committed).

The design lies in `cloud-2525/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's. Its base (Extrude1, 12 mm) carries a boss of 40 mm (Extrude2);
Draft1 drafts the base's top 3 degrees about the XZ plane, Symmetric with
Move Parting Line: a roof whose ridge runs along x at y = 0, its ends kept at
y = +-44. The boss stands across the ridge, so its foot is two arcs that meet
at the ridge's ends, where the seam of the boss's cylinder starts too. Draft2,
of the flange about the YZ plane, Symmetric too, cuts the whole body there and
leaves each arc in two edges that meet at x = 0: four edges, as many as the
reporter selected. The reporter's Fillet of them with 2 mm failed ("would
leave the body open"). Fillet1 (F11, 2 mm) rounds the other boss's foot on
the flange, whose ridge Draft2 made, and the step between the two bosses.

One mitcad-cli run on the design:

- the foot's edges are the four between the boss's side and the base's
  drafted top, two on each slope, a quarter of the foot each;
- a Fillet of all four with 2 mm, as reported, builds (status ok), and the
  body is one valid solid;
- it adds the volume between the foot and the ball that rolls round it: along
  one slope, over the ridge touching it and the boss, and along the other
  (`rounding_volume`, integrated here);
- Fillet1 stays ok.

Skipped when the folder or the design is not there.

  python3 fillet-boss-foot-ridge-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, run

FOLDER = "cloud-2525"
DESIGN = "caa9e4ce"  # the design in the report's archive
ARCHIVE = "9d4a4929"  # the report's archive
SKIP = "fillet boss foot ridge reported: skipped"

BODY = "F2.b0"
BOSS = "F3:side(c22)"  # Extrude2's side
TOP = "F2:end("  # the base's top, drafted by Draft1
FILLET1 = "F11"
FILLET = "F6953"
BOSS_RADIUS = 20.0
RADIUS = 2.0
DRAFT = math.radians(3.0)
VOLUME_WITHIN = 0.05  # mm3

# Gauss's points and weights on (-1, 1).
GAUSS = ((-0.9061798459386640, 0.2369268850561891), (-0.5384693101056831, 0.4786286704993665),
         (0.0, 0.5688888888888889), (0.5384693101056831, 0.4786286704993665),
         (0.9061798459386640, 0.2369268850561891))


def centre_height(y, r, draft):
    """The height over the ridge of the ball's centre at `y` from it: r off
    the slope, or over the ridge itself where the ball rests on that."""
    if abs(y) >= r * math.sin(draft):
        return r / math.cos(draft) - abs(y) * math.tan(draft)
    return math.sqrt(r * r - y * y)


def underside(d, a, boss, r, draft):
    """The lowest point over (d, a) (polar, about the boss's axis) of the
    balls that touch the boss and the roof; their centres lie boss + r from
    the axis."""
    x, y = d * math.cos(a), d * math.sin(a)

    def at(b):
        cx, cy = (boss + r) * math.cos(b), (boss + r) * math.sin(b)
        inside = r * r - (cx - x) ** 2 - (cy - y) ** 2
        return centre_height(cy, r, draft) - math.sqrt(inside) if inside > 0.0 else 1.0 + r - inside

    step = r / (boss + r) / 30.0
    best = min((a + i * step for i in range(-30, 31)), key=at)
    low, high = best - step, best + step
    golden = (math.sqrt(5.0) - 1.0) / 2.0
    for _ in range(40):
        one, two = high - golden * (high - low), low + golden * (high - low)
        if at(one) < at(two):
            high = two
        else:
            low = one
    return at(0.5 * (low + high))


def reach(a, boss, r, draft):
    """How far from the boss's axis the ball touches the roof at the angle a:
    straight under its centre on the ridge, uphill of it on a slope."""

    def contact(b):
        x, y = (boss + r) * math.cos(b), (boss + r) * math.sin(b)
        return x, max(y - r * math.sin(draft), 0.0)

    low, high = a, min(a + 2.0 * r / (boss + r), 0.5 * math.pi)
    for _ in range(60):
        middle = 0.5 * (low + high)
        x, y = contact(middle)
        if math.atan2(y, x) < a:
            low = middle
        else:
            high = middle
    return math.hypot(*contact(0.5 * (low + high)))


def rounding_volume(boss, r, draft):
    """The volume between the boss, the roof and the ball's underside, up to
    where the ball touches the roof."""
    turn = r * math.sin(draft) / (boss + r)  # the ball rests on the ridge up to here
    cuts = sorted({0.0, 0.5 * turn, turn, 2.0 * turn, r / (boss + r), 0.4, 0.9, 0.5 * math.pi})
    total = 0.0
    for a0, a1 in zip(cuts, cuts[1:]):
        for ga, wa in GAUSS:
            a = 0.5 * (a0 + a1) + 0.5 * (a1 - a0) * ga
            wide = reach(a, boss, r, draft) - boss
            # d = boss + wide s^2: the underside is steep beside the boss.
            for k in range(8):
                for gs, ws in GAUSS:
                    s = (k + 0.5 + 0.5 * gs) / 8.0
                    d = boss + wide * s * s
                    height = underside(d, a, boss, r, draft) + d * math.sin(a) * math.tan(draft)
                    total += max(height, 0.0) * d * 2.0 * wide * s * ws / 16.0 * wa * 0.5 * (a1 - a0)
    return 4.0 * total


def items(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def volume(case, answer):
    found = [b for b in items(answer, "bodies") if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: no body {BODY} in {str(answer)[:600]}")
    check(found[0].get("kind") == "solid", f"{case}: {BODY} is {found[0].get('kind')}, not a solid")
    return float(found[0]["volume"])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0

    bodies = {"query": "bodies", "properties": True}
    _, answers = run(options.cli, work, "as stored", design, [], query=[{"query": "edges", "body": BODY}, bodies])
    arcs = [e for e in items(answers[0], "edges") if BOSS in e.get("name", "") and TOP in e.get("name", "")]
    foot = [e["name"] for e in arcs]
    check(len(foot) == 4, f"the boss's foot is {foot}, not four edges")
    # (An ellipse on a slope: no shorter than the boss's circle, and longer
    # by less than the slope is than its floor plan.)
    quarter = 0.5 * math.pi * BOSS_RADIUS
    for arc in arcs:
        check(quarter < arc["length"] < quarter / math.cos(DRAFT),
              f"{arc['name']} is {arc['length']} mm long, not a quarter of the boss's foot ({quarter} mm)")
    before = volume("as stored", answers[1])
    print(f"ok   the boss's foot: {foot}")

    step = {"cmd": "add_feature", "uid": FILLET, "def": {
        "type": "fillet", "body": BODY, "rolling_ball_corners": True,
        "sets": [{"edges": foot, "tangent_chain": True, "size": {"type": "constant", "radius": RADIUS}}]}}
    _, answers = run(options.cli, work, "rounded", design, [step],
                     query=[{"query": "feature", "uid": FILLET}, {"query": "feature", "uid": FILLET1},
                            {"query": "check_geometry", "bodies": [BODY], "intersections": False}, bodies])
    check(answers[0].get("status") == "ok", f"the foot's rounding did not build: {answers[0]}")
    check(answers[1].get("status") == "ok", f"Fillet1 is {answers[1]}")
    checked = answers[2].get("bodies", [])
    check(len(checked) == 1 and checked[0].get("valid") is True,
          f"the rounded body is not valid: {checked} {str(answers[2].get('findings'))[:600]}")
    added = volume("rounded", answers[3]) - before
    wanted = rounding_volume(BOSS_RADIUS, RADIUS, DRAFT)
    print(f"     {added:.5f} mm3 added, {wanted:.5f} wanted")
    check(abs(added - wanted) <= VOLUME_WITHIN, f"the rounding adds {added} mm3, not {wanted}")
    print("ok   the foot rounded with 2 mm across the ridge: one valid solid, the ball's volume")
    return 0


if __name__ == "__main__":
    sys.exit(main())

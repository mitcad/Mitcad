# SPDX-License-Identifier: MIT
"""A Combine Join that fuses one tool and leaves ribs apart (mitcad#5701,
GitHub #1786; the design is never committed), with the real kernel.

The design is the reporter's `.mitcad` in `github-1786/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its archive's): a
funnel lofted from a circle of diameter 18 at z = 0 to one of diameter 80
at z = 50 with a spout of 40 below it, shelled 1 mm inside with both ends
open (F4.b0); four triangular ribs 0.8 thick in the planes through the
axis (Extrude3 and Extrude4, symmetric 0.4: F10.b0, F10.b1, F12.b0,
F12.b1), each with an edge on the funnel's outer wall and one on the
spout's; a tab at the rim, extruded 1.5 into the wall with its inner face
offset by 0.70 (F14.b0). The design's join tolerance is 0.01 mm.
Combine1 (F18) joins F4.b0 with F10.b1, F12.b0, F12.b1 and F14.b0; F10.b0
was not picked.

What the test records and checks:

- saved: F4.b0, F10.b0 and Combine1's three pieces F18.b0..b2 are each one
  valid closed solid (no finding of the kernel's checker that makes a solid
  invalid, no opening); each piece holds 124 mm3 (a triangle of 155 mm2
  times 0.8, the rib whole); no two hold material in common; each piece and
  F10.b0 touch F4.b0 (within 0.001 mm): the ribs stand on the wall along a
  line, their faces through the wall's line tangent to it.
- before the combine (Combine1 deleted): the six bodies valid and closed;
  the tab shares material with the funnel (a true overlap), the ribs share
  none and touch it along a line.
- the saved selection replayed (four tools): the preview is ok and says
  that 3 tool bodies touch the target only along an edge, a line or at a
  point, with 3 places; applied: F4.b0 and three pieces of 124 mm3, F4.b0's
  volume the funnel's and the tab's less what they share (nothing lost),
  each body valid and closed; a recompute and a reopening keep the bodies
  and their volumes; Undo brings the six bodies back.
- the five ribs and tab picked: 4 tool bodies said, four pieces.
- the four ribs alone (nothing fuses): 4 tool bodies said to touch only
  along an edge, a line or at a point, not as bodies that do not touch.
- the tab alone (fully joined): one valid closed solid, nothing said.
- an overlapping control: F12.b0 moved 0.3 mm towards the axis, so that it
  reaches into the wall, joined alone: one valid closed solid, nothing said.
- a disjoint control: F12.b0 moved 20 mm away from the axis and joined with
  the tab: the tab fuses, and the rib is said not to touch.

Skipped when the folder or the design is not there.

  python3 combine-partial-join-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, run

FOLDER = "github-1786"
IDS = ("56d3b61d", "a66d31a1")  # the design, the reporter's archive
SKIP = "combine partial join reported: skipped"

TARGET = "F4.b0"
UNPICKED = "F10.b0"
RIBS = ["F10.b1", "F12.b0", "F12.b1"]
TAB = "F14.b0"
SAVED_TOOLS = RIBS + [TAB]
COMBINE = "F18"
PIECES = ["F18.b0", "F18.b1", "F18.b2"]
NEW = "F900"  # the replayed combine (the design's own end at F18)
MOVE = "F901"

RIB = 0.8 * 155.0  # mm3: a rib whole
UNPICKED_RIB = 0.8 * 150.35  # its triangle's corner a little lower
VOLUME = 0.01  # mm3
CONTACT = 1e-3  # mm: touching
COMMON = 1e-6  # mm3: material in common
NOTHING_LOST = 1e-4  # relative


def touching_message(count):
    """The model's remark (core/model/src/features/combine.rs,
    `left_apart_message`)."""
    if count == 1:
        return ("A tool body touches the target body only along an edge, a line or at a point, so it stays a "
                "separate body: bodies join only where they overlap or share a face. Make it overlap the target "
                "body a little to join it.")
    return (f"{count} tool bodies touch the target body only along an edge, a line or at a point, so they stay "
            "separate bodies: bodies join only where they overlap or share a face. Make them overlap the target "
            "body a little to join them.")


NOT_TOUCHING_ONE = ("A tool body does not touch the target body, so it stays a separate body. Move it onto the "
                    "target body to join it, or leave it out of the tools.")


def join(tools):
    return {"type": "combine", "target": TARGET, "tools": tools, "operation": "join"}


BODIES = {"query": "bodies", "properties": True}


def bodies_of(case, answer):
    found = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    check(isinstance(found, list), f"{case}: the bodies query answered {str(answer)[:400]}")
    out = {}
    for body in found:
        props = body.get("properties") or {}
        out[body.get("uid")] = {
            "volume": body.get("volume", props.get("volume")),
            "center": body.get("center", props.get("center")),
        }
    return out


def geometry(uids):
    return {"query": "check_geometry", "bodies": uids, "intersections": False}


def check_closed(case, answer, uids):
    """Each body one valid closed solid: the kernel's checker valid, a
    solid, no finding that makes it invalid (an opening among them)."""
    check(isinstance(answer, dict), f"{case}: check_geometry answered {str(answer)[:400]}")
    results = {b.get("body"): b for b in answer.get("bodies") or []}
    for uid in uids:
        body = results.get(uid)
        check(body is not None, f"{case}: {uid} not checked: {str(answer)[:400]}")
        check(body.get("kind") == "solid", f"{case}: {uid} is no solid: {body}")
        check(body.get("valid") is True, f"{case}: {uid} is not valid: {body}")
    bad = [f for f in answer.get("findings") or []
           if f.get("body") in uids and (f.get("severity") == "invalid" or f.get("kind") == "opening")]
    check(not bad, f"{case}: findings that make a solid invalid or open: {str(bad)[:800]}")


def interference(uids):
    return {"query": "interference", "bodies": uids, "min_volume": COMMON}


def common_of(answer, a, b):
    for pair in (answer or {}).get("pairs") or []:
        if {pair.get("a"), pair.get("b")} == {a, b}:
            return float(pair.get("volume") or 0.0)
    return 0.0


def measure(a, b):
    return {"query": "measure", "a": {"body": a}, "b": {"body": b}}


def distance_of(case, answer):
    between = (answer or {}).get("between") if isinstance(answer, dict) else None
    check(isinstance(between, dict), f"{case}: measure answered {str(answer)[:400]}")
    return float(between.get("distance")), bool(between.get("inside"))


def remark_places(preview, message):
    for notice in preview.get("notices") or []:
        if notice.get("message") == message:
            return notice.get("places") or []
    return []


def check_volume(case, bodies, uid, expected, slack=VOLUME):
    volume = (bodies.get(uid) or {}).get("volume")
    check(isinstance(volume, (int, float)), f"{case}: {uid} has no volume: {bodies.get(uid)}")
    check(abs(volume - expected) <= slack, f"{case}: {uid} holds {volume:.4f} mm3, not {expected:.4f}")
    return volume


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, work = args.cli, args.work
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return

    # The design as saved.
    saved = [TARGET, UNPICKED] + PIECES
    _, answers = run(cli, work, "saved", design, [],
                     query=[BODIES, geometry(saved), interference(saved)]
                     + [measure(p, TARGET) for p in PIECES + [UNPICKED]])
    bodies, checked, common = answers[0], answers[1], answers[2]
    bodies = bodies_of("saved", bodies)
    for uid in saved:
        check(uid in bodies, f"saved: no body {uid}: {sorted(bodies)}")
    check_closed("saved", checked, saved)
    for uid in PIECES:
        check_volume("saved", bodies, uid, RIB)
    check(not (common or {}).get("pairs"), f"saved: bodies share material: {common}")
    for uid, answer in zip(PIECES + [UNPICKED], answers[3:]):
        gap, inside = distance_of(f"saved {uid}", answer)
        check(gap <= CONTACT and not inside, f"saved: {uid} is {gap:.6f} mm from {TARGET} (inside {inside})")
        print(f"ok   saved: {uid} holds {bodies[uid]['volume']:.4f} mm3, touches {TARGET} ({gap:.2e} mm), "
              f"shares no material")
    print(f"ok   saved: {TARGET} {bodies[TARGET]['volume']:.4f} mm3; {len(saved)} valid closed solids")

    # Before the combine.
    before = [TARGET, UNPICKED] + SAVED_TOOLS
    undo_combine = [{"cmd": "delete_feature", "uid": COMBINE}]
    _, answers = run(cli, work, "before", design, undo_combine,
                     query=[BODIES, geometry(before), interference(before)]
                     + [measure(t, TARGET) for t in [UNPICKED] + RIBS])
    first = bodies_of("before", answers[0])
    check(sorted(u for u in first if u in before) == sorted(before), f"before: bodies {sorted(first)}")
    check_closed("before", answers[1], before)
    shared = common_of(answers[2], TARGET, TAB)
    check(shared > COMMON, f"before: the tab shares no material with the funnel: {answers[2]}")
    for rib in [UNPICKED] + RIBS:
        check(common_of(answers[2], TARGET, rib) == 0.0, f"before: {rib} shares material with {TARGET}")
    for rib, answer in zip([UNPICKED] + RIBS, answers[3:]):
        gap, _ = distance_of(f"before {rib}", answer)
        check(gap <= CONTACT, f"before: {rib} is {gap:.6f} mm from {TARGET}")
    for rib in RIBS:
        check_volume("before", first, rib, RIB)
    check_volume("before", first, UNPICKED, UNPICKED_RIB, 0.05)
    joined_volume = first[TARGET]["volume"] + first[TAB]["volume"] - shared
    print(f"ok   before: {TARGET} {first[TARGET]['volume']:.4f}, {TAB} {first[TAB]['volume']:.4f} mm3, "
          f"{shared:.4f} mm3 in common; the ribs share none and touch along a line")

    # The saved selection replayed: preview, apply, recompute, reopen, undo.
    add = undo_combine + [{"cmd": "add_feature", "uid": NEW, "def": join(SAVED_TOOLS)}]
    preview, _ = run(cli, work, "replay-preview", design, undo_combine,
                     preview={"cmd": "add_feature", "def": join(SAVED_TOOLS)})
    check(preview.get("status") == "ok", f"replay: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(3)], f"replay: the preview says {preview.get('remarks')}")
    places = remark_places(preview, touching_message(3))
    check(len(places) == 3, f"replay: the remark paints {len(places)} places, not 3: {places}")
    print("ok   replay: the preview says 3 tool bodies touch only along an edge, a line or at a point, 3 places")

    pieces = [f"{NEW}.b{k}" for k in range(3)]
    saved_copy = os.path.join(work, "replayed.mitcad")
    _, answers = run(cli, work, "replay", design, add,
                     query=[BODIES, geometry([TARGET] + pieces)], save=saved_copy)
    after = bodies_of("replay", answers[0])
    check(sorted(after) == sorted([TARGET, UNPICKED] + pieces), f"replay: bodies {sorted(after)}")
    check_closed("replay", answers[1], [TARGET] + pieces)
    for uid in pieces:
        check_volume("replay", after, uid, RIB)
    lost = abs(after[TARGET]["volume"] - joined_volume)
    check(lost <= NOTHING_LOST * joined_volume,
          f"replay: {TARGET} holds {after[TARGET]['volume']:.4f} mm3, not {joined_volume:.4f}")
    print(f"ok   replay: {TARGET} {after[TARGET]['volume']:.4f} mm3 (the funnel and the tab), three pieces of "
          f"{RIB:g} mm3, all valid and closed")

    _, answer = run(cli, work, "recompute", design, add + [{"cmd": "recompute", "all": True}], query=BODIES)
    again = bodies_of("recompute", answer)
    check(sorted(again) == sorted(after), f"recompute: bodies {sorted(again)}")
    for uid in after:
        check_volume("recompute", again, uid, after[uid]["volume"])
    _, answer = run(cli, work, "reopen", saved_copy, [], query=BODIES)
    reopened = bodies_of("reopen", answer)
    check(sorted(reopened) == sorted(after), f"reopen: bodies {sorted(reopened)}")
    for uid in after:
        check_volume("reopen", reopened, uid, after[uid]["volume"])
    _, answer = run(cli, work, "undo", design, add + [{"cmd": "undo"}], query=BODIES)
    undone = bodies_of("undo", answer)
    check(sorted(undone) == sorted(first), f"undo: bodies {sorted(undone)}, not {sorted(first)}")
    print("ok   replay: recompute and reopening keep the bodies, Undo brings the tools back")

    # Five tools (the rib not picked before among them).
    preview, _ = run(cli, work, "five-preview", design, undo_combine,
                     preview={"cmd": "add_feature", "def": join([UNPICKED] + SAVED_TOOLS)})
    check(preview.get("status") == "ok", f"five: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(4)], f"five: the preview says {preview.get('remarks')}")
    check(len(remark_places(preview, touching_message(4))) == 4, "five: not 4 places")
    print("ok   five tools: 4 tool bodies said, 4 places")

    # The ribs alone: nothing fuses, said as touching.
    preview, _ = run(cli, work, "ribs-preview", design, undo_combine,
                     preview={"cmd": "add_feature", "def": join([UNPICKED] + RIBS)})
    check(preview.get("status") == "ok", f"ribs: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(4)], f"ribs: the preview says {preview.get('remarks')}")
    print("ok   the ribs alone: 4 tool bodies said to touch only along an edge, a line or at a point")

    # The tab alone: fully joined.
    steps = undo_combine + [{"cmd": "add_feature", "uid": NEW, "def": join([TAB])}]
    preview, _ = run(cli, work, "tab-preview", design, undo_combine,
                     preview={"cmd": "add_feature", "def": join([TAB])})
    check(preview.get("status") == "ok" and not preview.get("remarks"), f"tab: the preview {str(preview)[:600]}")
    _, answers = run(cli, work, "tab", design, steps, query=[BODIES, geometry([TARGET])])
    tab = bodies_of("tab", answers[0])
    check(TAB not in tab and not any(u.startswith(f"{NEW}.") for u in tab), f"tab: bodies {sorted(tab)}")
    check_closed("tab", answers[1], [TARGET])
    check_volume("tab", tab, TARGET, joined_volume, NOTHING_LOST * joined_volume)
    print("ok   the tab alone: one valid closed solid, nothing said")

    # Overlapping and disjoint controls: F12.b0 moved along its centre's
    # direction from the axis.
    centre = first["F12.b0"]["center"]
    check(isinstance(centre, list) and len(centre) == 3, f"no centre of F12.b0: {first['F12.b0']}")
    radial = math.hypot(centre[0], centre[1])
    check(radial > 1.0, f"F12.b0's centre {centre} lies on the axis")
    unit = [centre[0] / radial, centre[1] / radial]

    def moved(distance):
        return {"cmd": "add_feature", "uid": MOVE,
                "def": {"type": "move", "bodies": ["F12.b0"],
                        "transform": {"type": "translate_xyz", "x": distance * unit[0],
                                      "y": distance * unit[1], "z": 0.0}}}

    inward = undo_combine + [moved(-0.3)]
    preview, _ = run(cli, work, "overlap-preview", design, inward,
                     preview={"cmd": "add_feature", "def": join(["F12.b0"])})
    check(preview.get("status") == "ok" and not preview.get("remarks"),
          f"overlap: the preview {str(preview)[:600]}")
    _, answers = run(cli, work, "overlap", design,
                     inward + [{"cmd": "add_feature", "uid": NEW, "def": join(["F12.b0"])}],
                     query=[BODIES, geometry([TARGET])])
    overlap = bodies_of("overlap", answers[0])
    check("F12.b0" not in overlap and not any(u.startswith(f"{NEW}.") for u in overlap),
          f"overlap: bodies {sorted(overlap)}")
    check_closed("overlap", answers[1], [TARGET])
    grown = overlap[TARGET]["volume"] - first[TARGET]["volume"]
    check(0.0 < grown < RIB, f"overlap: {TARGET} grew by {grown:.4f} mm3")
    print(f"ok   overlapping control: the rib 0.3 mm into the wall fuses ({grown:.4f} mm3 more), valid and closed")

    outward = undo_combine + [moved(20.0)]
    preview, _ = run(cli, work, "apart-preview", design, outward,
                     preview={"cmd": "add_feature", "def": join(["F12.b0", TAB])})
    check(preview.get("status") == "ok", f"apart: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [NOT_TOUCHING_ONE], f"apart: the preview says {preview.get('remarks')}")
    print("ok   disjoint control: the rib 20 mm away is said not to touch")


if __name__ == "__main__":
    main()

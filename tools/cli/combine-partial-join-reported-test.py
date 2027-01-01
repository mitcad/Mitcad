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

Three mitcad-cli runs: the opened design, with the boolean trace on; every
case on one opening, each taken back with `undo` (the replayed selection
last, saved after its Recompute All); the saved copy opened again.

Of the opened design it prints (mitcad#5717) the features that are not ok
or say something, the Combine always, and every body with its volume and
centre. Its Extrude1's join must be the exact join, not made again by
gluing (mitcad#5788: port patch 5788 keeps the section of the loft's side
and the spout's side on the circle where they meet). Where the geometry
kernel refused a feature, the design is opened once more with the operands
of each boolean kept as BREP files in the work folder's `boolean-dump/`,
each boolean's trace line printed, its retries and the stretched vertex's
place and tolerance. A saved piece that is not there fails with the
Combine's status, after the trace of its unions (which one was taken, and why
the exact one was not) and of each edge a sketch projects: whether its
body still has it after each feature from the one that makes the body to
the sketch, with the edges on its faces where it is first lost.

  python3 combine-partial-join-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import sys

from reported_designs import check, fail, find_design, load, run, run_cases, timed_run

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
TRACE_LINES = 60  # a traced run's kernel lines printed
UNION_LINES = 80  # lines of the Combine's unions printed when a piece is missing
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
TIMELINE = {"query": "timeline"}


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
    uncomputed = (answer or {}).get("uncomputed")
    check(not uncomputed, f"overlaps that could not be computed: {uncomputed}")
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


def ask(cli, work, case, design, steps, queries, env=None):
    """The answers of `queries` after `steps`, or None after a line that says
    why: a trace's run (mitcad#5717) never fails the test. With `env` the
    run's environment, its kernel trace lines printed."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5717: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, request in enumerate(queries):
        asked = os.path.join(work, f"{case}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(request, f, indent=1)
        answers.append(os.path.join(work, f"{case}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    done = timed_run(case, arguments, env=env)
    if env is not None:
        traced = [line.strip() for line in (done.stderr or "").splitlines() if line.startswith("boolean-trace:")]
        for line in traced[:TRACE_LINES]:
            print(f"trace {case}: {line[:600]}")
        if len(traced) > TRACE_LINES:
            print(f"trace {case}: ... {len(traced) - TRACE_LINES} more trace lines")
    if done.returncode != 0:
        said = (done.stderr or done.stdout or "").strip().splitlines()
        print(f"trace {case}: the run failed: {said[-1] if said else done.returncode}")
        return None
    return [load(path) for path in answers]


def edge_faces(name):
    """The two face names of an edge name `E{a|b}` (its number after it
    left out)."""
    if not name.startswith("E{"):
        return []
    parts, start, depth = [], 2, 0
    for k in range(2, len(name)):
        ch = name[k]
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            if depth == 0:
                parts.append(name[start:k])
                break
            depth -= 1
        elif ch == "|" and depth == 0:
            parts.append(name[start:k])
            start = k + 1
    return parts


def opened(cli, work, design):
    """The opened design, with MITCAD_BOOLEAN_TRACE and MITCAD_UNION_TRACE on:
    the answers of its timeline and its bodies, its bodies without the
    Combine, the boolean's trace lines and the whole standard error."""
    steps = [{"comment": "mitcad#5717: the opened design."}, {"query": TIMELINE}, {"query": BODIES},
             {"cmd": "delete_feature", "uid": COMBINE}, {"query": BODIES}]
    script = os.path.join(work, "opened-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    answers = os.path.join(work, "opened-answers.json")
    env = dict(os.environ, MITCAD_BOOLEAN_TRACE="1", MITCAD_UNION_TRACE="1")
    done = timed_run("opened", [cli, "run", script, "--open", design, "--answers", answers], env=env)
    traced = [line.strip() for line in (done.stderr or "").splitlines() if line.startswith("boolean-trace:")]
    if done.returncode != 0:
        said = [line for line in (done.stdout + done.stderr).splitlines()
                if not line.startswith(("boolean-trace:", "union-trace:"))]
        fail(f"opened: mitcad-cli run failed ({done.returncode}):\n" + "\n".join(said[-20:]))
    _, timeline, saved, _, before = load(answers)
    return timeline, saved, before, traced, done.timing


def print_opened(timeline, found):
    """What the opened design's features say and the bodies they leave
    (mitcad#5717): each feature that is not ok, says something or is the
    Combine, and every body with its volume and centre. Its features by
    uid."""
    features = timeline.get("features", []) if isinstance(timeline, dict) else timeline
    by_uid = {}
    for feature in features or []:
        by_uid[feature.get("uid")] = feature
        said = [n.get("message") for n in feature.get("notices") or []]
        if feature.get("status") == "ok" and not said and feature.get("uid") != COMBINE:
            continue
        print(f"trace timeline: {feature.get('uid')} {feature.get('name')}: {feature.get('status')}"
              f"{', error ' + str(feature.get('error')) if feature.get('error') else ''}"
              f"{'; ' + ' | '.join(str(s) for s in said) if said else ''}")
    for uid, body in sorted(bodies_of("opened", found).items()):
        volume, centre = body.get("volume"), body.get("center")
        where = ", ".join(f"{c:.3f}" for c in centre) if isinstance(centre, list) else centre
        print(f"trace bodies: {uid} {volume if volume is None else round(volume, 4)} mm3 at ({where})")
    return by_uid


def trace_projections(cli, work, design):
    """Where each edge a sketch of the design projects is lost
    (mitcad#5717): its body's edges asked at every timeline position from
    the feature that makes the body to the sketch, each projection's name
    found or not after each feature; at the first position without it, the
    edges now on its two faces (by their names), so the feature that renames
    or removes it shows in the check's log."""
    saved = load(design)
    features = saved.get("features", [])
    index = {f.get("uid"): k for k, f in enumerate(features)}
    wanted = []  # (sketch position, sketch name, projection number, body, edge name)
    for k, feature in enumerate(features):
        for n, projection in enumerate(feature.get("projections") or []):
            source, body = projection.get("source"), projection.get("body")
            if isinstance(source, str) and source.startswith("E{") and isinstance(body, str):
                wanted.append((k, feature.get("name"), n, body, source))
    if not wanted:
        return
    made = {body: index.get(body.split(".")[0], -1) for _, _, _, body, _ in wanted}
    first = min(made[body] for _, _, _, body, _ in wanted) + 1
    last = max(k for k, _, _, _, _ in wanted)
    found = {}  # (position, body) -> the body's edge names, None when not asked
    for position in range(max(first, 1), last + 1):
        bodies = sorted({b for k, _, _, b, _ in wanted if made[b] < position <= k})
        if not bodies:
            continue
        answers = ask(cli, work, f"trace-edges-{position}", design,
                      [{"cmd": "set_marker", "position": position}],
                      [{"query": "edges", "body": b} for b in bodies])
        for b, answer in zip(bodies, answers or [None] * len(bodies)):
            items = answer.get("edges", []) if isinstance(answer, dict) else answer
            found[(position, b)] = None if items is None else [e.get("name") for e in items]
    for k, sketch, n, body, source in wanted:
        steps, lost_at = [], None
        for position in range(made[body] + 1, k + 1):
            names = found.get((position, body))
            after = features[position - 1]
            state = "not asked" if names is None else "found" if source in names else "gone"
            steps.append(f"after {after.get('uid')} {after.get('name')}: {state}")
            if state == "gone" and lost_at is None:
                lost_at = (position, names)
        print(f"trace {sketch} projection {n} ({body}, {source}): {'; '.join(steps)}")
        if lost_at is not None:
            position, names = lost_at
            faces = edge_faces(source)
            near = [e for e in names if e and any(f and f in e for f in faces)]
            print(f"trace {sketch} projection {n}: after {features[position - 1].get('uid')}, the edges "
                  f"on its faces: {near[:8] if near else 'none (both faces renamed or gone)'}"
                  f"{f' and {len(near) - 8} more' if len(near) > 8 else ''}")


def print_combine_unions(said):
    """What the unions of the Combine's evaluations came to (W-505): the lines
    of MITCAD_UNION_TRACE among them, the exact union's verdict and that of
    each fuzzy value. When a fuzzy union within the join tolerance is taken,
    it closes the slits beside the ribs and joins them to the wall."""
    inside, traced = False, []
    for line in said.splitlines():
        if line.startswith("Timing evaluate "):
            inside = line.startswith(f"Timing evaluate {COMBINE} ") and line.rstrip().endswith(": started")
        elif inside and line.startswith("union-trace: "):
            traced.append(line.strip())
    for line in traced[:UNION_LINES]:
        print(f"trace {line[:300]}")
    if len(traced) > UNION_LINES:
        print(f"trace union-trace: ... {len(traced) - UNION_LINES} more lines")


def trace_kernel_refusal(cli, work, design, timeline):
    """The boolean trace of the design's first feature the geometry kernel
    refused (mitcad#5717: Extrude1's join of the spout onto the loft's
    start face was refused, a corner stretched far beyond the bodies'
    sizes, and every later feature on the funnel failed after it): the
    design opened again with MITCAD_BOOLEAN_TRACE, which prints a line per
    boolean (Extrude1's join is the design's first), its retries and the
    stretched vertex's tolerance and place, and MITCAD_BOOLEAN_DUMP, which
    keeps each boolean's operands and result as BREP files in the work
    folder to run the same operation again in the OCCT lab."""
    refused = [f for f in timeline.values() if "geometry kernel" in str(f.get("error") or "")]
    if not refused:
        return
    print(f"trace refused: {refused[0].get('uid')} {refused[0].get('name')}, its booleans traced")
    dump = os.path.join(work, "boolean-dump")
    os.makedirs(dump, exist_ok=True)
    env = dict(os.environ, MITCAD_BOOLEAN_TRACE="1", MITCAD_BOOLEAN_DUMP=dump)
    ask(cli, work, "trace-refused", design, [], [], env=env)
    dumped = sorted(name for name in os.listdir(dump) if name.endswith(".brep"))
    first = [name for name in dumped if "-1-" in name]
    print(f"trace refused: {len(dumped)} BREP files in {dump}; the first boolean's: {', '.join(first) or 'none'}")


def check_spout_join_exact(traced):
    """Which route built Extrude1, the spout's join onto the loft's start
    face (mitcad#5788): the first whole join's line of the opened design's
    boolean trace (Extrude1's join is the design's first
    boolean) printed and checked to be the exact join. Before port patch
    5788 the exact join's section of the loft's side and the spout's side
    ran across the circle where they meet (18 mm off it), a corner grew to
    13.9 mm, and the join was made again by gluing (mitcad#5717), its line
    saying `stretched exact join: glued`."""
    traced = [line for line in traced if line.startswith("boolean-trace: whole-join")]
    check(traced, "spout join: no join traced on opening")
    first = traced[0]
    print(f"spout join: {first[:600]}")
    glued = "stretched exact join: glued" in first or "glued join" in first
    stretched = "exact join's vertex stretched" in first
    route = "the glued join" if glued else "the exact join"
    print(f"spout join: Extrude1 built by {route}")
    check(not glued and not stretched,
          "spout join: Extrude1's join was not built by the exact join: its corner at the loft's seam "
          "was stretched and the join glued")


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

    # What the opened design's features say and its bodies, before anything
    # that needs the Combine's pieces; where the edges Sketch5 projects are
    # lost when one is missing (mitcad#5717).
    timeline, listed, before_listed, traced, said = opened(cli, work, design)
    timeline = print_opened(timeline, listed)
    trace_kernel_refusal(cli, work, design, timeline)
    saved = [TARGET, UNPICKED] + PIECES
    bodies = bodies_of("saved", listed)
    missing = [uid for uid in saved if uid not in bodies]
    if missing:
        print_combine_unions(said)
        trace_projections(cli, work, design)
        combine = timeline.get(COMBINE) or {}
        error = f", error {combine.get('error')}" if combine.get("error") else ""
        failed = [f for f in timeline.values() if f.get("status") == "error"]
        first = (f"; the first feature that failed: {failed[0].get('uid')} {failed[0].get('name')}: "
                 f"{failed[0].get('error')}") if failed else ""
        fail(f"saved: no body {', '.join(missing)} after opening: the Combine is "
             f"{combine.get('status')}{error}, remarks {combine.get('remarks')}{first}")
    check_spout_join_exact(traced)

    # Every case on one opening. The controls move F12.b0 along its centre's
    # direction from the axis.
    before = [TARGET, UNPICKED] + SAVED_TOOLS
    first = bodies_of("before", before_listed)
    check(sorted(u for u in first if u in before) == sorted(before), f"before: bodies {sorted(first)}")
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

    def previewed(tools):
        return {"preview": {"cmd": "add_feature", "def": join(tools)}}

    def added(tools):
        return {"cmd": "add_feature", "uid": NEW, "def": join(tools)}

    def asked(*queries):
        return [{"query": query} for query in queries]

    undo = {"cmd": "undo"}
    pieces = [f"{NEW}.b{k}" for k in range(3)]
    saved_copy = os.path.join(work, "replayed.mitcad")
    # (The tab is joined before its preview, so that one commit computes by
    # itself: one sent right after its preview takes the preview's result.)
    (saved_answers, before_answers, five_answers, ribs_answers, tab_answers, overlap_answers, apart_answers,
     replay_answers) = run_cases(cli, work, "cases", design, [
         ("saved", asked(geometry(saved), interference(saved),
                         *[measure(p, TARGET) for p in PIECES + [UNPICKED]])),
         ("before, the Combine deleted for the cases after it too",
          [{"cmd": "delete_feature", "uid": COMBINE}]
          + asked(geometry(before), interference(before), *[measure(t, TARGET) for t in [UNPICKED] + RIBS])),
         ("five", [previewed([UNPICKED] + SAVED_TOOLS)]),
         ("ribs", [previewed([UNPICKED] + RIBS)]),
         ("tab", [added([TAB])] + asked(BODIES, geometry([TARGET])) + [undo, previewed([TAB])]),
         ("overlap", [moved(-0.3), previewed(["F12.b0"]), added(["F12.b0"])]
          + asked(BODIES, geometry([TARGET])) + [undo, undo]),
         ("apart", [moved(20.0), previewed(["F12.b0", TAB]), undo]),
         ("replay", [previewed(SAVED_TOOLS), added(SAVED_TOOLS)] + asked(BODIES, geometry([TARGET] + pieces))
          + [undo] + asked(BODIES) + [{"cmd": "redo"}, {"cmd": "recompute", "all": True}] + asked(BODIES)),
     ], save=saved_copy)

    # The design as saved.
    checked, common, *gaps = saved_answers
    check_closed("saved", checked, saved)
    for uid in PIECES:
        check_volume("saved", bodies, uid, RIB)
    check(not (common or {}).get("pairs"), f"saved: bodies share material: {common}")
    for uid, answer in zip(PIECES + [UNPICKED], gaps):
        gap, inside = distance_of(f"saved {uid}", answer)
        check(gap <= CONTACT and not inside, f"saved: {uid} is {gap:.6f} mm from {TARGET} (inside {inside})")
        print(f"ok   saved: {uid} holds {bodies[uid]['volume']:.4f} mm3, touches {TARGET} ({gap:.2e} mm), "
              f"shares no material")
    print(f"ok   saved: {TARGET} {bodies[TARGET]['volume']:.4f} mm3; {len(saved)} valid closed solids")

    # Before the combine.
    checked, common, *gaps = before_answers
    check_closed("before", checked, before)
    shared = common_of(common, TARGET, TAB)
    check(shared > COMMON, f"before: the tab shares no material with the funnel: {common}")
    for rib in [UNPICKED] + RIBS:
        check(common_of(common, TARGET, rib) == 0.0, f"before: {rib} shares material with {TARGET}")
    for rib, answer in zip([UNPICKED] + RIBS, gaps):
        gap, _ = distance_of(f"before {rib}", answer)
        check(gap <= CONTACT, f"before: {rib} is {gap:.6f} mm from {TARGET}")
    for rib in RIBS:
        check_volume("before", first, rib, RIB)
    check_volume("before", first, UNPICKED, UNPICKED_RIB, 0.05)
    joined_volume = first[TARGET]["volume"] + first[TAB]["volume"] - shared
    print(f"ok   before: {TARGET} {first[TARGET]['volume']:.4f}, {TAB} {first[TAB]['volume']:.4f} mm3, "
          f"{shared:.4f} mm3 in common; the ribs share none and touch along a line")

    # The saved selection replayed: preview, apply, recompute, reopen, undo.
    preview, listed, checked, undone, again = replay_answers
    check(preview.get("status") == "ok", f"replay: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(3)], f"replay: the preview says {preview.get('remarks')}")
    places = remark_places(preview, touching_message(3))
    check(len(places) == 3, f"replay: the remark paints {len(places)} places, not 3: {places}")
    print("ok   replay: the preview says 3 tool bodies touch only along an edge, a line or at a point, 3 places")

    after = bodies_of("replay", listed)
    check(sorted(after) == sorted([TARGET, UNPICKED] + pieces), f"replay: bodies {sorted(after)}")
    check_closed("replay", checked, [TARGET] + pieces)
    for uid in pieces:
        check_volume("replay", after, uid, RIB)
    lost = abs(after[TARGET]["volume"] - joined_volume)
    check(lost <= NOTHING_LOST * joined_volume,
          f"replay: {TARGET} holds {after[TARGET]['volume']:.4f} mm3, not {joined_volume:.4f}")
    print(f"ok   replay: {TARGET} {after[TARGET]['volume']:.4f} mm3 (the funnel and the tab), three pieces of "
          f"{RIB:g} mm3, all valid and closed")

    again = bodies_of("recompute", again)
    check(sorted(again) == sorted(after), f"recompute: bodies {sorted(again)}")
    for uid in after:
        check_volume("recompute", again, uid, after[uid]["volume"])
    _, answer = run(cli, work, "reopen", saved_copy, [], query=BODIES)
    reopened = bodies_of("reopen", answer)
    check(sorted(reopened) == sorted(after), f"reopen: bodies {sorted(reopened)}")
    for uid in after:
        check_volume("reopen", reopened, uid, after[uid]["volume"])
    undone = bodies_of("undo", undone)
    check(sorted(undone) == sorted(first), f"undo: bodies {sorted(undone)}, not {sorted(first)}")
    print("ok   replay: recompute and reopening keep the bodies, Undo brings the tools back")

    # Five tools (the rib not picked before among them).
    preview, = five_answers
    check(preview.get("status") == "ok", f"five: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(4)], f"five: the preview says {preview.get('remarks')}")
    check(len(remark_places(preview, touching_message(4))) == 4, "five: not 4 places")
    print("ok   five tools: 4 tool bodies said, 4 places")

    # The ribs alone: nothing fuses, said as touching.
    preview, = ribs_answers
    check(preview.get("status") == "ok", f"ribs: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [touching_message(4)], f"ribs: the preview says {preview.get('remarks')}")
    print("ok   the ribs alone: 4 tool bodies said to touch only along an edge, a line or at a point")

    # The tab alone: fully joined.
    listed, checked, preview = tab_answers
    check(preview.get("status") == "ok" and not preview.get("remarks"), f"tab: the preview {str(preview)[:600]}")
    tab = bodies_of("tab", listed)
    check(TAB not in tab and not any(u.startswith(f"{NEW}.") for u in tab), f"tab: bodies {sorted(tab)}")
    check_closed("tab", checked, [TARGET])
    check_volume("tab", tab, TARGET, joined_volume, NOTHING_LOST * joined_volume)
    print("ok   the tab alone: one valid closed solid, nothing said")

    # Overlapping and disjoint controls.
    preview, listed, checked = overlap_answers
    check(preview.get("status") == "ok" and not preview.get("remarks"),
          f"overlap: the preview {str(preview)[:600]}")
    overlap = bodies_of("overlap", listed)
    check("F12.b0" not in overlap and not any(u.startswith(f"{NEW}.") for u in overlap),
          f"overlap: bodies {sorted(overlap)}")
    check_closed("overlap", checked, [TARGET])
    grown = overlap[TARGET]["volume"] - first[TARGET]["volume"]
    check(0.0 < grown < RIB, f"overlap: {TARGET} grew by {grown:.4f} mm3")
    print(f"ok   overlapping control: the rib 0.3 mm into the wall fuses ({grown:.4f} mm3 more), valid and closed")

    preview, = apart_answers
    check(preview.get("status") == "ok", f"apart: the preview is {str(preview)[:600]}")
    check(preview.get("remarks") == [NOT_TOUCHING_ONE], f"apart: the preview says {preview.get('remarks')}")
    print("ok   disjoint control: the rib 20 mm away is said not to touch")


if __name__ == "__main__":
    main()

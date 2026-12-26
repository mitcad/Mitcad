# SPDX-License-Identifier: MIT
"""A Parting Line draft of a pocket's three walls at once, which meet at
sharp corners (mitcad#6032), on the reporter's design of MitCad Cloud
report #2337 (never committed), with the real kernel.

The design lies in `cloud-2337/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 30def83c, SHA-256 30def83cb9f628c7...), the
design in it by its own content id (5a980434, SHA-256 5a98043455ee8672...),
copied into the work folder. Body1 (F2.b0) has a flat top
(F2:side(c13[c10,c2])) rising 15 degrees towards +X; Extrude3 (F10) cuts a
pocket straight down into it whose three walls meet the top along the rim:
two along the pocket on one offset spline's surface
(F10:side(c29[c1,c214]) and F10:side(c29[c214,c1])) and the round end
round a boss between them (F10:side(c214[c29,c29]#1), radius 14.5), meeting
at sharp corners. The timeline marker stands after Extrude3; Draft2 and
Draft3 (F11, F12, rolled back) each draft one of the long walls from its rim
with Other Side.

The reporter wanted the three walls drafted 7 degrees from the rim at once,
pull Z. The checks, a Draft added at the marker as the panel writes it
(Parting Line, One Side, `pull` "z"), in two mitcad-cli runs (mitcad#6758: a
run for each check opened the design 16 times and drafted the three walls 11
times). The first
is a session on the design: each draft is added, asked about and undone, the
three walls' last, previewed and then added as OK does, which takes the
preview's result; the design is saved with it. The second opens the saved
design, which drafts the walls afresh from the file:

- the rim's three edges and the walls are found by their names, the boss's
  wall on a cylinder of radius 14.5 about a line along Z;
- without faces no side drafts the three (the top leaves the long walls'
  rims almost level and slopes down to the boss): the default side, Other
  Side, Flip Pull Direction and both are each refused in words that point
  to Faces;
- with the three walls as its faces, Tangent Chain off, the preview and
  the draft build (status ok), Body1 stays one valid body that grows (the
  walls lean into the pocket going down), as the preview showed; the rim
  stays where it was, the top keeps its plane and its box, and each wall's
  normal makes 7 degrees with the XY plane at the rim's corners at the
  boss (a construction axis normal to the drafted wall there, in the saved
  design reopened); Tangent Chain on builds the same body;
- Flip Pull Direction with the walls given builds a valid body that
  shrinks (the walls lean out of the pocket going down); where it does not
  build, each wall drafted flipped alone and the three together are
  previewed with the kernel's trace (MITCAD_SHELL_TRACE) printed;
- the boss's wall alone, flipped, builds one valid body that shrinks
  (mitcad#6385: the long walls beside it continued along the spline past
  the corners);
- the design saved keeps the faces, the edges and the pull direction as
  written; reopened it gives the same body, recomputed from the start too,
  and an edit of the angle to 5 degrees builds with the same faces;
- Draft2 and Draft3 rebuild as saved: the marker moved to the end, both
  build and Body1 is one valid body.

The session times the kernel's steps of each draft (MITCAD_STEP_TIMES) and
prints them as `measured:` lines, which go into the check's log of a pass
too. The three walls took 9.3 to 10.6 s, flipped 3.2 s (mitcad#6822): the
region between the old walls and the drafted ones was eight cells, flipped
one, each measured against the whole body and then joined one beside the
other. The volumes each draft adds or removes are those measured before that
trim was made faster (VOLUMES_WERE).

Skipped when the folder or the design is not there.

  python3 draft-parting-pocket-walls-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

from reported_designs import check, evaluation_steps, fail, find_design, load, timed_run

FOLDER = "cloud-2337"
ARCHIVE = "30def83c"  # the report's archive
DESIGN = "5a980434"  # the design in it
SKIP = "draft parting pocket walls reported: skipped"

BODY = "F2.b0"  # Body1
TOP = "F2:side(c13[c10,c2])"
WALLS = ["F10:side(c29[c1,c214])", "F10:side(c214[c29,c29]#1)", "F10:side(c29[c214,c1])"]
BOSS = WALLS[1]
RIMS = [f"E{{{wall}|{TOP}}}" for wall in WALLS]
NEW = "F13"  # the draft added at the marker: the design's next free uid, the preview's too
POINT = "F91"  # a construction point at an end of a rim
AXIS = "F92"  # the axis normal to the drafted wall there
ANGLE = "7 deg"
BOSS_RADIUS = 14.5
CLOSE = 1e-4  # mm and unit-vector parts: the geometry found
STAYS = 1e-5  # mm: the rim and the top after the draft
ANGLE_OFF = 2e-3  # the sine of a wall's angle at the rim
# The session's drafts that build, in the order they are evaluated.
DRAFTED = ("three walls, Tangent Chain on", "three walls, flipped", "the boss's wall alone, flipped",
           "three walls, the preview")
SHOWN = 0.05  # seconds: a step printed from this long on
# What each draft adds to Body1 (mm3), measured before mitcad#6822.
VOLUMES_WERE = {"walls": 2577.9619, "walls-flip": -2652.4058, "walls-flip-alone-boss": -158.3668, "edit": 1844.2098}
SAME_VOLUME = 0.05  # mm3


def items_of(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def draft_def(faces=None, other_side=False, flip=False, angle=ANGLE, tangent_chain=False):
    """The definition the Draft panel writes for it."""
    d = {"type": "draft", "body": BODY, "parting_edges": list(RIMS), "pull": "z", "angle": angle,
         "tangent_chain": tangent_chain}
    if faces:
        d["faces"] = list(faces)
    if other_side:
        d["other_side"] = True
    if flip:
        d["flip"] = True
    return d


def traced(cli, work, design, case, definition):
    """Where a draft does not build: its preview's kernel trace
    (MITCAD_SHELL_TRACE: the trims' walls, pieces and cells, and why the
    corners' trim at once fell back), printed, so that the check's log shows
    the first step that went wrong."""
    env = dict(os.environ, MITCAD_SHELL_TRACE="1")
    script = os.path.join(work, f"trace-{case}-script.json")
    asked = os.path.join(work, f"trace-{case}.json")
    answer = os.path.join(work, f"trace-{case}-answer.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([], f)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump({"cmd": "add_feature", "def": definition}, f)
    done = subprocess.run([cli, "run", script, "--open", design, "--preview", asked, answer],
                          capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
    lines = [line for line in (done.stdout + done.stderr).splitlines() if line.startswith("shell trace: ")]
    error = ""
    if os.path.exists(answer):
        with open(answer, encoding="utf-8") as f:
            got = json.load(f)
        error = str((got.get("error") or got.get("status")) if isinstance(got, dict) else got)[:400]
    print(f"   {case}: {error or 'built'}; its trace ({len(lines)} lines, exit {done.returncode})")
    for line in lines[:300]:
        print(f"   {line[:400]}")
    if len(lines) > 300:
        print(f"   ... {len(lines) - 300} more lines")


def body_volume(case, answer):
    bodies = items_of(answer, "bodies")
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: the bodies are {bodies}")
    return found[0]["volume"]


def check_change(case, change):
    """The draft adds (or removes) what it did before mitcad#6822."""
    check(abs(change - VOLUMES_WERE[case]) <= SAME_VOLUME,
          f"{case}: Body1 changed by {change:.4f} mm3, not {VOLUMES_WERE[case]:.4f}")


def check_valid(case, answer):
    check(isinstance(answer, dict), f"{case}: the check answered {str(answer)[:400]}")
    found = answer.get("bodies", [])
    check(len(found) == 1 and found[0].get("valid") is True,
          f"{case}: Body1 is not valid: {found} {str(answer.get('findings'))[:600]}")


def same_point(a, b, tolerance):
    return math.dist(a, b) <= tolerance


def named(items, name, key="names"):
    if key == "names":
        return [i for i in items if name in i.get("names", [])]
    return [i for i in items if i.get(key) == name]


def print_measured(timing):
    """Each draft's time and its steps' (evaluation_steps), a line each; a
    step run more than once with its times taken together."""
    evaluations = evaluation_steps(timing, NEW)
    check(evaluations, "the session's drafts gave no times of their steps")
    for k, (seconds, steps) in enumerate(evaluations):
        name = DRAFTED[k] if len(evaluations) == len(DRAFTED) else f"draft {k + 1} of {len(evaluations)}"
        shown = []
        for what, (count, took, failed) in steps.items():
            if took >= SHOWN or failed:
                shown.append(f"{what} {took:.2f} s" + (f" in {count}" if count > 1 else "")
                             + (f" ({failed} not built)" if failed else ""))
        print(f"measured: {name}: {seconds:.2f} s; " + "; ".join(shown))


def session(cli, work, case, design, steps, save=None, measured=False):
    """One mitcad-cli run of `steps` on the design, (label, step) each: the
    answers of the steps with a label, by it (a query's answer, a preview's
    report), all of the same opened document; with `save` the design is
    written there after the steps, with `measured` the drafts' steps are
    timed and printed."""
    script = os.path.join(work, f"{case}-script.json")
    answers = os.path.join(work, f"{case}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([step for _, step in steps], f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(case, arguments, env=dict(os.environ, MITCAD_STEP_TIMES="1") if measured else None)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    if measured:
        print_measured(done.timing)
    given = load(answers)
    check(len(given) == len(steps), f"{case}: {len(given)} answers to {len(steps)} steps")
    return {label: answer for (label, _), answer in zip(steps, given) if label is not None}


def asked(case, queries):
    """The labelled steps of a case's queries: (case, name) by their name."""
    return [((case, name), {"query": query}) for name, query in queries.items()]


FEATURE = {"query": "feature", "uid": NEW}
VOLUMES = {"query": "bodies", "volumes": True}
VALID = {"query": "check_geometry", "bodies": [BODY], "intersections": False}
FACES = {"query": "faces", "body": BODY, "geometry": True}
EDGES = {"query": "edges", "body": BODY, "geometry": True}
UNDO = (None, {"cmd": "undo"})


def added(definition):
    """The step adding the draft as OK does: no uid, so that it gets the
    preview's and takes the preview's result."""
    return (None, {"cmd": "add_feature", "def": definition})


def wall_normal_steps(label, wall, point):
    """The steps that ask for the axis normal to the drafted wall at the
    point, and take it away again."""
    return [
        (None, {"cmd": "add_feature", "uid": POINT, "def": {
            "type": "construction_point", "definition": {"type": "fixed", "point": point}}}),
        (None, {"cmd": "add_feature", "uid": AXIS, "def": {"type": "construction_axis", "definition": {
            "type": "normal_to_face_at_point", "face": {"body": BODY, "face": wall}, "point": POINT}}}),
        (label, {"query": {"query": "datum", "uid": AXIS}}),
        UNDO, UNDO]


def wall_normal_z(case, answer):
    """|z| of the axis's direction, as a unit vector."""
    check(isinstance(answer, dict) and answer.get("direction"), f"{case}: the axis is {str(answer)[:400]}")
    d = answer["direction"]
    return abs(d[2]) / math.sqrt(sum(x * x for x in d))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    kinds = {f.get("uid"): f.get("type") for f in stored.get("features", [])}
    check(kinds.get("F10") == "extrude" and kinds.get("F11") == "draft" and kinds.get("F12") == "draft",
          f"the design's features are {kinds}")
    check(stored.get("marker") == 8, f"the design's marker is {stored.get('marker')}, not after Extrude3")
    for uid in (NEW, POINT, AXIS):
        check(uid not in kinds, f"the design already has a feature {uid}")

    # The session on the design. Draft2 and Draft3 as saved, then each draft
    # added, asked about and undone; the three walls' last, which is saved.
    walls_def = draft_def(faces=WALLS)
    boss_def = draft_def(faces=[BOSS], flip=True)
    boss_def["parting_edges"] = [RIMS[WALLS.index(BOSS)]]
    # Without faces: refused in words that point to Faces (the feature's
    # error is the agents' text, naming the edge: "no face at parting edge
    # E{...} lies on the pull side of it; give the face to draft in faces";
    # the panel's words are checked by geometry.draft_parting_line).
    refusals = (("auto", False, False, "lies on the pull side of it"),
                ("auto-other-side", True, False, "lie on the drafted side of it"),
                ("auto-flip", False, True, "lie on the drafted side of it"),
                ("auto-flip-other-side", True, True, "lies on the other side of it"))
    steps = asked("before", {"volumes": VOLUMES, "faces": FACES, "edges": EDGES})
    steps += [(None, {"cmd": "set_marker", "position": len(kinds)})]
    steps += asked("saved-drafts", {"F11": {"query": "feature", "uid": "F11"},
                                    "F12": {"query": "feature", "uid": "F12"}, "valid": VALID})
    steps += [UNDO]
    for case, other_side, flip, _ in refusals:
        steps += [added(draft_def(other_side=other_side, flip=flip))]
        steps += asked(case, {"feature": FEATURE}) + [UNDO]
    steps += [added(draft_def(faces=WALLS, tangent_chain=True))]
    steps += asked("walls-chained", {"feature": FEATURE, "volumes": VOLUMES}) + [UNDO]
    for case, definition in (("walls-flip", draft_def(faces=WALLS, flip=True)),
                             ("walls-flip-alone-boss", boss_def)):
        steps += [added(definition)]
        steps += asked(case, {"feature": FEATURE, "valid": VALID, "volumes": VOLUMES}) + [UNDO]
    steps += [(("walls", "preview"), {"preview": {"cmd": "add_feature", "def": walls_def}}), added(walls_def)]
    steps += asked("walls", {"feature": FEATURE, "valid": VALID, "volumes": VOLUMES, "faces": FACES, "edges": EDGES})
    saved = os.path.join(work, "drafted.mitcad")
    got = session(cli, work, "session", design, steps, save=saved, measured=True)

    before = body_volume("before", got["before", "volumes"])
    faces_before = items_of(got["before", "faces"], "faces")
    edges_before = items_of(got["before", "edges"], "edges")
    for wall in WALLS:
        check(len(named(faces_before, wall)) == 1, f"no single wall {wall}: {named(faces_before, wall)}")
    boss = named(faces_before, BOSS)[0]
    check(boss.get("surface") == "cylinder" and abs(boss.get("radius", 0.0) - BOSS_RADIUS) < CLOSE
          and abs(abs((boss.get("axis") or [0, 0, 0])[2]) - 1.0) < CLOSE,
          f"the boss's wall is not a cylinder of radius {BOSS_RADIUS} about a line along Z: {boss}")
    tops = named(faces_before, TOP)
    check(len(tops) == 1 and tops[0].get("surface") == "plane", f"the top is {tops}")
    top = tops[0]
    rims_before = []
    for rim in RIMS:
        found = named(edges_before, rim, key="name")
        check(len(found) == 1, f"{len(found)} edges {rim}, not 1")
        rims_before.append(found[0])
    print(f"ok   the rim's three edges, the walls and the top found; Body1 {before:.4f} mm3")

    # Draft2 and Draft3 as saved: each drafts one long wall with Other Side.
    for uid in ("F11", "F12"):
        answer = got["saved-drafts", uid]
        check(isinstance(answer, dict) and answer.get("status") == "ok",
              f"saved-drafts: {uid} did not build: {str(answer)[:600]}")
    check_valid("saved-drafts", got["saved-drafts", "valid"])
    print("ok   Draft2 and Draft3 rebuild as saved")

    for case, _, _, words in refusals:
        answer = got[case, "feature"]
        check(isinstance(answer, dict), f"{case}: the feature query answered {str(answer)[:400]}")
        error = answer.get("error") or ""
        check(answer.get("status") == "error", f"{case}: the draft is {answer.get('status')}: {answer}")
        check(words in error and "the face to draft in faces" in error.lower(),
              f"{case}: the refusal does not say '{words}' and point to Faces: {error}")
        print(f"ok   {case}: refused, pointing to Faces")

    # The three walls given: the preview, then the draft as OK adds it.
    preview = got["walls", "preview"]
    check(preview.get("status") == "ok" and preview.get("uid") == NEW,
          f"walls: the preview is {str(preview)[:600]}")
    check([b.get("uid") for b in preview.get("bodies", []) if b.get("changed")] == [BODY],
          f"walls: the preview changes {preview.get('bodies')}, not Body1 alone")
    feature = got["walls", "feature"]
    check(feature.get("status") == "ok", f"walls: the draft did not build ({feature.get('status')}): "
                                         f"{feature.get('error')}")
    check_valid("walls", got["walls", "valid"])
    after = body_volume("walls", got["walls", "volumes"])
    check(after - before > 1.0, f"walls: Body1 changed by {after - before:.4f} mm3, not grown")
    check_change("walls", after - before)
    print(f"ok   walls: previews and builds, one valid body, {after - before:+.4f} mm3")

    faces_after = items_of(got["walls", "faces"], "faces")
    edges_after = items_of(got["walls", "edges"], "edges")
    for wall in WALLS:
        check(len(named(faces_after, wall)) == 1, f"walls: {len(named(faces_after, wall))} faces {wall}")
    for rim, was in zip(RIMS, rims_before):
        found = named(edges_after, rim, key="name")
        check(len(found) == 1, f"walls: {len(found)} edges {rim} after the draft")
        ends_before = sorted([was["start"], was["end"]])
        ends_after = sorted([found[0]["start"], found[0]["end"]])
        check(all(same_point(a, b, STAYS) for a, b in zip(ends_before, ends_after)),
              f"walls: the rim {rim} moved from {ends_before} to {ends_after}")
    tops_after = named(faces_after, TOP)
    check(len(tops_after) == 1 and tops_after[0].get("surface") == "plane", f"walls: the top is {tops_after}")
    check(same_point(tops_after[0]["normal"], top["normal"], STAYS)
          and same_point(tops_after[0]["origin"], top["origin"], STAYS),
          f"walls: the top's plane changed: {tops_after[0]} from {top}")
    box_before, box_after = top.get("bbox") or {}, tops_after[0].get("bbox") or {}
    check(box_before and box_after and same_point(box_before["min"], box_after["min"], STAYS)
          and same_point(box_before["max"], box_after["max"], STAYS),
          f"walls: the top's box changed from {box_before} to {box_after}")
    print("ok   walls: the rim stays where it was, the top is not drafted")

    # Tangent Chain on: nothing runs on smoothly from the rim, the same body.
    chained = got["walls-chained", "feature"]
    check(chained.get("status") == "ok",
          f"walls-chained: the draft did not build: {chained.get('error') or chained}")
    same = body_volume("walls-chained", got["walls-chained", "volumes"])
    check(abs(same - after) <= 1e-6 * after, f"walls-chained: Body1 {same} mm3, not {after}")
    print("ok   walls-chained: Tangent Chain on builds the same body")

    # Flip Pull Direction: the walls lean out of the pocket going down.
    flipped = got["walls-flip", "feature"]
    if flipped.get("status") != "ok":
        # Which wall the flipped draft fails at, and the trims' trace.
        for i, wall in enumerate(WALLS):
            alone = draft_def(faces=[wall], flip=True)
            alone["parting_edges"] = [RIMS[i]]
            traced(cli, work, design, f"walls-flip-alone-{i}", alone)
        traced(cli, work, design, "walls-flip", draft_def(faces=WALLS, flip=True))
    check(flipped.get("status") == "ok",
          f"walls-flip: the draft did not build: {flipped.get('error') or flipped}")
    check_valid("walls-flip", got["walls-flip", "valid"])
    leaning_out = body_volume("walls-flip", got["walls-flip", "volumes"])
    check(before - leaning_out > 1.0, f"walls-flip: Body1 changed by {leaning_out - before:.4f} mm3, not shrunk")
    check_change("walls-flip", leaning_out - before)
    print(f"ok   walls-flip: builds, one valid body, {leaning_out - before:+.4f} mm3")

    # The boss's wall alone, flipped (mitcad#6385): its neighbours, the long
    # walls on pieces of the sketch spline, end at the corners and are
    # continued along the spline.
    alone = got["walls-flip-alone-boss", "feature"]
    if alone.get("status") != "ok":
        traced(cli, work, design, "walls-flip-alone-boss", boss_def)
    check(alone.get("status") == "ok",
          f"walls-flip-alone-boss: the draft did not build: {alone.get('error') or alone}")
    check_valid("walls-flip-alone-boss", got["walls-flip-alone-boss", "valid"])
    boss_out = body_volume("walls-flip-alone-boss", got["walls-flip-alone-boss", "volumes"])
    check(before - boss_out > 0.1,
          f"walls-flip-alone-boss: Body1 changed by {boss_out - before:.4f} mm3, not shrunk")
    check_change("walls-flip-alone-boss", boss_out - before)
    print(f"ok   walls-flip-alone-boss: builds, one valid body, {boss_out - before:+.4f} mm3")

    # Saved: the design's own features and the draft, its faces kept.
    stored = load(saved)
    written = [f for f in stored.get("features", []) if f.get("uid") == NEW]
    check(len(written) == 1, f"saved: {len(written)} features {NEW}")
    check(len(stored["features"]) == len(kinds) + 1,
          f"saved: the features are {[f.get('uid') for f in stored['features']]}, not the design's and {NEW}")
    w = written[0]
    check(w.get("faces") == WALLS and w.get("parting_edges") == RIMS and w.get("pull") == "z"
          and not w.get("flip") and not w.get("other_side"),
          f"saved: the draft is {w}")

    # Reopened: the draft evaluated afresh from the file, then once more
    # with the whole timeline recomputed; each wall's normal at the rim's
    # corners at the boss (the long walls' ends nearer the boss, smaller x,
    # both ends of the boss's); the angle edited to 5 degrees.
    corners = []
    for wall, was in zip(WALLS, rims_before):
        ends = [was["start"], was["end"]]
        if wall != BOSS:
            ends = [min(ends, key=lambda p: p[0])]
        corners += [(wall, end) for end in ends]
    check(len(corners) == 4, f"{len(corners)} corners at the boss, not 4")
    steps = asked("reopen", {"feature": FEATURE, "volumes": VOLUMES})
    steps += [(None, {"cmd": "recompute", "all": True})]
    steps += asked("recompute", {"feature": FEATURE, "volumes": VOLUMES})
    for k, (wall, end) in enumerate(corners):
        steps += wall_normal_steps(("normal", k), wall, end)
    steps += [(None, {"cmd": "edit_feature", "uid": NEW, "def": draft_def(faces=WALLS, angle="5 deg")})]
    steps += asked("edit", {"feature": FEATURE, "volumes": VOLUMES})
    got = session(cli, work, "reopened", saved, steps)

    for case in ("reopen", "recompute"):
        check(got[case, "feature"].get("status") == "ok", f"{case}: the draft is {got[case, 'feature']}")
        again = body_volume(case, got[case, "volumes"])
        check(abs(again - after) <= 1e-6 * after, f"{case}: Body1 {again} mm3, not {after}")
    sine = math.sin(math.radians(7.0))
    for k, (wall, end) in enumerate(corners):
        z = wall_normal_z(f"walls-normal-{k}", got["normal", k])
        check(abs(z - sine) < ANGLE_OFF,
              f"walls: {wall}'s normal at the rim's corner {end} has z {z:.6f}, not sin 7 deg")
    print("ok   walls: 7 degrees from the XY plane's normal at the rim's corners")
    check(got["edit", "feature"].get("status") == "ok", f"edit: the draft is {got['edit', 'feature']}")
    five = body_volume("edit", got["edit", "volumes"])
    check(before < five < after, f"edit: Body1 {five} mm3 at 5 degrees, not between {before} and {after}")
    check_change("edit", five - before)
    print(f"ok   saved, reopened and edited: the walls kept; 5 degrees {five - before:+.4f} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())

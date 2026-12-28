# SPDX-License-Identifier: MIT
"""6 mm roundings of the drafted rims of a reported part (mitcad#5830,
MitCad Cloud report #2265; never committed).

The design lies in `cloud-2265/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's. Its body (BODY) is an extrusion whose top is cut by a revolved
sphere (SPHERE), a pocket cut through it (Extrude4's walls) and a boss of
the same outline joined into the pocket up to a slanted plane (TOP,
Extrude3's end), every side drafted by 15 degrees (Draft1 to Draft5), two
corners rounded by 10 mm (Fillet1) and the outer rim's one edge by 6 mm
(Fillet2), then the half body mirrored (Mirror1). The slanted top crosses
the sphere: on one side of the crossing the boss stands out of the sphere
(Extrude3's drafted walls between the sphere and the top), on the other it
lies below it (Extrude4's drafted walls between the top and the sphere),
and both walls narrow to nothing where the top meets the sphere.

The reporter wants the rims where the drafted walls meet the sphere (RIM:
the sphere's edges with the walls) and the top (DECK: the top's edges with
the walls) rounded by 6 mm, beside Fillet2's edge. The edges are picked by
the names of their faces on the body after Fillet1 (the walls: Extrude3's
and Extrude4's side faces and Fillet1's rounding between Extrude3's sides),
leaving out edges that lie in the mirror plane (x = 0) or in the back face
(y = 0). The first run asks the saved fillets and Mirror1 and picks these
edges. The cases:

- `together`: Fillet2 edited to round its edge and every RIM and DECK edge;
- `rim alone`, `deck alone`: a Fillet of each chain after Fillet2;
- `rim then deck`, `deck then rim`: a Fillet of one chain after Fillet2 and
  one of the other after it, its edges picked again on the body the first
  left (the first one's roundings count as walls), as the reporter tried.

`together` and the two orders are a mitcad-cli run on the design each; a
chain's `alone` case is asked in the run that then picks the other chain's
edges for its order, so that the first Fillet is computed once for both.

In each case every fillet builds (status ok or warning), Fillet1 stays ok,
Mirror1 rebuilds (ok), and the mirrored body is one valid solid. The DECK
chain's own Fillet (`deck alone`, and first in `deck then rim`) is the hard
one that must build (mitcad#5873): where the top crosses the sphere, the
pocket's wall narrows to nothing and the chain goes straight on along the
boss's wall, turning from concave to convex. Both roundings end on a flat
across the line there; the faces beyond the walls' far edges cut them:
nothing of the concave one stands above the sphere, and the convex one
takes nothing away below it. Its body's volume is checked against the exact
shape built step by step in the OCCT lab (DECK_VOLUME), and so are the
volumes of the rim's own Fillet and of both orders (mitcad#6450).

The second Fillet of an order meets what the first left at that crossing
(mitcad#6450):
- `rim then deck`: the rim's two roundings end on the top's plane there
  (port patch 6450), so that the top meets them all along at an angle that
  the second Fillet's roundings run along. The top narrows to a tip between
  the two; the boss's chain is rounded first, the pocket's then ends in a
  point where the two roundings it runs between come tangent.
- `deck then rim`: the concave rounding's flat end, under half a millimetre
  high under the sphere, is the DECK Fillet's own corner, no piece of the
  sphere; the rim's pocket chain ends on its plane.

The cases with a Fillet of the DECK chain of its own run with
MITCAD_DRESSUP_TRACE and MITCAD_TRACE_END_PLANES: the traces are written into
`<work>/<case>-trace.txt` and, where the case fails, the traced steps, the
tries past the narrow faces and the ends on planes are printed. Every case's outcome is printed first (each
fillet's status and its error's words: the stage, the contour and the
corner it stopped at), then the test fails on what did not hold. Each
fillet's input body and its kernel builds are written for the OCCT lab
(MITCAD_DRESSUP_DUMP and MITCAD_DRESSUP_DUMP_BUILDS into
`<work>/dump-<case>`), their `dressup-dump:` lines and, for a case that
failed, its last fillet tries (MITCAD_DRESSUP_TRIES) printed; so are those
of the design as saved, where its own Fillet1 fails. Skipped when
the folder or the design is not there.

With `--concave-first` (cli.fillet_drafted_deck_concave_first_reported,
mitcad#6797) the DECK chain is rounded in two Fillets after the RIM's own:
first its concave edges (the top with the pocket's wall and with the
pocket's rim rounding), then its convex ones (the top with the boss's walls
and with their rim rounding). The first rounding's end takes the top's tip
between the two rim roundings away and meets the sphere there; the second
Fillet's chain goes on along that edge and ends in a point. All three
Fillets build, with the same requirements and the volume of the OCCT lab.

With `--one-fillet` (cli.fillet_drafted_deck_one_fillet_reported,
mitcad#6855) every DECK edge is rounded in one Fillet after the RIM's own,
once with the pocket's edges listed first and once with the boss's: the two
chains, a concave and a convex one, end at the top's tip between the two rim
roundings; the convex one is rounded first whichever is listed first, to the
same volume, that of `rim then deck`.

  python3 fillet-drafted-rims-reported-test.py --cli <mitcad-cli> --work <folder> [--concave-first | --one-fillet]
"""

import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, fail, find_design, load, timed_run  # noqa: E402

FOLDER = "cloud-2265"
DESIGN = "8f6c0003"  # the design in the report's archive
ARCHIVE = "25c5ab99"  # the report's archive
SKIP = "fillet drafted rims reported: skipped"

BODY = "F2.b0"
FILLET1 = "F44"
FILLET2 = "F45"
MIRROR = "F46"
SPHERE = "F5:side(c1[c12,c8])"
TOP = "F35:end(r{c12[c23,c13],c13[c27,c12],c23[c29,c12],c27[c29,c13],c29[c27,c23]})"
# Extrude3's and Extrude4's side faces (the boss's and the pocket's drafted
# walls) and Fillet1's rounding between two of Extrude3's sides.
WALL_PREFIXES = ("F35:side(", "F36:side(")
FIRST = "F5831"
SECOND = "F5832"
THIRD = "F5833"
RADIUS = 6.0
# The mirrored body with the DECK chain's own Fillet, in mm3: twice the half
# body worked out in the OCCT lab (mitcad#5873: 124678.709 before the Fillet;
# the roundings built on the body with the space past its narrow walls
# filled, the walls put back, the roundings cut by the sphere: 124502.339).
DECK_VOLUME = 2 * 124502.339
# The mirrored body with the RIM chain's own Fillet and with both Fillets in
# either order (mitcad#6450), each twice the half body built step by step in
# the OCCT lab. The orders differ: each second rounding rolls on the first's.
RIM_VOLUME = 2 * 124486.575
RIM_THEN_DECK_VOLUME = 2 * 124284.742
DECK_THEN_RIM_VOLUME = 2 * 124346.797
# The same with the RIM's Fillet, the DECK chain's concave edges and then its
# convex ones, a Fillet each (mitcad#6797).
CONCAVE_THEN_CONVEX_VOLUME = 2 * 124285.141
VOLUME_WITHIN = 1.0  # mm3
IN_PLANE = 1e-3  # mm: an edge in the mirror plane or the back face
TRIES_SHOWN = 60  # the last fillet tries printed for a case that failed
TEXT = 600  # characters of an error printed
TRACE = "dressup-trace:"
TRACE_SHOWN = 80  # trace lines of the tries past the narrow faces printed
# (Why a rounding ended on the plane of a face at its chain's end was not
# taken, with the numbers of its checks, mitcad#6450.)
END_PLANES = "end planes:"


def edge_faces(name):
    """The two face names of an edge name `E{a|b}`."""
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


def named(face, whole):
    """Whether the face name `face` is `whole` or one of its pieces (`#k`)."""
    return face == whole or face.startswith(whole + "#")


def is_wall(face, rounded=()):
    """A drafted wall of the boss or the pocket, Fillet1's rounding between
    the boss's walls, or a rounding of a fillet in `rounded` (uids; not the
    flat its chain ends on, its `:corner(`)."""
    if face.startswith(WALL_PREFIXES):
        return True
    if face.startswith(FILLET1 + ":") and "F35:side(" in face:
        return True
    return any(face.startswith(uid + ":fillet(") for uid in rounded)


def in_plane(edge, axis):
    box = edge.get("bbox") or {}
    low, high = box.get("min"), box.get("max")
    if not low or not high:
        return False
    return abs(low[axis]) < IN_PLANE and abs(high[axis]) < IN_PLANE


def chains(edges, rounded=()):
    """The RIM and DECK edges' names among `edges` (the edges query's
    answer with geometry), each list in the body's order."""
    rim, deck = [], []
    for edge in edges:
        name = edge.get("name") or ""
        faces = edge_faces(name)
        if len(faces) != 2 or in_plane(edge, 0) or in_plane(edge, 1):
            continue
        for a, b in (faces, faces[::-1]):
            if named(a, SPHERE) and is_wall(b, rounded):
                rim.append(name)
                break
            if named(a, TOP) and is_wall(b, rounded):
                deck.append(name)
                break
    return rim, deck


def concave_and_convex(deck):
    """The DECK edges `deck` apart: those with the pocket's wall or its rim
    rounding (Extrude4, the walls that rise from the top: concave) and those
    with the boss's walls or their rim roundings (Extrude3: convex)."""
    concave, convex = [], []
    for name in deck:
        beside = [face for face in edge_faces(name) if not named(face, TOP)]
        (concave if any("F36:side(" in face for face in beside) else convex).append(name)
    return concave, convex


def edges_of(answer):
    found = answer.get("edges", answer) if isinstance(answer, dict) else answer
    return found or []


def fillet(edges):
    return {"type": "fillet", "body": BODY, "edges": list(edges), "radius": RADIUS}


def dump_env(work, case, traced=False):
    folder = os.path.join(work, "dump-" + case.replace(" ", "-"))
    os.makedirs(folder, exist_ok=True)
    env = dict(os.environ)
    env.update({"MITCAD_DRESSUP_DUMP": folder,
                "MITCAD_DRESSUP_DUMP_ONLY": ",".join((FILLET1, FILLET2, FIRST, SECOND, THIRD)),
                "MITCAD_DRESSUP_DUMP_BUILDS": "0.001",
                "MITCAD_DRESSUP_TRIES": "1"})
    if traced:
        env["MITCAD_DRESSUP_TRACE"] = "1"
        env["MITCAD_TRACE_END_PLANES"] = "1"
    return env


def write_trace(work, case, said):
    """The run's `dressup-trace:` and `end planes:` lines into
    `<work>/<case>-trace.txt`; the lines (mitcad#5873: why the tries past the
    narrow faces built nothing)."""
    lines = [line for line in said.splitlines() if line.startswith((TRACE, END_PLANES))]
    path = os.path.join(work, case.replace(" ", "-") + "-trace.txt")
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + ("\n" if lines else ""))
    print(f"{case}: {len(lines)} trace lines written to {path}")
    return lines


def run_case(cli, work, case, design, steps, env=None):
    """mitcad-cli run of `steps` on `design`: (the answers of its query
    steps in their order or None when the run failed, its standard error)."""
    name = case.replace(" ", "-")
    script = os.path.join(work, f"{name}-script.json")
    steps = [{"comment": f"mitcad#5830: {case}."}] + list(steps)
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    answers = os.path.join(work, f"{name}-answers.json")
    done = timed_run(case, [cli, "run", script, "--open", design, "--answers", answers], env=env)
    if done.returncode != 0:
        said = ((done.stdout or "") + (done.stderr or "")).strip().splitlines()
        return None, "\n".join(said[-12:])
    return [answer for step, answer in zip(steps, load(answers)) if "query" in step], done.stderr or ""


def error_words(feature):
    """A feature's error as a person reads it: its `error` or its first
    error notice."""
    words = feature.get("error") or ""
    if not words:
        notices = [n for n in feature.get("notices") or [] if n.get("level") == "error"]
        if notices:
            words = notices[0].get("message") or ""
    return words


class Outcome:
    """One case's findings: its lines and what did not hold."""

    def __init__(self, name):
        self.name = name
        self.lines = []
        self.failures = []

    def say(self, text):
        self.lines.append(text)

    def expect(self, condition, message):
        if not condition:
            self.failures.append(f"{self.name}: {message}")
            self.lines.append(f"FAIL {self.name}: {message}")
        return condition


def marker_after(design, uid):
    """The marker's position just after the feature `uid`."""
    uids = [f.get("uid") for f in design.get("features", [])]
    check(uid in uids, f"the design has no feature {uid}")
    return uids.index(uid) + 1


def edges_at(position):
    """The steps that ask BODY's edges with the marker at `position`."""
    return [{"cmd": "set_marker", "position": position},
            {"query": {"query": "edges", "body": BODY, "geometry": True}}]


def picked(case, answer, rounded=()):
    """The RIM and DECK edges in the edges query's `answer`, printed."""
    rim, deck = chains(edges_of(answer), rounded)
    print(f"{case}: {len(rim)} rim edges and {len(deck)} deck edges")
    for name in rim + deck:
        print(f"     {name[:TEXT]}")
    return rim, deck


def rounded_case(cli, work, design, outcome, steps, fillets, traced=(), volume=None, then=()):
    """`steps` run on the design with the dump on; `fillets` the uids of the
    fillets they make or edit, each checked built, then Fillet1, Mirror1 and
    the mirrored body (its volume `volume` where given). With `traced` (uids
    of fillets) the case runs with the dressup trace on (write_trace), and
    where it fails those fillets' traced steps and the tries past the narrow
    faces are printed. `then`: steps of the same run after the case's
    queries; the answers of its query steps, None when the run failed."""
    uids = list(fillets)
    queries = [{"query": "feature", "uid": uid} for uid in uids + [FILLET1, MIRROR]]
    queries.append({"query": "check_geometry", "bodies": [BODY], "intersections": False})
    queries.append({"query": "bodies", "volumes": True})
    found, said = run_case(cli, work, outcome.name, design,
                           list(steps) + [{"query": query} for query in queries] + list(then),
                           env=dump_env(work, outcome.name, bool(traced)))
    if not outcome.expect(found is not None, f"the run failed:\n{said}"):
        return None
    answers, after = found[:len(queries)], found[len(queries):]
    trace = write_trace(work, outcome.name, said) if traced else []
    for uid, feature in zip(uids + [FILLET1, MIRROR], answers):
        status = feature.get("status")
        words = error_words(feature)
        outcome.say(f"     {uid} ({feature.get('name')}): {status}{': ' + words[:TEXT] if words else ''}")
        outcome.expect(status in ("ok", "warning"), f"{uid} ({feature.get('name')}) is {status}: {words[:TEXT]}")
    results = {b.get("body"): b for b in (answers[-2] or {}).get("bodies") or []}
    body = results.get(BODY) or {}
    outcome.say(f"     {BODY}: {body.get('kind')}, valid {body.get('valid')}")
    outcome.expect(body.get("kind") == "solid" and body.get("valid") is True,
                   f"{BODY} is not one valid solid: {json.dumps(body)[:TEXT]}")
    found = {b.get("uid"): b.get("volume") for b in answers[-1] or []}.get(BODY)
    outcome.say(f"     {BODY}: volume {found} mm3")
    if volume is not None:
        outcome.expect(found is not None and abs(found - volume) < VOLUME_WITHIN,
                       f"{BODY} has the volume {found} mm3, not {volume:.3f}")
    for line in said.splitlines():
        if line.startswith("dressup-dump:"):
            outcome.say(f"     {line[:TEXT]}")
    if outcome.failures:
        # (Why each try past the narrow faces built nothing, mitcad#5873.)
        past = [line for line in trace
                if "past the narrow faces" in line or any(f" {uid}:" in line for uid in traced)]
        if len(past) > TRACE_SHOWN:
            outcome.say(f"     ... {len(past) - TRACE_SHOWN} earlier trace lines of the traced fillets")
        for line in past[-TRACE_SHOWN:]:
            outcome.say(f"     {line[:TEXT]}")
        ended = [line for line in trace if line.startswith(END_PLANES)]
        if len(ended) > TRACE_SHOWN:
            outcome.say(f"     ... {len(ended) - TRACE_SHOWN} earlier lines of the ends on planes")
        for line in ended[-TRACE_SHOWN:]:
            outcome.say(f"     {line[:TEXT]}")
    if outcome.failures:
        tries = [line for line in said.splitlines() if line.startswith("dressup-tries:")]
        if len(tries) > TRIES_SHOWN:
            outcome.say(f"     ... {len(tries) - TRIES_SHOWN} earlier fillet tries")
        for line in tries[-TRIES_SHOWN:]:
            outcome.say(f"     {line[:TEXT]}")
    return after


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    # (The rim's Fillet, the deck chain's concave edges and then its convex
    # ones: cli.fillet_drafted_deck_concave_first_reported, mitcad#6797.)
    parser.add_argument("--concave-first", action="store_true")
    # (The rim's Fillet and every deck edge in one more, listed both ways
    # round: cli.fillet_drafted_deck_one_fillet_reported, mitcad#6855.)
    parser.add_argument("--one-fillet", action="store_true")
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    features = {f.get("uid"): f for f in stored.get("features", [])}
    for uid, kind in ((FILLET1, "fillet"), (FILLET2, "fillet"), (MIRROR, "mirror")):
        check(features.get(uid, {}).get("type") == kind, f"the design's {uid} is no {kind}: {features.get(uid)}")
    check(not {FIRST, SECOND, THIRD} & set(features), f"the design has a feature {FIRST}, {SECOND} or {THIRD}")
    own = list(features[FILLET2].get("edges") or [])

    # The design as saved, then the edges after Fillet1. (Fillet1's own input
    # and the kernel's builds of it are written too: where it fails, they tell
    # whether the body came to it already spoiled or left it so, mitcad#6450.)
    saved = (FILLET1, FILLET2, MIRROR)
    answers, said = run_case(args.cli, work, "picked", design,
                             [{"query": {"query": "feature", "uid": uid}} for uid in saved]
                             + edges_at(marker_after(stored, FILLET1)),
                             env=dump_env(work, "picked", traced=True))
    check(answers is not None, f"the saved design did not open or its edges after Fillet1 could not be read:\n{said}")
    for feature in answers[:len(saved)]:
        print(f"saved: {feature.get('uid')} ({feature.get('name')}): {feature.get('status')}")
    if answers[0].get("status") != "ok":
        for line in said.splitlines():
            if line.startswith(("dressup-dump:", "dressup-tries:")) or (line.startswith(TRACE) and FILLET1 in line):
                print(f"     {line[:TEXT]}")
    check(answers[0].get("status") == "ok", f"Fillet1 is {answers[0].get('status')} as saved: {error_words(answers[0])}")
    rim, deck = picked("picked", answers[len(saved)])
    check(rim and deck, f"no rim ({len(rim)}) or no deck ({len(deck)}) edges after Fillet1")

    if args.concave_first:
        # The rim chain rounded after Fillet2, the deck's edges picked on the
        # body it leaves; then a Fillet of the concave ones and one of the
        # convex ones.
        first = {"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(rim)}
        answers, said = run_case(args.cli, work, "rim picked", design,
                                 [first] + edges_at(marker_after(stored, FILLET2) + 1),
                                 env=dump_env(work, "rim picked"))
        check(answers is not None, f"the edges after the rim's Fillet could not be read:\n{said}")
        again = picked("rim picked", answers[0], rounded=(FIRST,))
        concave, convex = concave_and_convex(again[1])
        check(concave and convex, f"{len(concave)} concave and {len(convex)} convex deck edges after the rim's Fillet")
        outcome = Outcome("concave then convex")
        rounded_case(args.cli, work, design, outcome,
                     [first, {"cmd": "add_feature", "after": FIRST, "uid": SECOND, "def": fillet(concave)},
                      {"cmd": "add_feature", "after": SECOND, "uid": THIRD, "def": fillet(convex)}],
                     [FIRST, SECOND, THIRD, FILLET2], traced=(SECOND, THIRD), volume=CONCAVE_THEN_CONVEX_VOLUME)
        print(f"{'ok  ' if not outcome.failures else 'FAIL'} {outcome.name}")
        for line in outcome.lines:
            print(line)
        if outcome.failures:
            fail(f"{len(outcome.failures)} findings:\n" + "\n".join(outcome.failures))
        print("fillet drafted deck concave first reported: the slanted top's concave edges and then its convex ones "
              "rounded at 6 mm after the rims, Mirror1 rebuilt, one valid solid of the exact volume")
        return 0

    if args.one_fillet:
        # The rim chain rounded after Fillet2, the deck's edges picked on the
        # body it leaves, all in one more Fillet.
        first = {"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(rim)}
        answers, said = run_case(args.cli, work, "rim picked", design,
                                 [first] + edges_at(marker_after(stored, FILLET2) + 1),
                                 env=dump_env(work, "rim picked"))
        check(answers is not None, f"the edges after the rim's Fillet could not be read:\n{said}")
        again = picked("rim picked", answers[0], rounded=(FIRST,))
        concave, convex = concave_and_convex(again[1])
        check(concave and convex, f"{len(concave)} concave and {len(convex)} convex deck edges after the rim's Fillet")
        failures = []
        for name, listed in (("concave listed first", concave + convex), ("convex listed first", convex + concave)):
            outcome = Outcome(name)
            rounded_case(args.cli, work, design, outcome,
                         [first, {"cmd": "add_feature", "after": FIRST, "uid": SECOND, "def": fillet(listed)}],
                         [FIRST, SECOND, FILLET2], traced=(SECOND,), volume=RIM_THEN_DECK_VOLUME)
            print(f"{'ok  ' if not outcome.failures else 'FAIL'} {outcome.name}")
            for line in outcome.lines:
                print(line)
            failures += outcome.failures
        if failures:
            fail(f"{len(failures)} findings:\n" + "\n".join(failures))
        print("fillet drafted deck one fillet reported: all the slanted top's edges rounded at 6 mm in one Fillet after "
              "the rims, listed either way round, Mirror1 rebuilt, one valid solid of the exact volume")
        return 0

    outcomes = []
    together = Outcome("together")
    definition = dict(features[FILLET2])
    definition = {k: v for k, v in definition.items() if k not in ("uid", "name", "component")}
    definition["edges"] = own + rim + deck
    rounded_case(args.cli, work, design, together,
                 [{"cmd": "edit_feature", "uid": FILLET2, "def": definition}], [FILLET2])
    outcomes.append(together)

    after_first = marker_after(stored, FILLET2) + 1
    for one, two, chain, other, traced, volume, both in (
            ("rim", "deck", rim, 1, (), RIM_VOLUME, RIM_THEN_DECK_VOLUME),
            ("deck", "rim", deck, 0, (FIRST,), DECK_VOLUME, DECK_THEN_RIM_VOLUME)):
        first = {"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(chain)}
        alone, outcome = Outcome(f"{one} alone"), Outcome(f"{one} then {two}")
        outcomes += [alone, outcome]
        after = rounded_case(args.cli, work, design, alone, [first], [FIRST, FILLET2], traced, volume=volume,
                             then=edges_at(after_first))
        if not outcome.expect(after is not None, "the edges after the first fillet could not be read"):
            continue
        again = picked(f"{outcome.name} picked", after[0], rounded=(FIRST,))
        second = again[other]
        if not outcome.expect(second, "no edges of the second chain left after the first fillet"):
            continue
        rounded_case(args.cli, work, design, outcome,
                     [first, {"cmd": "add_feature", "after": FIRST, "uid": SECOND, "def": fillet(second)}],
                     [FIRST, SECOND, FILLET2], (FIRST, SECOND), volume=both)

    failures = []
    for outcome in outcomes:
        print(f"{'ok  ' if not outcome.failures else 'FAIL'} {outcome.name}")
        for line in outcome.lines:
            print(line)
        failures += outcome.failures
    if failures:
        fail(f"{len(failures)} findings:\n" + "\n".join(failures))
    print("fillet drafted rims reported: the whole selection, each chain's own Fillet and the other chain's after it "
          "rounded at 6 mm, Mirror1 rebuilt, one valid solid of the exact volume")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

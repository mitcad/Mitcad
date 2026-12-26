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
(y = 0). The cases, each one mitcad-cli run on the design:

- `together`: Fillet2 edited to round its edge and every RIM and DECK edge;
- `rim alone`, `deck alone`: a Fillet of each chain after Fillet2;
- `rim then deck`, `deck then rim`: a Fillet of one chain after Fillet2 and
  one of the other after it, its edges picked again on the body the first
  left (the first one's roundings count as walls), as the reporter tried.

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

With `--deck-alone` (cli.fillet_drafted_deck_reported, mitcad#5873) only
the edges are picked and the DECK chain rounded in a Fillet of its own
after Fillet2, traced, with the same requirements.

  python3 fillet-drafted-rims-reported-test.py --cli <mitcad-cli> --work <folder> [--deck-alone]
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
                "MITCAD_DRESSUP_DUMP_ONLY": ",".join((FILLET1, FILLET2, FIRST, SECOND)),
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


def run_case(cli, work, case, design, steps, queries, env=None):
    """mitcad-cli run of `steps` on `design` with `queries` asked after
    them: (the answers or None when the run failed, its standard error)."""
    name = case.replace(" ", "-")
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5830: {case}."}] + list(steps), f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    done = timed_run(case, arguments, env=env)
    if done.returncode != 0:
        said = ((done.stdout or "") + (done.stderr or "")).strip().splitlines()
        return None, "\n".join(said[-12:])
    return [load(path) for path in answers], done.stderr or ""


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


def picked(cli, work, case, design, steps, position, rounded=()):
    """The RIM and DECK edges on BODY after `steps` with the marker at
    `position`, or None when the run failed."""
    query = {"query": "edges", "body": BODY, "geometry": True}
    answers, said = run_case(cli, work, case, design, list(steps) + [{"cmd": "set_marker", "position": position}],
                             [query])
    if answers is None:
        print(f"FAIL {case}: the run failed:\n{said}")
        return None
    rim, deck = chains(edges_of(answers[0]), rounded)
    print(f"{case}: {len(rim)} rim edges and {len(deck)} deck edges")
    for name in rim + deck:
        print(f"     {name[:TEXT]}")
    return rim, deck


def rounded_case(cli, work, design, outcome, steps, fillets, traced=(), volume=None):
    """`steps` run on the design with the dump on; `fillets` the uids of the
    fillets they make or edit, each checked built, then Fillet1, Mirror1 and
    the mirrored body (its volume `volume` where given). With `traced` (uids
    of fillets) the case runs with the dressup trace on (write_trace), and
    where it fails those fillets' traced steps and the tries past the narrow
    faces are printed."""
    uids = list(fillets)
    queries = [{"query": "feature", "uid": uid} for uid in uids + [FILLET1, MIRROR]]
    queries.append({"query": "check_geometry", "bodies": [BODY], "intersections": False})
    queries.append({"query": "bodies", "volumes": True})
    answers, said = run_case(cli, work, outcome.name, design, steps, queries,
                             env=dump_env(work, outcome.name, bool(traced)))
    if not outcome.expect(answers is not None, f"the run failed:\n{said}"):
        return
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    # (Only the deck chain's own Fillet after Fillet2, with the trace:
    # cli.fillet_drafted_deck_reported, mitcad#5873.)
    parser.add_argument("--deck-alone", action="store_true")
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    features = {f.get("uid"): f for f in stored.get("features", [])}
    for uid, kind in ((FILLET1, "fillet"), (FILLET2, "fillet"), (MIRROR, "mirror")):
        check(features.get(uid, {}).get("type") == kind, f"the design's {uid} is no {kind}: {features.get(uid)}")
    check(FIRST not in features and SECOND not in features, f"the design has a feature {FIRST} or {SECOND}")
    own = list(features[FILLET2].get("edges") or [])

    if args.deck_alone:
        # The deck chain picked after Fillet1 and rounded in a Fillet of its
        # own after Fillet2: built, Fillet1 kept, Mirror1 rebuilt, one valid
        # solid; the trace written and, where it fails, its steps printed.
        edges = picked(args.cli, work, "picked", design, [], marker_after(stored, FILLET1))
        if edges is None:
            fail("the edges after Fillet1 could not be read")
        check(edges[1], "no deck edges after Fillet1")
        outcome = Outcome("deck alone")
        rounded_case(args.cli, work, design, outcome,
                     [{"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(edges[1])}],
                     [FIRST, FILLET2], traced=(FIRST,), volume=DECK_VOLUME)
        print(f"{'ok  ' if not outcome.failures else 'FAIL'} {outcome.name}")
        for line in outcome.lines:
            print(line)
        if outcome.failures:
            fail(f"{len(outcome.failures)} findings:\n" + "\n".join(outcome.failures))
        print("fillet drafted deck reported: the slanted top's chain rounded at 6 mm in a Fillet of its own, "
              "Mirror1 rebuilt, one valid solid")
        return 0

    # The design as saved. (Fillet1's own input and the kernel's builds of it
    # are written too: where it fails, they tell whether the body came to it
    # already spoiled or left it so, mitcad#6450.)
    answers, said = run_case(args.cli, work, "saved", design, [],
                             [{"query": "feature", "uid": uid} for uid in (FILLET1, FILLET2, MIRROR)],
                             env=dump_env(work, "saved", traced=True))
    check(answers is not None, f"the saved design did not open:\n{said}")
    for feature in answers:
        print(f"saved: {feature.get('uid')} ({feature.get('name')}): {feature.get('status')}")
    if answers[0].get("status") != "ok":
        for line in said.splitlines():
            if line.startswith(("dressup-dump:", "dressup-tries:")) or (line.startswith(TRACE) and FILLET1 in line):
                print(f"     {line[:TEXT]}")
    check(answers[0].get("status") == "ok", f"Fillet1 is {answers[0].get('status')} as saved: {error_words(answers[0])}")

    edges = picked(args.cli, work, "picked", design, [], marker_after(stored, FILLET1))
    if edges is None:
        fail("the edges after Fillet1 could not be read")
    rim, deck = edges
    check(rim and deck, f"no rim ({len(rim)}) or no deck ({len(deck)}) edges after Fillet1")

    outcomes = []
    together = Outcome("together")
    definition = dict(features[FILLET2])
    definition = {k: v for k, v in definition.items() if k not in ("uid", "name", "component")}
    definition["edges"] = own + rim + deck
    rounded_case(args.cli, work, design, together,
                 [{"cmd": "edit_feature", "uid": FILLET2, "def": definition}], [FILLET2])
    outcomes.append(together)

    for label, chain, traced, volume in (("rim alone", rim, (), RIM_VOLUME), ("deck alone", deck, (FIRST,), DECK_VOLUME)):
        outcome = Outcome(label)
        rounded_case(args.cli, work, design, outcome,
                     [{"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(chain)}], [FIRST, FILLET2],
                     traced, volume=volume)
        outcomes.append(outcome)

    after_first = marker_after(stored, FILLET2) + 1
    for label, chain, other, volume in (("rim then deck", rim, 1, RIM_THEN_DECK_VOLUME),
                                        ("deck then rim", deck, 0, DECK_THEN_RIM_VOLUME)):
        outcome = Outcome(label)
        first = {"cmd": "add_feature", "after": FILLET2, "uid": FIRST, "def": fillet(chain)}
        again = picked(args.cli, work, f"{label} picked", design, [first], after_first, rounded=(FIRST,))
        if not outcome.expect(again is not None, "the edges after the first fillet could not be read"):
            outcomes.append(outcome)
            continue
        second = again[other]
        if not outcome.expect(second, "no edges of the second chain left after the first fillet"):
            outcomes.append(outcome)
            continue
        rounded_case(args.cli, work, design, outcome,
                     [first, {"cmd": "add_feature", "after": FIRST, "uid": SECOND, "def": fillet(second)}],
                     [FIRST, SECOND, FILLET2], (FIRST, SECOND), volume=volume)
        outcomes.append(outcome)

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

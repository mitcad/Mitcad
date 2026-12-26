# SPDX-License-Identifier: MIT
"""A second Wrap Body of a ring that an earlier wrap made, on the reporter's
design of MitCad Cloud report 2249 (mitcad#5803; never committed), built
by the real kernel.

The design is the reporter's `.mitcad` in `cloud-2249/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its zip's) and copied
into the work folder. WrapBody1 (F50) bends a tile round the x axis,
CircularPattern1 (F51) repeats it 11 times over 360 degrees and Combine2
joins the copies into Body8 (F51.b1), a ring about x. Extrude3 (F73) joins
a 0.0001 mm thin rectangle on a plane square to y through the ring,
Extrude5 cuts its middle out of the ring's hole, and Move11 moves the ring
120 mm along y. The reporter then started a second Wrap Body: Body8, the
neutral face one of Extrude3's flat faces (square to y, 120 mm from the
z axis), the axis the origin's z axis, Bend By the distance to the axis,
Flip off. Their Linux machine took it; MitCad 0.93.0 on Windows refused the
preview with "the body could not be wrapped: its bent faces do not make a
valid body". The failed wrap is not in the file.

The picks are those the report gives: Extrude3's planar faces square to y
on Body8 (the largest of them is the neutral face, NEUTRAL, which the test
checks; the wrap's frame is the same for each, as they lie in one plane
within 0.0001 mm), the axis `z`. Each part is one mitcad-cli run, which
opens the design once and asks its questions between its steps
(mitcad#6594: the whole took 244 s, most of it four openings).

The part `wrap` (cli.wrap_body_again_reported), the report's scenario:

- before: the statuses of WrapBody1 and the features after it, Body8's
  volume, centre, faces and their names, and OCCT's check of it;
- the second wrap (preview, then added, uid F900): ok; Body8 one solid with
  as many faces as before under the same names, valid where it was valid
  before, of the volume the map's stretch gives (its volume times
  1 + h / R at its centre's distance h from the neutral plane, within a
  relative 1e-5); WrapBody1 and the features after it with the statuses
  they had.

The part `recompute` (cli.wrap_body_again_recompute_reported, run twice a
day: tools/test-categories.tsv): the wrap added, then Recompute All, which
evaluates the whole design again; Body8 of the same volume (within a
relative 1e-6), faces and names and the features with the same statuses.

The design saved with the second wrap and opened again is
wrap-ring-pattern-reopen-reported-test.py's, which patterns the bent ring
besides.

The wrap's "space map:" lines (the steps of the shared bend,
geometry/src/space_map.cpp) are printed from every run, passed or failed,
so that a check's log on any platform shows where the bend stands; a
refused wrap's message names the failing step in words (mitcad#5803).

Skipped when the folder or the design is not there.

  python3 wrap-body-again-reported-test.py --cli <mitcad-cli> --work <folder> --part wrap|recompute
"""

import argparse
import json
import os
import re
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "cloud-2249"
IDS = ("34cebc7f", "afe81895")  # the design, the report's zip
SKIP = "wrap body again reported: skipped"

BODY = "F51.b1"  # Body8
SLAB = "F73:"  # Extrude3's faces
AXIS = "z"
NEW = "F900"  # the second wrap
LATER = ["F50", "F51", "F67", "F70", "F73", "F78", "F76", "F79"]  # WrapBody1 and the features after it
SQUARE = 1e-9  # a normal along y
TOLERANCE = 1e-5  # relative, of volumes
SAME = 1e-6  # relative: a recomputed body's volume
# The neutral face, the largest of Extrude3's flat faces square to y (the
# test checks that it still is).
NEUTRAL = "F73:end(r{c3[c6,c4],c4[c3,c5],c5[c4,c6],c6[c5,c3]})"
WRAP = {"type": "wrap_body", "bodies": [BODY], "neutral": {"body": BODY, "face": NEUTRAL}, "axis": AXIS}
# `run --timings`: a script step's time; those of a second or more printed.
SCRIPT_STEP = re.compile(r"^Timing (steps\[\d+\] .*): ([0-9.]+) ms$")

BODIES = {"query": "bodies", "properties": True}
FACES = {"query": "faces", "body": BODY}
PLANES = {"query": "faces", "body": BODY, "geometry": True, "surface": "plane"}
CHECK = {"query": "check_geometry", "bodies": [BODY], "intersections": False}


def run_case(name, cli, work, design, steps):
    """mitcad-cli run of `steps` on `design`: the answers of the steps that
    are queries, in turn; the test fails when the run does. Its "space
    map:" lines and its script's steps of a second or more printed either
    way."""
    script = os.path.join(work, f"{name}-script.json")
    steps = [{"comment": f"mitcad#5803: {name}."}] + list(steps)
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    answers = os.path.join(work, f"{name}-answers.json")
    done = timed_run(name, [cli, "run", script, "--open", design, "--timings", "--answers", answers])
    output = (done.stdout or "") + (done.stderr or "")
    for line in output.splitlines():
        m = SCRIPT_STEP.match(line)
        if m and float(m.group(2)) >= 1000.0:
            print(f"  script {m.group(1)}: {float(m.group(2)) / 1000.0:.1f} s")
        if line.startswith("space map: "):
            print(f"     {name}: {line}")
    if done.returncode != 0:
        lines = [line for line in output.splitlines() if line and not line.startswith(("space map: ", "Timing "))]
        fail(f"{name}: mitcad-cli run failed:\n  " + "\n  ".join(lines[-15:]))
    return [answer for step, answer in zip(steps, load(answers)) if "query" in step]


def body_of(answer):
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    found = [b for b in bodies or [] if b.get("uid") == BODY]
    check(len(found) == 1, f"{len(found)} bodies {BODY} in the answer")
    return found[0]


def names_of(answer):
    faces = answer.get("faces", answer) if isinstance(answer, dict) else answer
    return sorted(n for f in faces or [] for n in f.get("names") or [])


def checked(answer):
    """OCCT's check of Body8: (kind, valid)."""
    found = [b for b in (answer or {}).get("bodies") or [] if b.get("body") == BODY]
    check(len(found) == 1, f"Body8 not checked: {str(answer)[:300]}")
    return found[0].get("kind"), found[0].get("valid")


def statuses(answers):
    return {uid: (a or {}).get("status") for uid, a in zip(LATER, answers)}


def add_wrap():
    return [{"cmd": "add_feature", "uid": NEW, "def": WRAP}, {"expect": {"feature": NEW, "status": "ok"}}]


def asked(*queries):
    """The queries as steps, with those of the later features' statuses."""
    return [{"query": q} for q in queries] + [{"query": {"query": "feature", "uid": uid}} for uid in LATER]


def wrap_case(cli, work, design):
    """The report's scenario: the wrap previewed and added."""
    before_steps = asked(BODIES, FACES, PLANES, CHECK)
    after_steps = asked(BODIES, FACES, CHECK)
    answers = run_case("wrapped", cli, work, design,
                       before_steps
                       + [{"expect": {"body": BODY, "has_face": NEUTRAL, "explain": [PLANES]}},
                          {"preview": {"cmd": "add_feature", "def": WRAP}}]
                       + add_wrap() + after_steps)
    first, last = answers[:len(before_steps)], answers[len(before_steps):]

    # Body8 at the end of Move11, as the reporter had it.
    body = body_of(first[0])
    check(body.get("kind") == "solid", f"Body8 is {body.get('kind')}, not a solid")
    names = names_of(first[1])
    planes = first[2].get("faces", first[2]) if isinstance(first[2], dict) else first[2]
    kind, valid = checked(first[3])
    before = statuses(first[4:])
    volume = float(body["volume"])
    centre = body["center"]

    # The neutral face: the largest of Extrude3's planar faces square to y.
    slab = [f for f in planes or [] if any(n.startswith(SLAB) for n in f.get("names") or [])
            and "normal" in f and abs(abs(f["normal"][1]) - 1.0) <= SQUARE]
    neutral = next((f for f in slab if NEUTRAL in f["names"]), None)
    if neutral is None:
        listed = [(f.get("names"), f.get("normal")) for f in planes or [] if "normal" in f]
        fail(f"the neutral face is no planar face of Extrude3 square to y; Body8's planar faces: {str(listed)[:1500]}")
    largest = max(f.get("area", 0.0) for f in slab)
    check(neutral.get("area", 0.0) >= largest * (1.0 - TOLERANCE),
          f"the neutral face is {neutral.get('area')} mm2, the largest of Extrude3's flat faces {largest} mm2")
    level = neutral["origin"][1]
    radius = abs(level)
    away = 1.0 if level > 0.0 else -1.0
    h = (centre[1] - level) * away
    print(f"ok   the picks: Body8 ({body['faces']} faces, {volume:.6f} mm3, {kind}, valid {valid}); "
          f"the neutral face {NEUTRAL} ({neutral.get('area', 0.0):.4f} mm2, normal "
          f"{neutral['normal']}, at y = {level:.6f}) of {len(slab)} such faces; the axis {AXIS}: R = {radius:.6f} mm")
    print(f"     before: {json.dumps(before)}")

    expected = volume * (1.0 + h / radius)
    wrapped = body_of(last[0])
    check(wrapped.get("kind") == "solid", f"the wrapped Body8 is {wrapped.get('kind')}, not a solid")
    check(wrapped.get("faces") == body["faces"], f"the wrapped Body8 has {wrapped.get('faces')} faces, "
                                                 f"not {body['faces']}")
    check(names_of(last[1]) == names, "the wrapped Body8's face names differ from Body8's before the wrap")
    kind_after, valid_after = checked(last[2])
    check(kind_after == "solid", f"OCCT's check: the wrapped Body8 is {kind_after}")
    check(valid_after or not valid, "the wrapped Body8 is not valid, Body8 was")
    got = float(wrapped["volume"])
    check(abs(got - expected) <= TOLERANCE * expected,
          f"the wrapped Body8 is {got} mm3, the stretch gives {expected} (Body8 {volume} mm3, h {h} mm)")
    after = statuses(last[3:])
    check(after == before, f"the earlier features' statuses changed: {json.dumps(after)}")
    print(f"ok   wrapped again: one solid of {got:.6f} mm3 ({expected:.6f} expected), "
          f"{wrapped['faces']} faces under their names, valid {valid_after}")


def recompute_case(cli, work, design):
    """The added wrap the same after Recompute All."""
    state = asked(BODIES, FACES)
    answers = run_case("recomputed", cli, work, design,
                       add_wrap() + state
                       + [{"cmd": "recompute", "all": True}, {"expect": {"feature": NEW, "status": "ok"}}] + state)
    first, last = answers[:len(state)], answers[len(state):]
    made, again = body_of(first[0]), body_of(last[0])
    check(again.get("kind") == "solid" and again.get("faces") == made.get("faces"),
          f"recomputed: Body8 is {again.get('kind')} of {again.get('faces')} faces, not a solid of {made.get('faces')}")
    volume, got = float(made["volume"]), float(again["volume"])
    check(abs(got - volume) <= SAME * volume, f"recomputed: Body8 is {got} mm3, not {volume}")
    check(names_of(last[1]) == names_of(first[1]), "recomputed: Body8's face names differ")
    before, after = statuses(first[2:]), statuses(last[2:])
    check(after == before, f"recomputed: the earlier features' statuses changed: {json.dumps(after)}")
    print(f"ok   the wrapped Body8 of {got:.6f} mm3 and the features before it the same after a recompute")


CASES = {"wrap": wrap_case, "recompute": recompute_case}


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=CASES)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0
    stored = load(design)
    check(any(f.get("name") == "WrapBody1" and f.get("type") == "wrap_body" for f in stored["features"]),
          "the design has no WrapBody1")
    check(sum(f.get("type") == "wrap_body" for f in stored["features"]) == 1,
          "the design holds a second wrap already")
    CASES[options.part](options.cli, work, design)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

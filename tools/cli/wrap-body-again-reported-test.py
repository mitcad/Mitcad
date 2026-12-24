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

The test resolves the picks as the report gives them and records them:
Extrude3's planar faces square to y on Body8 (the largest of them is the
neutral face; the wrap's frame is the same for each, as they lie in one
plane within 0.0001 mm), the axis `z`. Then, by mitcad-cli run on the
design:

- before: the statuses of WrapBody1 and the features after it, Body8's
  volume, centre, faces and their names, and OCCT's check of it;
- the second wrap (preview, then added, uid F900): ok; Body8 one solid with
  as many faces as before under the same names, valid where it was valid
  before, of the volume the map's stretch gives (its volume times
  1 + h / R at its centre's distance h from the neutral plane, within a
  relative 1e-5); WrapBody1 and the features after it with the statuses
  they had; the same after a recompute and after the design is saved and
  opened again.

The wrap's "space map:" lines (the steps of the shared bend,
geometry/src/space_map.cpp) are printed from every run, passed or failed,
so that a check's log on any platform shows where the bend stands; a
refused wrap's message names the failing step in words (mitcad#5803).

Skipped when the folder or the design is not there.

  python3 wrap-body-again-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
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

BODIES = {"query": "bodies", "properties": True}
FACES = {"query": "faces", "body": BODY}
PLANES = {"query": "faces", "body": BODY, "geometry": True, "surface": "plane"}
CHECK = {"query": "check_geometry", "bodies": [BODY], "intersections": False}


def run_case(name, cli, work, design, steps, queries=(), save=None):
    """mitcad-cli run of `steps` on `design` with `queries` asked after it:
    (whether it ran, the answers, its output); its "space map:" lines
    printed either way."""
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5803: {name}."}] + list(steps), f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(name, arguments)
    output = (done.stdout or "") + (done.stderr or "")
    for line in output.splitlines():
        if line.startswith("space map: "):
            print(f"     {name}: {line}")
    if done.returncode != 0:
        return False, [], output
    return True, [load(path) for path in answers], output


def ran_or_fail(what, ran, output):
    if not ran:
        lines = [line for line in output.splitlines() if line and not line.startswith("space map: ")]
        fail(f"{what}: mitcad-cli run failed:\n  " + "\n  ".join(lines[-15:]))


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


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0
    stored = load(design)
    check(any(f.get("name") == "WrapBody1" and f.get("type") == "wrap_body" for f in stored["features"]),
          "the design has no WrapBody1")
    check(sum(f.get("type") == "wrap_body" for f in stored["features"]) == 1,
          "the design holds a second wrap already")
    feature_queries = [{"query": "feature", "uid": uid} for uid in LATER]

    # Body8 at the end of Move11, as the reporter had it.
    ran, answers, output = run_case("before", cli, work, design, [],
                                    [BODIES, FACES, PLANES, CHECK] + feature_queries)
    ran_or_fail("the design as it is", ran, output)
    body = body_of(answers[0])
    check(body.get("kind") == "solid", f"Body8 is {body.get('kind')}, not a solid")
    names = names_of(answers[1])
    planes = answers[2].get("faces", answers[2]) if isinstance(answers[2], dict) else answers[2]
    kind, valid = checked(answers[3])
    before = statuses(answers[4:])
    volume = float(body["volume"])
    centre = body["center"]

    # The neutral face: Extrude3's planar faces square to y.
    slab = [f for f in planes or [] if any(n.startswith(SLAB) for n in f.get("names") or [])
            and "normal" in f and abs(abs(f["normal"][1]) - 1.0) <= SQUARE]
    if not slab:
        listed = [(f.get("names"), f.get("normal")) for f in planes or [] if "normal" in f]
        fail(f"Body8 has no planar face of Extrude3 square to y; its planar faces: {str(listed)[:1500]}")
    neutral = max(slab, key=lambda f: f.get("area", 0.0))
    level = neutral["origin"][1]
    radius = abs(level)
    away = 1.0 if level > 0.0 else -1.0
    h = (centre[1] - level) * away
    print(f"ok   the picks: Body8 ({body['faces']} faces, {volume:.6f} mm3, {kind}, valid {valid}); "
          f"the neutral face {neutral['names'][0]} ({neutral.get('area', 0.0):.4f} mm2, normal "
          f"{neutral['normal']}, at y = {level:.6f}) of {len(slab)} such faces "
          f"({', '.join(f['names'][0] for f in slab)}); the axis {AXIS}: R = {radius:.6f} mm")
    print(f"     before: {json.dumps(before)}")

    wrap = {"type": "wrap_body", "bodies": [BODY], "neutral": {"body": BODY, "face": neutral["names"][0]},
            "axis": AXIS}
    expected = volume * (1.0 + h / radius)
    steps = [
        {"preview": {"cmd": "add_feature", "def": wrap}},
        {"cmd": "add_feature", "uid": NEW, "def": wrap},
        {"expect": {"feature": NEW, "status": "ok"}},
        {"expect": {"body": BODY, "faces": body["faces"]}},
        {"cmd": "recompute", "all": True},
        {"expect": {"feature": NEW, "status": "ok"}},
        {"expect": {"body": BODY, "faces": body["faces"]}},
    ]
    saved = os.path.join(work, "wrapped-again.mitcad")
    ran, answers, output = run_case("wrapped", cli, work, design, steps,
                                    [BODIES, FACES, CHECK, {"query": "feature", "uid": NEW}] + feature_queries,
                                    save=saved)
    ran_or_fail("the second wrap (preview, add, recompute)", ran, output)
    wrapped = body_of(answers[0])
    check(wrapped.get("kind") == "solid", f"the wrapped Body8 is {wrapped.get('kind')}, not a solid")
    check(names_of(answers[1]) == names, "the wrapped Body8's face names differ from Body8's before the wrap")
    kind_after, valid_after = checked(answers[2])
    check(kind_after == "solid", f"OCCT's check: the wrapped Body8 is {kind_after}")
    check(valid_after or not valid, "the wrapped Body8 is not valid, Body8 was")
    got = float(wrapped["volume"])
    check(abs(got - expected) <= TOLERANCE * expected,
          f"the wrapped Body8 is {got} mm3, the stretch gives {expected} (Body8 {volume} mm3, h {h} mm)")
    after = statuses(answers[4:])
    check(after == before, f"the earlier features' statuses changed: {json.dumps(after)}")
    print(f"ok   wrapped again: one solid of {got:.6f} mm3 ({expected:.6f} expected), "
          f"{wrapped['faces']} faces under their names, valid {valid_after}; the same after a recompute")

    ran, answers, output = run_case("reopened", cli, work, saved, [{"expect": {"feature": NEW, "status": "ok"}}],
                                    [BODIES, FACES])
    ran_or_fail("the saved design opened again", ran, output)
    again = body_of(answers[0])
    check(abs(float(again["volume"]) - got) <= 1e-6 * got, f"reopened: Body8 is {again['volume']} mm3, not {got}")
    check(names_of(answers[1]) == names, "reopened: Body8's face names differ")
    print("ok   the saved design opens again with the same Body8")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")

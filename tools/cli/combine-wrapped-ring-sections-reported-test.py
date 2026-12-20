# SPDX-License-Identifier: MIT
"""Combine Join on sections of a wrapped ring (mitcad#5744, MitCad Cloud
report 2223; the design is never committed), with the real kernel.

The design is the reporter's `.mitcad` in `cloud-2223/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its archive's). A woven
mat of pipes with a 1 mm band on one side (F2.b0) is bent round the z axis
by Wrap Body (F16) and repeated 17 times over 360 degrees by Circular
Pattern (F17: F17.b0 .. F17.b15 after the seed, each next to the one before,
F17.b15 next to the seed again). Combine3 .. Combine7 (F18, F21 .. F24) join
the copies into four sections round the ring: F2.b0 (Body1, the seed and
F17.b0 .. b7), F17.b8 (Body16, with b9), F17.b14 (Body22, with b10 .. b13)
and F17.b15 (Body23). The reporter's Join of two of them failed with "the
union of the shapes gave an empty result".

What the test records and checks (each case on its own opening of the
design; every case runs and the test fails at the end with all that went
wrong):

- the copies (the five combines deleted): the seed and its 16 copies are
  each one valid solid of the seed's volume; neighbours round the ring
  touch, and the ones that share material are neighbours, each seam by as
  much as the others (printed: what the sections meet with);
- the saved sections: four valid solids; the neighbours (F2.b0 and F17.b8,
  F17.b8 and F17.b14, F17.b14 and F17.b15, F17.b15 and F2.b0) touch, the
  other two pairs lie apart (printed: their distances and the material
  they share);
- each pair of neighbours joined, either one the target: the preview is
  ok; the join keeps the target's id, takes the tool, gives one valid
  solid holding the volume of both less what they share (both are held:
  nothing lost) and as much face area as both within the faces at the
  seam, the band's (F14) and the pipes' (F2) faces in it; a recompute, and
  the design saved and opened again, give the same body; where the join
  fails, the trace of the shared union (MITCAD_UNION_TRACE) is printed,
  its shapes are written as BREP files (MITCAD_UNION_DUMP, in the work
  folder's `dump/`), and the failed feature is checked to leave the target
  and the tool as they were;
- each pair that lies apart joined, either one the target: the preview is
  ok, the target keeps its volume and the tool stays a separate body of
  its own volume (the Join's piece), both valid.

Skipped when the folder or the design is not there.

  python3 combine-wrapped-ring-sections-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import concurrent.futures
import json
import os
import sys

from reported_designs import find_design, load, timed_run

FOLDER = "cloud-2223"
IDS = ("92c814d2", "ba640334")  # the design, the report's zip
SKIP = "combine wrapped ring sections reported: skipped"

SECTIONS = ["F2.b0", "F17.b8", "F17.b14", "F17.b15"]
NAMES = {"F2.b0": "Body1", "F17.b8": "Body16", "F17.b14": "Body22", "F17.b15": "Body23"}
NEIGHBOURS = [("F2.b0", "F17.b8"), ("F17.b8", "F17.b14"), ("F17.b14", "F17.b15"), ("F17.b15", "F2.b0")]
APART = [("F2.b0", "F17.b14"), ("F17.b8", "F17.b15")]
RING = ["F2.b0"] + [f"F17.b{k}" for k in range(16)]  # round the ring
COMBINES = ["F24", "F23", "F22", "F21", "F18"]  # deleted latest first
NEW = "F900"  # the joins of the test

CONTACT = 1e-3  # mm: touching
FAR = 1.0  # mm: lying apart
COMMON = 1e-6  # mm3: material in common
SAME = 1e-6  # relative: volumes of the same shape
HELD = 1e-5  # relative: the joined volume, both bodies less what they share
SEAM_AREA = 0.02  # relative: the faces at a seam that a join takes away
SEAMS_AGREE = 1e-3  # relative: the seams' shared material
TRACE_LINES = 80  # lines of the union's trace printed for a failure
WORKERS = 2  # openings of the design at a time

BODIES = {"query": "bodies", "properties": True}


def join(target, tool):
    return {"type": "combine", "target": target, "tools": [tool], "operation": "join"}


def geometry(uids):
    return {"query": "check_geometry", "bodies": uids, "intersections": False}


def interference(uids):
    return {"query": "interference", "bodies": uids, "min_volume": COMMON}


def measure(a, b):
    return {"query": "measure", "a": {"body": a}, "b": {"body": b}}


def faces(uid):
    return {"query": "faces", "body": uid}


class Case:
    """One opening of the design: its lines, printed together when it ends,
    and what went wrong in it."""

    def __init__(self, name):
        self.name = name
        self.lines = []
        self.failures = []

    def say(self, text):
        self.lines.append(text)

    def check(self, condition, message):
        if not condition:
            self.failures.append(f"{self.name}: {message}")
            self.lines.append(f"FAIL {self.name}: {message}")
        return condition


def run_case(case, cli, work, design, steps, queries=(), save=None, env=None):
    """mitcad-cli run of the script `steps` on `design` with the queries
    asked after it: (whether it ran, the answers, its output); the caller
    records a failed run in `case`, whose name names the run's files."""
    script = os.path.join(work, f"{case.name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5744: {case.name}."}] + list(steps), f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{case.name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{case.name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(case.name, arguments, env=env)
    output = (done.stdout or "") + (done.stderr or "")
    if done.returncode != 0:
        return False, [], output
    return True, [load(path) for path in answers], output


def bodies_of(answer):
    found = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    return {b.get("uid"): b.get("properties") or b for b in found or []}


def number(body, key):
    value = (body or {}).get(key)
    return float(value) if isinstance(value, (int, float)) else None


def checked_bodies(case, answer, uids):
    """Each body one valid solid with no finding that makes it invalid."""
    results = {b.get("body"): b for b in (answer or {}).get("bodies") or []}
    for uid in uids:
        body = results.get(uid)
        if not case.check(body is not None, f"{uid} not checked: {str(answer)[:300]}"):
            continue
        case.check(body.get("kind") == "solid", f"{uid} is no solid: {body}")
        case.check(body.get("valid") is True, f"{uid} is not valid: {body}")
    bad = [f for f in (answer or {}).get("findings") or []
           if f.get("body") in uids and f.get("severity") == "invalid"]
    case.check(not bad, f"findings that make a solid invalid: {str(bad)[:600]}")


def common_of(answer, a, b):
    for pair in (answer or {}).get("pairs") or []:
        if {pair.get("a"), pair.get("b")} == {a, b}:
            return float(pair.get("volume") or 0.0)
    return 0.0


def distance_of(answer):
    between = (answer or {}).get("between") if isinstance(answer, dict) else None
    if not isinstance(between, dict) or not isinstance(between.get("distance"), (int, float)):
        return None
    return float(between["distance"])


def trace_of(output):
    """The shared union's trace in a run's output, its last lines."""
    lines = [line for line in output.splitlines() if line.startswith("union-trace: ")]
    return lines[-TRACE_LINES:]


def error_lines(output):
    """The lines of a failed run without the union's trace."""
    lines = [line for line in output.splitlines() if line and not line.startswith("union-trace: ")]
    return lines[-12:]


def copies_case(cli, work, design):
    """The seed and its copies before the combines: valid, alike, and how
    the neighbours meet."""
    case = Case("copies")
    steps = [{"cmd": "delete_feature", "uid": uid} for uid in COMBINES]
    ran, answers, output = run_case(case, cli, work, design, steps,
                                    [BODIES, geometry(RING), interference(RING),
                                     measure(RING[0], RING[1]), measure(RING[-1], RING[0])])
    if not case.check(ran, "the run failed:\n  " + "\n  ".join(error_lines(output))):
        return case
    bodies, checked, common = bodies_of(answers[0]), answers[1], answers[2]
    case.check(all(uid in bodies for uid in RING), f"bodies {sorted(bodies)}")
    checked_bodies(case, checked, RING)
    seed = number(bodies.get(RING[0]), "volume")
    if case.check(seed is not None and seed > 0.0, f"the seed has no volume: {bodies.get(RING[0])}"):
        for uid in RING[1:]:
            volume = number(bodies.get(uid), "volume")
            case.check(volume is not None and abs(volume - seed) <= SAME * seed,
                       f"{uid} holds {volume} mm3, the seed {seed:.6f}")
    seams = list(zip(RING, RING[1:] + RING[:1]))
    shared = [common_of(common, a, b) for a, b in seams]
    neighbours = {frozenset(seam) for seam in seams}
    others = [p for p in (common or {}).get("pairs") or [] if frozenset((p.get("a"), p.get("b"))) not in neighbours]
    case.check(not others, f"bodies that are not neighbours share material: {str(others)[:400]}")
    largest = max(shared)
    if largest > 0.0:
        case.check(min(shared) > 0.0 and largest - min(shared) <= SEAMS_AGREE * largest,
                   f"the seams share {', '.join(f'{v:.6g}' for v in shared)} mm3: not each as much")
    for k, answer in enumerate(answers[3:]):
        gap = distance_of(answer)
        a, b = (RING[0], RING[1]) if k == 0 else (RING[-1], RING[0])
        case.check(gap is not None and gap <= CONTACT, f"{a} and {b} are {gap} mm apart: {str(answer)[:300]}")
    case.say(f"ok   copies: 17 valid solids of {seed} mm3; the seams share "
             f"{min(shared):.6g} .. {largest:.6g} mm3")
    return case


def saved_case(cli, work, design):
    """The four saved sections: valid, which touch, what they share."""
    case = Case("saved")
    pairs = NEIGHBOURS + APART
    ran, answers, output = run_case(case, cli, work, design, [],
                                    [BODIES, geometry(SECTIONS), interference(SECTIONS)]
                                    + [measure(a, b) for a, b in pairs])
    if not case.check(ran, "the run failed:\n  " + "\n  ".join(error_lines(output))):
        return case, None
    bodies = bodies_of(answers[0])
    case.check(all(uid in bodies for uid in SECTIONS), f"bodies {sorted(bodies)}")
    checked_bodies(case, answers[1], SECTIONS)
    state = {"bodies": bodies, "common": {}}
    for (a, b), answer in zip(pairs, answers[3:]):
        gap = distance_of(answer)
        shared = common_of(answers[2], a, b)
        state["common"][frozenset((a, b))] = shared
        if (a, b) in NEIGHBOURS:
            case.check(gap is not None and gap <= CONTACT, f"{a} and {b} are {gap} mm apart")
        else:
            case.check(gap is not None and gap >= FAR, f"{a} and {b} are only {gap} mm apart")
            case.check(shared == 0.0, f"{a} and {b} share {shared} mm3")
        case.say(f"     saved: {NAMES[a]} ({a}) and {NAMES[b]} ({b}): {gap} mm apart, {shared:.6g} mm3 in common")
    for uid in SECTIONS:
        body = bodies.get(uid) or {}
        case.say(f"     saved: {NAMES[uid]} ({uid}): {body.get('volume')} mm3, {body.get('area')} mm2, "
                 f"{body.get('faces')} faces")
    case.say("ok   saved: four valid solids, the neighbours touching, the others apart")
    return case, state


def neighbours_case(cli, work, design, state, target, tool):
    """A join of two neighbouring sections, `target` kept."""
    case = Case(f"join-{NAMES[target]}-{NAMES[tool]}")
    bodies = state["bodies"]
    v_target, v_tool = number(bodies.get(target), "volume"), number(bodies.get(tool), "volume")
    a_target, a_tool = number(bodies.get(target), "area"), number(bodies.get(tool), "area")
    shared = state["common"].get(frozenset((target, tool)), 0.0)
    dump = os.path.join(work, "dump")
    os.makedirs(dump, exist_ok=True)
    env = dict(os.environ, MITCAD_UNION_TRACE="1", MITCAD_UNION_DUMP=dump)
    steps = [
        {"preview": {"cmd": "add_feature", "def": join(target, tool)}},
        {"cmd": "add_feature", "uid": NEW, "def": join(target, tool)},
        {"expect": {"feature": NEW, "status": "ok"}},
        {"expect": {"body": target, "keep": "joined"}},
        {"cmd": "recompute", "all": True},
        {"expect": {"feature": NEW, "status": "ok"}},
        {"expect": {"body": target, "volume_kept": "joined"}},
    ]
    saved_copy = os.path.join(work, f"{case.name}.mitcad")
    ran, answers, output = run_case(case, cli, work, design, steps, [BODIES, geometry([target]), faces(target)],
                                    save=saved_copy, env=env)
    if not ran:
        case.check(False, f"{NAMES[tool]} into {NAMES[target]}: the preview, the join or its recompute failed:\n  "
                   + "\n  ".join(error_lines(output)))
        case.say("     the shared union's trace:\n       " + "\n       ".join(trace_of(output)))
        intact_case(case, cli, work, design, state, target, tool)
        return case
    after = bodies_of(answers[0])
    case.check(target in after and tool not in after, f"bodies {sorted(after)}")
    pieces = sorted(uid for uid in after if uid.startswith(f"{NEW}."))
    case.check(not pieces, f"the join left pieces {pieces}")
    checked_bodies(case, answers[1], [target])
    volume, area = number(after.get(target), "volume"), number(after.get(target), "area")
    if None not in (v_target, v_tool, volume):
        expected = v_target + v_tool - shared
        case.check(abs(volume - expected) <= HELD * expected,
                   f"{target} holds {volume:.6f} mm3, not {expected:.6f} (both less {shared:.6g} in common)")
    if None not in (a_target, a_tool, area):
        whole = a_target + a_tool
        case.check(whole * (1.0 - SEAM_AREA) <= area <= whole * (1.0 + SEAM_AREA),
                   f"{target} has {area:.3f} mm2 of faces, both {whole:.3f}")
    listed = answers[2].get("faces") if isinstance(answers[2], dict) else answers[2]
    names = [name for face in listed or [] for name in face.get("names") or []]
    case.check(any("F14:" in name for name in names), "no face of the band (F14) in the joined body")
    case.check(any("F2:" in name for name in names), "no face of the pipes (F2) in the joined body")
    reopen = Case(f"{case.name}-reopened")
    ran, again, output = run_case(reopen, cli, work, saved_copy, [{"expect": {"feature": NEW, "status": "ok"}}],
                                  [BODIES])
    if case.check(ran, "the saved join does not open again:\n  " + "\n  ".join(error_lines(output))):
        reopened = bodies_of(again[0])
        case.check(sorted(reopened) == sorted(after), f"reopened: bodies {sorted(reopened)}, not {sorted(after)}")
        v = number(reopened.get(target), "volume")
        case.check(v is not None and volume is not None and abs(v - volume) <= SAME * volume,
                   f"reopened: {target} holds {v} mm3, not {volume}")
    case.lines += reopen.lines
    case.say(f"ok   {case.name}: one valid solid {target} of {volume} mm3, the same after a recompute and "
             "reopening")
    return case


def intact_case(case, cli, work, design, state, target, tool):
    """A failed join leaves the target and the tool as they were."""
    probe = Case(f"{case.name}-failed")
    ran, answers, output = run_case(probe, cli, work, design,
                                    [{"cmd": "add_feature", "uid": NEW, "def": join(target, tool)}],
                                    [BODIES, {"query": "feature", "uid": NEW}])
    if not case.check(ran, "the failed join's run failed:\n  " + "\n  ".join(error_lines(output))):
        return
    after = bodies_of(answers[0])
    feature = answers[1] or {}
    case.say(f"     the failed join: status {feature.get('status')}, error {str(feature.get('error'))[:300]}")
    for uid in (target, tool):
        before = number(state["bodies"].get(uid), "volume")
        now = number(after.get(uid), "volume")
        case.check(before is not None and now is not None and abs(now - before) <= SAME * before,
                   f"after the failed join {uid} holds {now} mm3, not {before}")


def apart_case(cli, work, design, state, target, tool):
    """A join of two sections that lie apart: each stays as it was."""
    case = Case(f"apart-{NAMES[target]}-{NAMES[tool]}")
    steps = [
        {"preview": {"cmd": "add_feature", "def": join(target, tool)}},
        {"cmd": "add_feature", "uid": NEW, "def": join(target, tool)},
        {"expect": {"feature": NEW, "status": "ok"}},
    ]
    piece = f"{NEW}.b0"
    ran, answers, output = run_case(case, cli, work, design, steps, [BODIES, geometry([target, piece])])
    if not case.check(ran, "the run failed:\n  " + "\n  ".join(error_lines(output))):
        return case
    after = bodies_of(answers[0])
    case.check(target in after and tool not in after and piece in after, f"bodies {sorted(after)}")
    checked_bodies(case, answers[1], [target, piece])
    for uid, was in ((target, target), (piece, tool)):
        before = number(state["bodies"].get(was), "volume")
        now = number(after.get(uid), "volume")
        case.check(before is not None and now is not None and abs(now - before) <= SAME * before,
                   f"{uid} holds {now} mm3, {was} held {before}")
    case.say(f"ok   {case.name}: {target} as it was, {tool} kept apart as {piece}")
    return case


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, work = args.cli, os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return

    failures = []

    def report(case):
        for line in case.lines:
            print(line)
        failures.extend(case.failures)

    saved, state = saved_case(cli, work, design)
    report(saved)
    with concurrent.futures.ThreadPoolExecutor(max_workers=WORKERS) as pool:
        jobs = [pool.submit(copies_case, cli, work, design)]
        if state is not None:
            for a, b in NEIGHBOURS:
                jobs.append(pool.submit(neighbours_case, cli, work, design, state, a, b))
                jobs.append(pool.submit(neighbours_case, cli, work, design, state, b, a))
            for a, b in APART:
                jobs.append(pool.submit(apart_case, cli, work, design, state, a, b))
                jobs.append(pool.submit(apart_case, cli, work, design, state, b, a))
        for job in jobs:
            report(job.result())
    if failures:
        print(f"FAIL: {len(failures)} checks failed:")
        for failure in failures:
            print(f"  {failure.splitlines()[0]}")
        sys.exit(1)
    print("ok   every pair of sections joins: neighbours into one valid solid, the others kept apart")


if __name__ == "__main__":
    main()

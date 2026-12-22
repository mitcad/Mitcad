# SPDX-License-Identifier: MIT
"""Shell, no face removed, Sharp, of a cone whose top's rim and a round
notch on that rim are chamfered: the two stress corpus items of mitcad#5337
(S4776 and S2371, Apache-2.0 corpus), each built with the model's commands
in the item's own order and with its own numbers.

- S4776: a cone 2000 across at the bottom, 800 at the top, 2000 tall; a
  round notch 96 across and 400 deep centred on the top's rim, its nearest
  side 0.0001 clear of the cone's seam line; the top's outer loop chamfered
  80 across the top and 40 down; shelled 48 inside. Before mitcad#5337 its
  shell ran past 120 s.
- S2371: a cone 6 across at the bottom, 1 at the top, 1000 tall; a notch
  0.12 across and 0.5 deep on the top's rim, its nearest side over the
  seam line by 0.00001; the top's outer loop chamfered 0.1 across the top
  and 0.05 down; shelled 0.06 inside. Before, refused in words at a corner
  of the cone's side, the notch's wall and the two bevels.

Offset inward by the wall, the notch's wall meets the top's bevel, a face
it does not border (geometry.shell_chamfered_notch_on_cone_rim, the
reduced body). The items pick the chamfer's edges by points (a point of
the rim and one of the notch's edge on the top) and its reference face as
the planar face facing up there; the stress harness resolves those picks
by name on the body, and so does this test: a first run
builds the cone with its notch and lists its edges and faces, and the
nearest edge to each point and the face up are named in the item's script.
Checked for each item:

- the chamfer is ok and the chamfered body one valid solid (the shell's
  input as the item means it);
- the shell is ok (or a warning) and the body one valid solid whose volume
  is between 1 % and half of the cone's (a hollow wall, not the solid body
  left as it was), or the shell is an error whose message says what is
  wrong in words (no face or edge names, no ids, no coordinates);
- either way, the shell's own evaluation (MITCAD_LOG_TIMING) takes under
  LIMIT seconds, and the run ends within HANG seconds (else it is stopped
  and called a hang);
- a shell refused at a corner whose inside walls do not meet ("cannot keep
  that corner sharp") is not shelled again with the cone's seam moved
  (mitcad#5954: a move of a seam keeps every such corner; S4776's shell,
  refused so after 15 s, ran 50 s more with the seam turned and took 66 s
  on the check's slower host).

Each run has MITCAD_SHELL_TRACE on; on a failure, the shell trace's steps
of a second or more and the trace's last lines are printed, so that the
check's log shows where a slow or wrong shell goes.

  python3 shell-chamfered-notch-on-cone-rim-stress-items-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys
import threading
import time

LIMIT = 60.0  # seconds: the shell's own evaluation
HANG = 240.0  # seconds: the whole run (cone, notch, chamfer, shell, queries)
BODY = "F1.b0"
SHELL = "F4"
CHAMFER = "F3"
# MITCAD_LOG_TIMING's line of a feature's evaluation (core/model recompute.rs).
TIMING = re.compile(r"Timing evaluate (\S+) .*: ([0-9.]+) ms$")
TRACE = "shell trace: "
TRACE_TAIL = 40  # trace lines printed on a failure
SLOW_STEP = 1.0  # seconds: a trace step printed from this long on
# The refusal at a corner whose inside walls do not meet, and the trace's
# line of the shell tried again with a seam moved off the edges near it
# (geometry/src/faceops.cpp, shell()).
UNMET_CORNER = "cannot keep that corner sharp"
SEAM_RETRY = "the shell again with a seam"
# What a person's message must not hold: a face, edge or vertex name
# (F1:side0, E{..}, V{..}), a feature or body id (F4, F1.b0), a point.
NAMES = re.compile(r"\b[FEV]\{|\bF\d+[:.]|\bF\d+\b|\[\s*-?\d|\(\s*-?\d+(\.\d+)?\s*,")

PLANE = {"origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 1.0], "x_axis": [1.0, 0.0, 0.0]}


def sub(a, b):
    return [a[i] - b[i] for i in range(3)]


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def norm(a):
    return math.sqrt(dot(a, a))


def unit(a):
    n = norm(a)
    return [x / n for x in a] if n > 0 else a


def box_distance(item, p):
    b = item.get("bbox")
    if not b:
        return math.inf
    return math.sqrt(sum(max(b["min"][i] - p[i], 0.0, p[i] - b["max"][i]) ** 2 for i in range(3)))


def arc_distance(e, p):
    """The distance of p from a circle's arc (the stress harness's measure)."""
    c, n, r = e["center"], unit(e["normal"]), e["radius"]
    v = sub(p, c)
    h = dot(v, n)
    w = [v[i] - h * n[i] for i in range(3)]
    if norm(w) == 0:
        return math.sqrt(h * h + r * r)
    u = unit(w)
    q = [c[i] + r * u[i] for i in range(3)]
    s, t = e["start"], e["end"]
    if norm(sub(s, t)) > 1e-9:
        x = unit(sub(s, c))
        y = [n[1] * x[2] - n[2] * x[1], n[2] * x[0] - n[0] * x[2], n[0] * x[1] - n[1] * x[0]]

        def angle(pt):
            return math.atan2(dot(sub(pt, c), y), dot(sub(pt, c), x)) % (2 * math.pi)

        if angle(q) > angle(t) + 1e-12:
            return min(norm(sub(p, s)), norm(sub(p, t)))
    return norm(sub(p, q))


def edge_distance(e, p):
    if e.get("curve") == "line" and "start" in e:
        a, b = e["start"], e["end"]
        d = sub(b, a)
        length = dot(d, d)
        t = 0.0 if length == 0 else max(0.0, min(1.0, dot(sub(p, a), d) / length))
        return norm(sub(p, [a[i] + t * d[i] for i in range(3)]))
    if e.get("curve") == "circle" and "center" in e:
        return arc_distance(e, p)
    return box_distance(e, p)


def items_of(answer, key):
    return answer.get(key, []) if isinstance(answer, dict) else answer or []


def picks(edges, faces, points, up):
    """The stress harness's picks (the items' `$edges` and `$face_up`):
    the edge nearest each point (within 1e-7 of the body's size), and the
    planar face through the first picked edge's start that faces most
    along Z. (edge names, face name) or a string saying what is missing."""
    size = max([norm(sub(e["bbox"]["max"], e["bbox"]["min"])) for e in edges if e.get("bbox")] or [0.0])
    tol = max(1e-5, 1e-7 * size)
    names, at = [], None
    for p in points:
        if not edges:
            return "the body has no edges"
        best = min(edges, key=lambda e: edge_distance(e, p))
        d = edge_distance(best, p)
        if d > tol:
            return f"no edge at ({', '.join(f'{x:.9g}' for x in p)}): the nearest is {d:.3g} away"
        if best["name"] not in names:
            names.append(best["name"])
        if at is None:
            at = list(best.get("start") or p)
    at = at or up
    near = [f for f in faces if f.get("surface") == "plane" and "normal" in f
            and abs(dot(sub(at, f["origin"]), unit(f["normal"]))) + box_distance(f, at) <= 1e-5]
    if not near:
        return "no planar face at the chamfer's edge"
    return names, max(near, key=lambda f: abs(unit(f["normal"])[2]))["names"][0]


def body_steps(radius, top, height, notch_center, notch_diameter, notch_depth, **_):
    """The cone and the notch cut from its top."""
    notch_plane = dict(PLANE, origin=[0.0, 0.0, height - notch_depth])
    return [
        {"cmd": "add_feature", "uid": "F1", "def": {
            "type": "cone", "plane": PLANE, "center": [0.0, 0.0], "radius": radius, "top_radius": top,
            "height": height, "operation": "new_body"}},
        {"cmd": "add_feature", "uid": "F2", "def": {
            "type": "cylinder", "plane": notch_plane, "center": notch_center, "diameter": notch_diameter,
            "height": notch_depth, "operation": "cut", "participants": [BODY]}},
    ]


def item(edges, face, across, down, wall, **numbers):
    """The item's script: the cone, the notch, the top's outer loop chamfered
    (the edges and the reference face the harness picks), checked, and the
    shell."""
    return body_steps(**numbers) + [
        {"cmd": "add_feature", "uid": CHAMFER, "def": {
            "type": "chamfer", "body": BODY,
            "sets": [{"edges": edges,
                      "size": {"type": "two_distances", "distance1": across, "distance2": down},
                      "reference_face": face}]}},
        {"expect": {"feature": CHAMFER, "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
        {"cmd": "add_feature", "uid": SHELL, "def": {
            "type": "shell", "body": BODY, "faces": [], "inside": wall, "outside": 0}},
    ]


# The items as the stress corpus gives them (its scripts' numbers).
ITEMS = {
    "S4776": dict(radius=1000.0, top=400.0, height=2000.0,
                  notch_center=[397.12344237031334, 47.88498219642983], notch_diameter=96.0, notch_depth=400.0,
                  notch_point=[349.46862928587575, 42.13878433285825],
                  across=80.0, down=40.0, wall=48.0),
    "S2371": dict(radius=3.0, top=0.5, height=1000.0,
                  notch_center=[0.49640551494972507, 0.05984617554613059], notch_diameter=0.12, notch_depth=0.5,
                  notch_point=[0.43683685315575804, 0.05266463448059492],
                  across=0.1, down=0.05, wall=0.06),
}

failures = []


def fail(message):
    print(f"FAIL: {message}")
    failures.append(message)


def write(path, data):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=1)


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def frustum(radius, top, height):
    return math.pi * height / 3.0 * (radius * radius + radius * top + top * top)


def run(cli, work, name, steps, queries):
    """mitcad-cli run of `steps` with `queries` asked afterwards, the shell
    traced and the features timed, stopped after HANG seconds. Returns
    (return code or None for a hang, seconds, stdout, stderr lines as
    (when, line), answers by query index or None)."""
    script = os.path.join(work, f"{name}.json")
    write(script, [{"comment": f"mitcad#5337: stress corpus item {name}."}] + steps)
    arguments = [cli, "run", script]
    answers = []
    for k, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{k}.json")
        write(asked, query)
        answers.append(os.path.join(work, f"{name}-answer{k}.json"))
        if os.path.exists(answers[-1]):
            write(answers[-1], None)  # (an answer of an earlier run is not read as this one's)
        arguments += ["--query", asked, answers[-1]]
    env = dict(os.environ, MITCAD_LOG_TIMING="1", MITCAD_SHELL_TRACE="1")
    started = time.monotonic()
    process = subprocess.Popen(arguments, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                               encoding="utf-8", errors="replace", env=env)
    lines = []
    out = []

    def read_errors():
        for line in process.stderr:
            lines.append((time.monotonic() - started, line.rstrip("\n")))

    def read_output():
        out.append(process.stdout.read())

    readers = [threading.Thread(target=read_errors, daemon=True), threading.Thread(target=read_output, daemon=True)]
    for reader in readers:
        reader.start()
    try:
        code = process.wait(timeout=HANG)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        code = None
    for reader in readers:
        reader.join(timeout=10)
    seconds = time.monotonic() - started
    found = None
    if code == 0:
        found = [load(path) if os.path.isfile(path) else None for path in answers]
    return code, seconds, "".join(out), lines, found


def print_trace(name, lines, seconds):
    """The shell trace's steps of a second or more (from a line to the next
    one) and its last TRACE_TAIL lines."""
    traced = [(when, line) for when, line in lines if line.startswith(TRACE)]
    slow = []
    for k, (when, line) in enumerate(traced):
        until = traced[k + 1][0] if k + 1 < len(traced) else seconds
        if until - when >= SLOW_STEP:
            slow.append((until - when, line[:200]))
    slow.sort(reverse=True)
    for took, line in slow[:10]:
        print(f"  {name}: {took:.1f} s after: {line}")
    for when, line in traced[-TRACE_TAIL:]:
        print(f"  {name} {when:7.1f} s {line[:300]}")
    if not traced:
        print(f"  {name}: no shell trace")


def feature_times(lines, uid):
    """The seconds of each evaluation of feature `uid` (MITCAD_LOG_TIMING)."""
    times = []
    for _, line in lines:
        m = TIMING.match(line)
        if m and m.group(1) == uid:
            times.append(float(m.group(2)) / 1000.0)
    return times


def features_of(timeline):
    features = timeline.get("features", []) if isinstance(timeline, dict) else timeline
    return {f.get("uid"): f for f in features or [] if isinstance(f, dict)}


def body_of(bodies):
    listed = bodies.get("bodies", bodies) if isinstance(bodies, dict) else bodies
    return [b for b in listed or [] if isinstance(b, dict) and b.get("uid") == BODY], len(listed or [])


def message_of(feature):
    """The person's message of a failed feature: its error notice's."""
    for notice in feature.get("notices") or []:
        if isinstance(notice, dict) and notice.get("level") == "error" and notice.get("message"):
            return notice["message"]
    return None


def check_item(cli, work, name, numbers):
    # The chamfer's edges and reference face by name, picked as the stress
    # harness picks them, on the cone with its notch.
    asked = [{"query": "edges", "body": BODY, "geometry": True, "limit": 4000},
             {"query": "faces", "body": BODY, "geometry": True, "limit": 4000}]
    code, seconds, stdout, lines, answers = run(cli, work, f"{name}-picks", body_steps(**numbers), asked)
    if code != 0 or answers is None or any(a is None for a in answers):
        rest = "\n".join(line for _, line in lines if not line.startswith((TRACE, "Timing ")))
        fail(f"{name}: the cone with its notch was not built or its edges not listed "
             f"({'a hang' if code is None else code}):\n{stdout[-3000:]}{rest[-3000:]}")
        return
    edges, faces = items_of(answers[0], "edges"), items_of(answers[1], "faces")
    top = numbers["height"]
    points = [[0.0, -numbers["top"], top], [numbers["notch_point"][0], numbers["notch_point"][1], top]]
    picked = picks(edges, faces, points, points[0])
    if isinstance(picked, str):
        fail(f"{name}: the chamfer's edges cannot be picked: {picked}")
        return
    print(f"     {name}: chamfer of {', '.join(picked[0])} measured on {picked[1]}")
    steps = item(picked[0], picked[1], **numbers)
    queries = [{"query": "timeline"}, {"query": "bodies", "properties": True},
               {"query": "check_geometry", "bodies": [BODY], "intersections": False}]
    code, seconds, stdout, lines, answers = run(cli, work, name, steps, queries)
    shell_times = feature_times(lines, SHELL)
    shell_seconds = max(shell_times) if shell_times else None
    print(f"time {name}: {seconds:.1f} s, the shell "
          f"{'not timed' if shell_seconds is None else f'{shell_seconds:.1f} s'}")
    if code is None:
        fail(f"{name}: no result within {HANG:.0f} s (a hang); the shell trace:")
        print_trace(name, lines, seconds)
        return
    if code != 0:
        rest = "\n".join(line for _, line in lines if not line.startswith((TRACE, "Timing ")))
        fail(f"{name}: mitcad-cli run failed ({code}) (the chamfered body, the shell's input, "
             f"is checked before the shell):\n{stdout[-3000:]}{rest[-3000:]}")
        print_trace(name, lines, seconds)
        return
    if any(answer is None for answer in answers):
        fail(f"{name}: a query was not answered: {[q['query'] for q, a in zip(queries, answers) if a is None]}")
        return
    timeline, bodies, geometry = answers
    shell = features_of(timeline).get(SHELL)
    if shell is None:
        fail(f"{name}: no shell in the timeline: {json.dumps(timeline)[:2000]}")
        return
    status = shell.get("status")
    slow = shell_seconds is not None and shell_seconds >= LIMIT
    if slow:
        fail(f"{name}: the shell took {shell_seconds:.1f} s, not under {LIMIT:.0f} s ({status})")
    if status in ("ok", "warning"):
        mine, count = body_of(bodies)
        checked = [b for b in (geometry or {}).get("bodies", []) if isinstance(b, dict)]
        volume = mine[0].get("volume", (mine[0].get("properties") or {}).get("volume")) if mine else None
        solid = frustum(numbers["radius"], numbers["top"], numbers["height"])
        problems = []
        if count != 1 or len(mine) != 1:
            problems.append(f"{count} bodies, {len(mine)} of them {BODY}")
        if len(checked) != 1 or checked[0].get("kind") != "solid" or checked[0].get("valid") is not True:
            problems.append(f"the geometry check: {json.dumps(geometry)[:1500]}")
        if not isinstance(volume, (int, float)) or not 0.01 * solid < volume < 0.5 * solid:
            problems.append(f"the volume {volume}, not between 1 % and half of the cone's {solid:.6g}")
        if problems:
            fail(f"{name}: the shell is {status} but not one valid hollow solid: " + "; ".join(problems))
            print_trace(name, lines, seconds)
            return
        print(f"ok   {name}: shelled {numbers['wall']} inside, one valid solid of {volume:.6g} "
              f"({volume / solid:.3f} of the cone's volume)")
    elif status == "error":
        message = message_of(shell)
        if not message:
            fail(f"{name}: the shell is refused with no message for a person: {json.dumps(shell)[:2000]}")
        elif NAMES.search(message):
            fail(f"{name}: the shell's message holds names, ids or coordinates: {message}")
        else:
            print(f"ok   {name}: refused in words: {message}")
            print(f"     detail: {str(shell.get('error'))[:600]}")
        retried = bool(message) and UNMET_CORNER in message and any(
            line.startswith(TRACE) and SEAM_RETRY in line for _, line in lines)
        if retried:
            fail(f"{name}: the shell refused at a corner whose inside walls do not meet was shelled again "
                 f"with the seam moved, which keeps that corner")
        if slow or retried or not message or NAMES.search(message):
            print_trace(name, lines, seconds)
    else:
        fail(f"{name}: the shell's status is {status}: {json.dumps(shell)[:2000]}")
        print_trace(name, lines, seconds)
    if slow and status in ("ok", "warning"):
        print_trace(name, lines, seconds)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    for name, numbers in ITEMS.items():
        check_item(options.cli, work, name, numbers)
    if failures:
        print(f"shell chamfered notch on cone rim stress items: {len(failures)} failed")
        return 1
    print("shell chamfered notch on cone rim stress items: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())

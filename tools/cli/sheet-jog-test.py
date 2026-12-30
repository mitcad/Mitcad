# SPDX-License-Identifier: MIT
"""Jog, a step in a sheet as one feature, with the real kernel (mitcad#7240).

Through `mitcad-cli mcp`, on a sheet of 100 x 40 mm, 2 mm thick, with bends of
inside radius 3 and K-factor 0.4, stepped along x = 50 with the side of x = 0
fixed. For the angle a and the rise h (the same surface of the moved and of
the fixed face), worked out by hand:

- the two bends alone rise 8 (1 - cos a), the wall is
  w = (h - 8 (1 - cos a)) / sin a and the step spans p = 8 sin a + w cos a;
- each bend takes b = 3.8 a of the blank, so Keep Length adds 2 b + w - p;
- each bend's volume is a 2 (3 + 1) 40 = 320 a, so the whole is
  80 (100 - p + w) + 640 a with the length kept, 80 (100 - 2 b) + 640 a
  without.

Checked: Outside, Inside and Overall at 90 and 45 degrees both ways; the Bend
Position; Keep Length off; the least offset, a step without a wall; one below
it, refused with it; two Folds by hand at the worked-out places on a longer
blank, the same volume; a hole across the step, a line that ends inside, an
oblique edge; a flange that was there before and one that comes after, with
the offset and the line changed; Unfold of both bends and of one, Refold; the
Flat Pattern's two bend lines, the bend table, the DXF; undo, a parameter,
save and reopen; a laser sheet refused.

  python3 sheet-jog-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import queue
import re
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
PROTOCOL = "2025-11-25"
BODY = "F3.b0"
PANEL = {"feature": "F3", "slot": 0}
LENGTH, WIDTH, T, R, K = 100.0, 40.0, 2.0, 3.0, 0.4
MIDDLE = R + R + T
QUARTER = math.pi / 2.0
# Lengths against the closed form, mm: the offset has to be built this close.
NEAR = 1e-6
# Volumes and areas, relative.
CLOSE = 1e-7


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def close(a, b, what, tolerance=CLOSE):
    check(abs(a - b) <= tolerance * max(1.0, abs(b)), f"{what}: {a}, not {b}")


def near(a, b, what, tolerance=NEAR):
    check(abs(a - b) <= tolerance, f"{what}: {a}, not {b}")


# --- By hand ---------------------------------------------------------------


def allowance(angle):
    """What one bend takes of the blank."""
    return angle * (R + K * T)


def wall(angle, rise):
    return (rise - MIDDLE * (1.0 - math.cos(angle))) / math.sin(angle)


def span(angle, rise):
    """The step along the fixed face."""
    return MIDDLE * math.sin(angle) + wall(angle, rise) * math.cos(angle)


def added(angle, rise):
    return 2.0 * allowance(angle) + wall(angle, rise) - span(angle, rise)


def volume(angle, rise, keep=True):
    flat = LENGTH - span(angle, rise) + wall(angle, rise) if keep \
        else LENGTH - 2.0 * allowance(angle)
    return T * WIDTH * flat + 640.0 * angle


# --- The session -----------------------------------------------------------


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-sheet-jog-test",
                                                   "version": "1"}})
        self.write({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def write(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def request(self, method, params):
        self.next_id += 1
        self.write({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments, may_fail=False):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError") and not may_fail:
            fail(f"{name} {json.dumps(arguments)[:800]}: {str(content)[:2000]}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """One document of the session."""

    def __init__(self, session, path=None):
        self.session = session
        opened = (session.tool("document_open", {"path": path}) if path
                  else session.tool("document_create", {}))
        self.document = opened["document"]

    def command(self, command, may_fail=False):
        answer = self.session.tool("model_command", {"document": self.document,
                                                     "command": command,
                                                     "hints": False}, may_fail)
        check("result" in answer, f"{json.dumps(command)[:800]}: {str(answer)[:2000]}")
        return native(answer["result"])

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def ok(self, uid, what):
        found = self.query({"query": "feature", "uid": uid})
        check(found["status"] == "ok",
              f"{what}: {found['status']}, {found.get('error')} {found.get('notices')}")

    def add(self, definition, what):
        """A feature that evaluates; its uid."""
        uid = self.command({"cmd": "add_feature", "def": definition}, may_fail=True)["uid"]
        self.ok(uid, what)
        return uid

    def edit(self, uid, definition, what):
        self.command({"cmd": "edit_feature", "uid": uid, "def": definition}, may_fail=True)
        self.ok(uid, what)

    def undo(self):
        self.command({"cmd": "undo"})

    def refused(self, definition, words):
        """A feature refused with these words, undone again."""
        uid = self.command({"cmd": "add_feature", "def": definition}, may_fail=True)["uid"]
        found = self.query({"query": "feature", "uid": uid})
        check(found["status"] == "error", f"not refused: {found['status']}")
        for word in words:
            check(word in found["error"], f"“{word}” is not in: {found['error']}")
        self.undo()

    def volume(self):
        return self.query({"query": "measure", "a": {"body": BODY}})["a"]["volume"]

    def faces(self):
        return self.query({"query": "faces", "body": BODY, "geometry": True, "most": 100000})

    def names(self):
        return sorted(name for face in self.faces() for name in face["names"])

    def box(self):
        boxes = [face["bbox"] for face in self.faces() if face.get("bbox")]
        return ([min(b["min"][i] for b in boxes) for i in range(3)],
                [max(b["max"][i] for b in boxes) for i in range(3)])

    def face(self, name):
        """The one plane face of this name: its box."""
        found = [f for f in self.faces() if name in f["names"]]
        check(len(found) == 1, f"{len(found)} faces {name} of {self.names()}")
        check(found[0]["surface"] == "plane", f"{name} is a {found[0]['surface']}")
        return found[0]["bbox"]

    def height(self, name):
        """Where the horizontal face of this name lies."""
        box = self.face(name)
        near(box["min"][2], box["max"][2], f"{name} is level", 1e-5)
        return (box["min"][2] + box["max"][2]) / 2.0

    def state(self):
        state = self.query({"query": "sheet_state", "body": BODY})
        check(state["status"] == "valid", f"the sheet: {str(state)[:800]}")
        return state

    def pattern(self):
        pattern = self.query({"query": "flat_pattern", "body": BODY})
        check(pattern["status"] == "valid", f"the Flat Pattern: {str(pattern)[:1500]}")
        return pattern


# --- What is drawn ---------------------------------------------------------


def outline(design, corners):
    """A sketch on the XY plane with these corners joined by lines, its
    region's key."""
    n = len(corners)
    entities = [{"id": f"p{i + 1}", "type": "point", "at": p} for i, p in enumerate(corners)]
    entities += [{"id": f"c{n + i + 1}", "type": "line", "start": f"p{i + 1}",
                  "end": f"p{(i + 1) % n + 1}"} for i in range(n)]
    return design.add({"type": "sketch", "plane": "xy", "entities": entities}, "the blank")


def segment(key, curve):
    """How a region's key names this curve of its outline."""
    found = re.search(rf"\b{curve}\[[^\]]*\]", key)
    check(found is not None, f"{curve} is not in {key}")
    return found.group(0)


def sheet(design, corners, process=None):
    """Rules F1, the blank F2 and its Face F3; the blank's region key."""
    rules = {"type": "sheet_rules", "thickness": T, "bend_radius": R,
             "allowance": {"type": "k_factor", "k": K}, "reference_side": "front",
             "bend_relief": {"type": "round", "width": 2, "depth": 3},
             "corner_relief": {"type": "round", "width": 2, "depth": 3}}
    if process:
        rules["process"] = process
    design.add(rules, "the rules")
    sketch = outline(design, corners)
    regions = design.query({"query": "sketch", "uid": sketch})["regions"]
    check(len(regions) == 1, f"the blank has {len(regions)} regions")
    key = regions[0]["key"]
    face = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [{"sketch": sketch, "region": key}]}, "the sheet")
    check(face == PANEL["feature"], f"the Face is {face}")
    design.command({"cmd": "set_flat_pattern", "body": BODY, "reference_side": "front"})
    return key


def plate(design, length=LENGTH, process=None):
    return sheet(design, [[0.0, 0.0], [length, 0.0], [length, WIDTH], [0.0, WIDTH]], process)


def line(design, x, low=0.0, high=WIDTH):
    """A sketch with a line along x, run upwards: its left side is that of
    x = 0."""
    return design.add({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [x, low]},
        {"id": "p2", "type": "point", "at": [x, high]},
        {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}, "the bend line")


def jog(sketch, offset, **more):
    return {"type": "sheet_jog", "body": BODY, "panel": PANEL,
            "line": {"sketch": sketch, "curve": "c3"}, "stationary_side": "left",
            "offset": offset, **more}


def laid_flat(made, slots=(0, 1)):
    """An Unfold of these bends of the jog `made`."""
    return {"type": "sheet_unfold", "body": BODY, "stationary": PANEL,
            "bends": [{"feature": made, "slot": slot} for slot in slots]}


def fold(sketch, angle):
    return {"type": "sheet_fold", "body": BODY, "panel": PANEL,
            "line": {"sketch": sketch, "curve": "c3"}, "stationary_side": "left",
            "angle": angle, "position": "bend_line"}


def cut_circle(design, center, diameter):
    """A round hole through what lies there."""
    sketch = design.add({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": center},
        {"id": "c2", "type": "circle", "center": "p1", "radius": diameter / 2.0}]}, "a circle")
    key = design.query({"query": "sketch", "uid": sketch})["regions"][0]["key"]
    return design.add({"type": "extrude", "profiles": [{"sketch": sketch, "region": key}],
                       "extent": {"type": "through_all", "both_sides": True},
                       "operation": "cut", "participants": [BODY]}, "a hole")


def flange(panel, curve):
    return {"type": "sheet_flange", "body": BODY,
            "boundary": {"panel": panel,
                         "curve": {"type": "sketch", "sketch": "F2", "segment": curve}},
            "angle": QUARTER, "length": {"mode": "tangent", "value": 15}, "position": "inside"}


# --- The checks ------------------------------------------------------------


def check_step(design, made, angle, offset, measure, flip, what):
    """The jog `made`: its offset between the surfaces it is measured
    between, the fixed face where it was and the moved one level with it."""
    front, back = design.height("F3:sheet_front(0)"), design.height("F3:sheet_back(0)")
    near(abs(front - back), T, f"{what}: the thickness")
    moved = [design.height(f"{made}:sheet_{side}(1)") for side in ("front", "back")]
    # It rises from the back, or with Flip from the front.
    outer, inner = (front, back) if flip else (back, front)
    outside, facing = moved if flip else moved[::-1]
    way = 1.0 if outer > inner else -1.0
    built = {"outside": outside - outer, "inside": facing - outer,
             "overall": outside - inner}[measure]
    near(way * built, offset, f"{what}: the offset")
    rise = offset + {"outside": 0.0, "inside": T, "overall": -T}[measure]
    close(design.volume(), volume(angle, rise), f"{what}: the volume")
    low, high = design.box()
    near(low[0], 0.0, f"{what}: the fixed end", 1e-5)
    near(high[0], LENGTH, f"{what}: the moved end stays", 1e-5)
    check(len(design.state()["bends"]) == 2, f"{what}: not two bends")


def check_measures(session):
    design = Design(session)
    plate(design)
    at = line(design, 50.0)
    made = design.add(jog(at, 10), "a jog")
    names = design.names()
    walls = ["F3:sheet_front(0)", f"{made}:sheet_front(0)", f"{made}:sheet_front(1)"]
    bends = [f"{made}:sheet_bend_front(0)", f"{made}:sheet_bend_front(1)"]
    check(set(walls + bends) <= set(names), f"three walls and two bends: {names}")
    check_step(design, made, QUARTER, 10.0, "outside", False, "10 mm at 90 degrees")
    for angle in (QUARTER, QUARTER / 2.0):
        for measure in ("outside", "inside", "overall"):
            for flip in (False, True):
                what = f"{measure} at {math.degrees(angle):.0f} degrees, flip {flip}"
                design.edit(made, jog(at, 12, angle=angle, measure=measure, flip=flip), what)
                check_step(design, made, angle, 12.0, measure, flip, what)
                check(design.names() == names, f"{what}: other names: {design.names()}")
    print("ok   the offset as each measure says, at 90 and 45 degrees, both ways")

    # Where the first bend starts: the fixed face ends there.
    for position, start in (("bend_line", 50.0 - allowance(QUARTER) / 2.0),
                            ("inside", 50.0 - (R + T)), ("outside", 50.0 - R),
                            ("bend_end", 50.0 - allowance(QUARTER))):
        design.edit(made, jog(at, 10, position=position), position)
        near(design.face("F3:sheet_front(0)")["max"][0], start,
             f"{position}: the first bend's start", 1e-5)
        check_step(design, made, QUARTER, 10.0, "outside", False, position)
    print("ok   the first bend inside, outside, about and before the line")

    design.edit(made, jog(at, 10, keep_length=False), "Keep Length off")
    close(design.volume(), volume(QUARTER, 10.0, False), "the volume from the blank as it is")
    near(design.box()[1][0], LENGTH - added(QUARTER, 10.0), "the shorter part's end", 1e-5)
    close(design.pattern()["area"], LENGTH * WIDTH, "the blank as it was")
    design.edit(made, jog(at, 10), "Keep Length on")
    close(design.pattern()["area"], (LENGTH + added(QUARTER, 10.0)) * WIDTH, "the longer blank")
    print("ok   Keep Length on and off, and the Flat Pattern of each")


def check_least(session):
    design = Design(session)
    plate(design)
    at = line(design, 50.0)
    for more, least in (({}, 8), ({"measure": "inside"}, 6), ({"measure": "overall"}, 10),
                        ({"angle": QUARTER / 2.0}, 2.344)):
        design.refused(jog(at, least - 0.01, **more),
                       ["The offset is too small", f"the least that fits is {least} mm"])
    made = design.add(jog(at, 8), "the least offset")
    state = design.state()
    check(len(state["bends"]) == 2, "the step without a wall has two bends")
    check(len(state["panels"]) == 2, f"it has no wall: {state['panels']}")
    near(abs(design.height(f"{made}:sheet_back(1)") - design.height("F3:sheet_back(0)")), 8.0,
         "the least offset")
    close(design.volume(), volume(QUARTER, 8.0), "the volume without a wall")
    unfold = design.add(laid_flat(made), "Unfold without a wall")
    close(design.volume(), T * WIDTH * (LENGTH + added(QUARTER, 8.0)), "laid flat without a wall")
    design.add({"type": "sheet_refold", "body": BODY, "unfold": unfold}, "Refold without a wall")
    close(design.volume(), volume(QUARTER, 8.0), "folded back without a wall")
    print("ok   the least offset: refused below it in words, built at it without a wall")


def check_two_folds(session):
    """Two Folds at the places the Jog's bends take, on the blank it makes."""
    angle, rise = QUARTER, 10.0
    stepped = Design(session)
    plate(stepped)
    stepped.add(jog(line(stepped, 50.0), rise), "the jog")
    byhand = Design(session)
    plate(byhand, LENGTH + added(angle, rise))
    far = line(byhand, 50.0 + allowance(angle) + wall(angle, rise))
    byhand.add(fold(far, -angle), "the second bend by hand")
    byhand.add(fold(line(byhand, 50.0), angle), "the first bend by hand")
    close(byhand.volume(), stepped.volume(), "two Folds by hand and the Jog", 1e-9)
    for a, b in zip(byhand.box(), stepped.box()):
        for i in range(3):
            near(a[i], b[i], "the box of two Folds by hand and of the Jog", 1e-5)
    print("ok   two Folds by hand make the same body")


def check_across(session):
    """What crosses the line: a hole, the end of the line, an oblique edge."""
    more = added(QUARTER, 10.0)
    # The blank is cut at the middle of the step or, as here, where the
    # first bend ends.
    start = 50.0 - allowance(QUARTER) / 2.0
    cut = max(start + span(QUARTER, 10.0) / 2.0, start + allowance(QUARTER))

    design = Design(session)
    plate(design)
    cut_circle(design, [52.0, 20.0], 12.0)
    design.add(jog(line(design, 50.0), 10), "a jog across a hole")
    design.state()
    chord = 2.0 * math.sqrt(36.0 - (cut - 52.0) ** 2)
    close(design.pattern()["area"],
          LENGTH * WIDTH - math.pi * 36.0 + more * (WIDTH - chord),
          "the blank with a hole across the step")
    print("ok   a hole across the step")

    design = Design(session)
    plate(design)
    made = design.add(jog(line(design, 50.0, 0.0, 25.0), 10), "a line that ends inside")
    check(len(design.state()["bends"]) == 2, "two bends beside the relief")
    near(abs(design.height(f"{made}:sheet_back(1)") - design.height("F3:sheet_back(0)")), 10.0,
         "the offset beside the relief")
    near(design.face(f"{made}:sheet_back(1)")["max"][1], 25.0, "the moved part's width", 1e-5)
    near(design.face("F3:sheet_back(0)")["max"][0], LENGTH, "the rest stays", 1e-5)
    design.pattern()
    print("ok   a line that ends inside, with its relief")

    design = Design(session)
    sheet(design, [[0.0, 0.0], [LENGTH, 0.0], [LENGTH, 30.0], [0.0, 40.0]])
    design.add(jog(line(design, 50.0, 0.0, 35.0), 10), "an oblique edge")
    check(len(design.state()["bends"]) == 2, "two bends to the oblique edge")
    close(design.pattern()["area"], 3500.0 + more * (40.0 - cut / 10.0),
          "the blank with an oblique edge")
    print("ok   an oblique edge across the step")


def check_later_and_before(session):
    """Flanges and a hole on the moved part, before the jog and after it."""
    design = Design(session)
    key = plate(design)
    end = segment(key, "c6")
    at, other = line(design, 50.0), line(design, 45.0)
    made = design.add(jog(at, 10), "a jog")
    later = design.add(flange({"feature": made, "slot": 1}, end), "a flange beyond the step")
    hole = cut_circle(design, [80.0, 20.0], 8.0)
    with_them = design.volume()
    names = design.names()
    for definition, rise, what in ((jog(at, 15), 15.0, "another offset"),
                                   (jog(other, 10), 10.0, "another line"),
                                   (jog(at, 10, angle=QUARTER * 2.0 / 3.0), None,
                                    "another angle")):
        design.edit(made, definition, what)
        design.ok(later, f"{what}: the flange")
        design.ok(hole, f"{what}: the hole")
        check(design.names() == names, f"{what}: other names: {design.names()}")
        check(len(design.state()["bends"]) == 3, f"{what}: three bends")
        near(design.box()[1][0], LENGTH, f"{what}: the flange stays where it was", 1e-5)
        if rise:
            close(design.volume(), with_them + volume(QUARTER, rise) - volume(QUARTER, 10.0),
                  f"{what}: the volume")
    print("ok   a flange and a hole beyond the step stay when it changes")

    before = Design(session)
    key = plate(before)
    before.add(flange(PANEL, segment(key, "c6")), "a flange")
    flanged = before.volume()
    made = before.add(jog(line(before, 50.0), 10), "a jog of a sheet with a flange")
    check(len(before.state()["bends"]) == 3, "the flange's bend and the step's")
    close(before.volume(), flanged + volume(QUARTER, 10.0) - T * LENGTH * WIDTH,
          "the volume with the flange moved along")
    near(before.box()[1][0], LENGTH, "the flange keeps its place along the sheet", 1e-5)
    print("ok   a flange that was there moves along")


def check_flat(session, cli, work):
    """Unfold, Refold, the Flat Pattern, its tables and its DXF; saved and
    opened again; undone."""
    design = Design(session)
    plate(design)
    flat = design.names()
    at = line(design, 50.0)
    design.command({"cmd": "add_parameter", "name": "step", "value": "10 mm"})
    made = design.add(jog(at, "step"), "a jog by a parameter")
    names = design.names()
    more = added(QUARTER, 10.0)

    pattern = design.pattern()
    check([b["bend"] for b in pattern["bends"]] == [{"feature": made, "slot": 0},
                                                   {"feature": made, "slot": 1}],
          f"the Flat Pattern's bends: {pattern['bends']}")
    check({b["direction"] for b in pattern["bends"]} == {"up", "down"}, "one up and one down")
    near(pattern["bends"][0]["angle"], -pattern["bends"][1]["angle"], "opposite angles", 1e-12)
    middles = []
    for bend in pattern["bends"]:
        check(len(bend["centerlines"]) == 1, f"one bend line: {bend}")
        a, b = bend["centerlines"][0]["start"], bend["centerlines"][0]["end"]
        near(math.dist(a, b), WIDTH, "a bend line's length", 1e-5)
        middles.append([(a[i] + b[i]) / 2.0 for i in range(2)])
    near(math.dist(*middles), allowance(QUARTER) + wall(QUARTER, 10.0),
         "the bend lines' distance", 1e-5)
    table = design.query({"query": "bend_table", "body": BODY})
    check(table["bends"] == 2 and sorted(r["order"] for r in table["rows"]) == [1, 2],
          f"the bend table: {table}")
    print("ok   the Flat Pattern's two bend lines and the bend table")

    unfold = design.add(laid_flat(made), "Unfold")
    close(design.volume(), T * WIDTH * (LENGTH + more), "laid flat")
    low, high = design.box()
    near(high[2] - low[2], T, "laid flat it is as high as it is thick", 1e-5)
    design.add({"type": "sheet_refold", "body": BODY, "unfold": unfold}, "Refold")
    close(design.volume(), volume(QUARTER, 10.0), "folded back")
    check(design.names() == names, "the names after Refold")
    design.undo()
    design.undo()
    # The second bend alone: the moved part goes on along the wall.
    one = design.add(laid_flat(made, [1]), "Unfold of one bend")
    low, high = design.box()
    check(high[2] - low[2] > 40.0, f"the moved part stands up: {low} {high}")
    design.add({"type": "sheet_refold", "body": BODY, "unfold": one}, "Refold of one bend")
    close(design.volume(), volume(QUARTER, 10.0), "the one bend folded back")
    design.undo()
    design.undo()
    print("ok   Unfold and Refold, both bends and one")

    design.command({"cmd": "set_parameter", "name": "step", "value": "14 mm"})
    close(design.volume(), volume(QUARTER, 14.0), "the parameter's step")
    design.session.tool("document_save", {"document": design.document, "path": "jog.mitcad",
                                          "overwrite": True})
    opened = Design(session, "jog.mitcad")
    check(opened.names() == names, "the names after opening again")
    close(opened.volume(), volume(QUARTER, 14.0), "the volume after opening again")
    design.undo()
    close(design.volume(), volume(QUARTER, 10.0), "the parameter undone")
    design.undo()
    check(design.names() == flat, f"undone it is not the flat sheet: {design.names()}")
    print("ok   a parameter, save and reopen, undo")

    script = os.path.join(work, "flat.json")
    with open(script, "w", encoding="utf-8") as file:
        json.dump([{"cmd": "export_flat_pattern_dxf", "body": BODY, "path": "jog.dxf"}], file)
    ran = subprocess.run([cli, "run", script, "--open", os.path.join(work, "jog.mitcad")],
                         cwd=work, capture_output=True, text=True, encoding="utf-8",
                         errors="replace", timeout=TIMEOUT)
    check(ran.returncode == 0, f"the export: {ran.stdout[-2000:]} {ran.stderr[-2000:]}")
    layers = dxf_layers(os.path.join(work, "jog.dxf"))
    check(layers == {"CUT_OUTER": 4, "BEND_UP": 1, "BEND_DOWN": 1}, f"the DXF: {layers}")
    print("ok   the DXF: the blank's four edges, one bend line up and one down")


def dxf_layers(path):
    """How many entities a DXF file has on each layer."""
    with open(path, encoding="utf-8", errors="replace") as file:
        lines = [text.strip() for text in file]
    count = {}
    section, entity = None, False
    for code, value in zip(lines[0::2], lines[1::2]):
        if code == "0":
            entity = section == "ENTITIES" and value != "ENDSEC"
            if value == "ENDSEC":
                section = None
        elif code == "2" and section is None:
            section = value
        elif code == "8" and entity:
            count[value] = count.get(value, 0) + 1
            entity = False
    return count


def check_processes(session):
    for process in ("metal", "board"):
        design = Design(session)
        plate(design, process=process)
        design.add(jog(line(design, 50.0), 10), f"a jog in {process}")
        close(design.volume(), volume(QUARTER, 10.0), f"the volume in {process}")
    design = Design(session)
    plate(design, process="laser_sheet")
    design.refused(jog(line(design, 50.0), 10), ["Laser Sheet", "Kerf Bend"])
    # Too near the end: no flat material past the second bend.
    design = Design(session)
    plate(design)
    design.refused(jog(line(design, 97.0), 10, keep_length=False), ["ends inside the step"])
    print("ok   metal and board; laser sheet and a step past the end refused in words")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    cli = os.path.abspath(args.cli)

    session = Session(cli, work)
    check_measures(session)
    check_least(session)
    check_two_folds(session)
    check_across(session)
    check_later_and_before(session)
    check_flat(session, cli, work)
    check_processes(session)
    session.close()
    print("sheet jog: all checks passed")


if __name__ == "__main__":
    main()

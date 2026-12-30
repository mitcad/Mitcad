# SPDX-License-Identifier: MIT
"""A board sheet folded along a curved line, with the real kernel
(mitcad#6787).

Through `mitcad-cli mcp`, on 1.5 mm board:

- a strip between circles of 100 and 140 mm over 80 degrees, folded along
  the circle of 120 between them by 90 degrees: ten faces, every one a plane
  or a cone, the volume the blank's area times the thickness, the crease on
  the front and on the back a circle of 120 cos 45 degrees as long as the
  drawn arc; by 60 degrees the same faces by name and a crease of 120 cos 30
  degrees; twice as thick, twice the volume; undone step by step;
- the same strip with a round hole drawn across the crease; Unfold lays it
  flat with its drawn area, a Sheet Cut and an Extrude cut two holes more,
  one of them across the crease, and Refold folds it back with them; saved
  and opened again it is the same sheet;
- a line, an arc and a line: planes along the lines, cones along the arc;
- a rectangle whose ends cross the arc at a slant, valid, of its volume;
- an open strip of 254 degrees folded by 90, a lamp shade; one of 255
  degrees refused, because its ends would meet;
- the same fold on a metal sheet refused in words.

The saved strip opened by `mitcad-cli run`: its die line as DXF has the
outline of the drawn blank and the crease as one arc on a crease layer, and
is written as PDF; the crease is an arc on the crease layer of a cut sheet's
DXF too, and in a drawing's Flat Pattern view.

  python3 sheet-curved-fold-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import queue
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
PROTOCOL = "2025-11-25"
BODY = "F3.b0"
PANEL = {"feature": "F3", "slot": 0}
THICKNESS = 1.5
# The volume and the areas against the closed form, relative.
CLOSE = 1e-6
# Radii and lengths of the crease against the closed form, mm.
NEAR = 1e-5


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def close(a, b, what, tolerance=CLOSE):
    check(abs(a - b) <= tolerance * max(1.0, abs(b)), f"{what}: {a}, not {b}")


def at(radius, degrees):
    a = math.radians(degrees)
    return [radius * math.cos(a), radius * math.sin(a)]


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
                                    "clientInfo": {"name": "mitcad-sheet-curved-fold-test",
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

    def try_feature(self, definition):
        """A feature added, whether it evaluates or not: its uid."""
        return self.command({"cmd": "add_feature", "def": definition}, may_fail=True)["uid"]

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def feature(self, uid):
        return self.query({"query": "feature", "uid": uid})

    def ok(self, uid, what):
        found = self.feature(uid)
        check(found["status"] == "ok",
              f"{what}: {found['status']}, {found.get('error')} {found.get('notices')}")

    def add(self, definition, what):
        """A feature that evaluates; its uid."""
        uid = self.try_feature(definition)
        self.ok(uid, what)
        return uid

    def refused(self, definition, words):
        """A feature refused with these words, undone again."""
        uid = self.try_feature(definition)
        found = self.feature(uid)
        check(found["status"] == "error", f"not refused: {found['status']}")
        for word in words:
            check(word in found["error"], f"“{word}” is not in: {found['error']}")
        self.command({"cmd": "undo"})

    def volume(self):
        return self.query({"query": "measure", "a": {"body": BODY}})["a"]["volume"]

    def faces(self):
        return self.query({"query": "faces", "body": BODY, "most": 100000})

    def names(self):
        return sorted(name for face in self.faces() for name in face["names"])

    def count(self, role):
        return sum(1 for name in self.names() if f":{role}" in name)


# --- What is drawn ---------------------------------------------------------


class Drawn:
    """A sketch on the XY plane; points at one place are one point."""

    def __init__(self):
        self.entities = []
        self.points = []
        self.used = 0

    def new(self, letter):
        self.used += 1
        return f"{letter}{self.used}"

    def point(self, p):
        for place, uid in self.points:
            if math.dist(place, p) < 1e-9:
                return uid
        uid = self.new("p")
        self.points.append((p, uid))
        self.entities.append({"id": uid, "type": "point", "at": p})
        return uid

    def line(self, a, b):
        a, b = self.point(a), self.point(b)
        uid = self.new("c")
        self.entities.append({"id": uid, "type": "line", "start": a, "end": b})
        return uid

    def arc(self, a, b, center=(0.0, 0.0)):
        """Counter-clockwise from a to b."""
        c, a, b = self.point(list(center)), self.point(a), self.point(b)
        uid = self.new("c")
        self.entities.append({"id": uid, "type": "arc", "center": c, "start": a, "end": b})
        return uid

    def circle(self, center, radius):
        center = self.point(center)
        uid = self.new("c")
        self.entities.append({"id": uid, "type": "circle", "center": center, "radius": radius})
        return uid

    def add(self, design, what):
        return design.add({"type": "sketch", "plane": "xy", "entities": self.entities}, what)


def region(design, sketch, area):
    """The sketch's region of this area."""
    regions = design.query({"query": "sketch", "uid": sketch})["regions"]
    found = [r["key"] for r in regions if abs(r["area"] - area) <= 1e-6 * area]
    check(len(found) == 1, f"no one region of {area} mm2: {[r['area'] for r in regions]}")
    return {"sketch": sketch, "region": found[0]}


def sheet(design, blank, area, process="board"):
    """Rules F1, the blank F2 and its Face F3."""
    rules = {"type": "sheet_rules", "thickness": THICKNESS, "bend_radius": 2,
             "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
             "bend_relief": {"type": "round", "width": 1, "depth": 3},
             "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}
    if process:
        rules["process"] = process
    design.add(rules, "the rules")
    sketch = blank.add(design, "the blank")
    face = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [region(design, sketch, area)]}, "the sheet")
    check(face == PANEL["feature"], f"the Face is {face}")
    close(design.volume(), area * THICKNESS, "the flat sheet's volume")


def fold(sketch, curves, degrees):
    definition = {"type": "sheet_fold", "body": BODY, "panel": PANEL,
                  "line": {"sketch": sketch, "curve": curves[0]},
                  "stationary_side": "left", "angle": math.radians(degrees)}
    if len(curves) > 1:
        definition["chain"] = curves[1:]
    return definition


def strip(inner, outer, start, end):
    """A strip between two circles about the origin, and its area."""
    blank = Drawn()
    blank.arc(at(outer, start), at(outer, end))
    blank.line(at(outer, end), at(inner, end))
    blank.arc(at(inner, start), at(inner, end))
    blank.line(at(inner, start), at(outer, start))
    return blank, (outer ** 2 - inner ** 2) / 2.0 * math.radians(end - start)


def drawn_arc(design, radius, start, end):
    line = Drawn()
    curve = line.arc(at(radius, start), at(radius, end))
    return line.add(design, "the bend line"), curve


def creases(design, radius):
    """The body's circular edges of this radius: their lengths. (Where a
    hole's edge crosses the crease a little unevenly its two walls end a few
    hundredths of a millimetre apart on it: pieces that short are left out.)"""
    found = design.query({"query": "edges", "body": BODY, "geometry": True, "curve": "circle"})
    return [e["length"] for e in found["edges"] if abs(e["radius"] - radius) <= NEAR
            and e["length"] > 1.0]


def only_planes_and_cones(design, what):
    kinds = {face["surface"] for face in design.faces()}
    check(kinds <= {"plane", "cone"}, f"{what} has {kinds}")


# --- The folded sheets -----------------------------------------------------


def check_strip(session):
    design = Design(session)
    blank, area = strip(100.0, 140.0, 50.0, 130.0)
    sheet(design, blank, area)
    flat = design.names()
    sketch, arc = drawn_arc(design, 120.0, 50.0, 130.0)
    made = design.add(fold(sketch, [arc], 90), "the fold")
    names = design.names()
    check(len(design.faces()) == 10, f"{len(design.faces())} faces: {names}")
    only_planes_and_cones(design, "the folded strip")
    close(design.volume(), area * THICKNESS, "the folded strip's volume")
    drawn = 120.0 * math.radians(80)
    lengths = creases(design, 120.0 * math.cos(math.radians(45)))
    check(len(lengths) == 2, f"the crease on the front and the back: {lengths}")
    for length in lengths:
        close(length, drawn, "the crease's length", NEAR / drawn)
    print("ok   a strip folded along an arc: planes and cones, its volume and crease")

    design.command({"cmd": "edit_feature", "uid": made, "def": fold(sketch, [arc], 60)})
    design.ok(made, "the fold by 60 degrees")
    check(design.names() == names, f"the names changed: {names} to {design.names()}")
    close(design.volume(), area * THICKNESS, "the volume by 60 degrees")
    check(len(creases(design, 120.0 * math.cos(math.radians(30)))) == 2, "the crease by 60 degrees")
    rules = design.feature("F1")["def"]
    rules["thickness"] = 2 * THICKNESS
    design.command({"cmd": "edit_feature", "uid": "F1", "def": rules})
    design.ok(made, "the fold of thicker board")
    check(design.names() == names, "the names changed with the thickness")
    close(design.volume(), 2 * area * THICKNESS, "the thicker sheet's volume")
    design.command({"cmd": "undo"})
    design.command({"cmd": "undo"})
    check(len(creases(design, 120.0 * math.cos(math.radians(45)))) == 2, "the crease undone")
    design.command({"cmd": "undo"})
    check(design.names() == flat, f"undone it is not the flat sheet: {design.names()}")
    print("ok   its angle and thickness edited and undone")

    # Metal: the same sheet without the board's process.
    metal = Design(session)
    sheet(metal, blank, area, "metal")
    sketch, arc = drawn_arc(metal, 120.0, 50.0, 130.0)
    metal.refused(fold(sketch, [arc], 90),
                  ["A press brake folds along straight lines only", "Process Board"])
    print("ok   metal refused")


def check_holes(session):
    """The strip with holes across its crease, left saved for the die line."""
    design = Design(session)
    blank, whole = strip(100.0, 140.0, 50.0, 130.0)
    blank.circle(at(120.0, 95.0), 6.0)
    area = whole - math.pi * 36.0
    sheet(design, blank, area)
    sketch, arc = drawn_arc(design, 120.0, 50.0, 130.0)
    design.add(fold(sketch, [arc], 90), "the fold of a sheet with a hole")
    close(design.volume(), area * THICKNESS, "the holed strip's volume")
    check((design.count("sheet_front"), design.count("sheet_back")) == (2, 2), "its cones")
    print("ok   a hole drawn across the crease")

    unfold = design.add({"type": "sheet_unfold", "body": BODY, "stationary": PANEL, "bends": []},
                        "Unfold")
    close(design.volume(), area * THICKNESS, "the volume laid flat")
    box = [face["bbox"] for face in design.query({"query": "faces", "body": BODY,
                                                  "geometry": True})]
    low = min(b["min"][2] for b in box)
    high = max(b["max"][2] for b in box)
    close(high - low, THICKNESS, "laid flat it is as high as it is thick", 1e-4)
    holes = Drawn()
    holes.circle(at(120.0, 70.0), 5.0)
    first = holes.add(design, "a hole across the crease")
    design.add({"type": "sheet_cut", "body": BODY, "stationary": PANEL, "open_bends": [],
                "profiles": [region(design, first, math.pi * 25.0)]}, "Sheet Cut")
    holes = Drawn()
    holes.circle(at(131.0, 112.0), 4.0)
    second = holes.add(design, "a hole beside the crease")
    design.add({"type": "extrude", "profiles": [region(design, second, math.pi * 16.0)],
                "extent": {"type": "through_all", "both_sides": True}, "operation": "cut",
                "participants": [BODY]}, "Extrude")
    area -= math.pi * 41.0
    close(design.volume(), area * THICKNESS, "the volume with the holes")
    design.add({"type": "sheet_refold", "body": BODY, "unfold": unfold}, "Refold")
    close(design.volume(), area * THICKNESS, "the volume folded back")
    # The crease in three pieces, on the front and on the back.
    pieces = creases(design, 120.0 * math.cos(math.radians(45)))
    check(len(pieces) == 6, f"the crease between the holes: {pieces}")
    print("ok   Unfold, two holes cut, Refold")

    design.command({"cmd": "set_flat_pattern", "body": BODY, "reference_side": "front"})
    pattern = design.query({"query": "flat_pattern", "body": BODY})
    check(pattern["status"] == "valid", f"the Flat Pattern: {str(pattern)[:600]}")
    close(pattern["area"], area, "the Flat Pattern's area")
    crease = pattern["bends"][0]["crease"]
    check([c["type"] for c in crease] == ["arc"] * 3, f"the Flat Pattern's crease: {crease}")

    design.session.tool("document_save", {"document": design.document, "path": "holes.mitcad",
                                          "overwrite": True})
    opened = Design(session, "holes.mitcad")
    check(opened.names() == design.names(), "the names after opening again")
    close(opened.volume(), area * THICKNESS, "the volume after opening again")
    print("ok   saved and opened again")


def check_line_arc_line(session):
    design = Design(session)
    turn = 50.0
    ahead = at(1.0, turn + 90.0)

    def on(p):
        return [p[0] + 30.0 * ahead[0], p[1] + 30.0 * ahead[1]]

    blank = Drawn()
    outer, inner = at(115.0, turn), at(65.0, turn)
    blank.line([115.0, -40.0], [115.0, 0.0])
    blank.arc([115.0, 0.0], outer)
    blank.line(outer, on(outer))
    blank.line(on(outer), on(inner))
    blank.line(on(inner), inner)
    blank.arc([65.0, 0.0], inner)
    blank.line([65.0, 0.0], [65.0, -40.0])
    blank.line([65.0, -40.0], [115.0, -40.0])
    area = (115.0 ** 2 - 65.0 ** 2) / 2.0 * math.radians(turn) + 50.0 * 70.0
    sheet(design, blank, area)
    line = Drawn()
    middle = at(90.0, turn)
    curves = [line.line([90.0, -40.0], [90.0, 0.0]), line.arc([90.0, 0.0], middle),
              line.line(middle, on(middle))]
    sketch = line.add(design, "the bend line")
    design.add(fold(sketch, curves, 120), "the fold along a line, an arc and a line")
    only_planes_and_cones(design, "the sheet folded along a line, an arc and a line")
    check(len(design.faces()) == 22, f"{len(design.faces())} faces: {design.names()}")
    close(design.volume(), area * THICKNESS, "its volume")
    lengths = creases(design, 90.0 * math.cos(math.radians(60)))
    check(len(lengths) == 2, f"its round crease: {lengths}")
    for length in lengths:
        close(length, 90.0 * math.radians(turn), "its round crease's length", NEAR)
    print("ok   planes along the lines and cones along the arc")


def check_slanted_ends(session):
    design = Design(session)
    x = at(120.0, 70.0)[0]
    blank = Drawn()
    corners = [[-x, 90.0], [x, 90.0], [x, 150.0], [-x, 150.0]]
    for i in range(4):
        blank.line(corners[i], corners[(i + 1) % 4])
    area = 2.0 * x * 60.0
    sheet(design, blank, area)
    sketch, arc = drawn_arc(design, 120.0, 70.0, 110.0)
    design.add(fold(sketch, [arc], 90), "the fold of a rectangle")
    close(design.volume(), area * THICKNESS, "the folded rectangle's volume")
    check(design.count("sheet_crease") == 4, f"the joint at its slanted ends: {design.names()}")
    print("ok   edges that cross the line at a slant")


def check_lamp_shade(session):
    design = Design(session)
    blank, area = strip(100.0, 140.0, 0.0, 254.0)
    sheet(design, blank, area)
    sketch, arc = drawn_arc(design, 120.0, 0.0, 254.0)
    design.add(fold(sketch, [arc], 90), "the lamp shade")
    only_planes_and_cones(design, "the lamp shade")
    close(design.volume(), area * THICKNESS, "the lamp shade's volume")
    design = Design(session)
    blank, area = strip(100.0, 140.0, 0.0, 255.0)
    sheet(design, blank, area)
    sketch, arc = drawn_arc(design, 120.0, 0.0, 255.0)
    design.refused(fold(sketch, [arc], 90), ["360.6 degrees"])
    print("ok   a lamp shade of 254 degrees, one of 255 refused")


# --- The die line ----------------------------------------------------------


def dxf_entities(path):
    """(type, layer, {code: [values]}) of a DXF file's entities."""
    with open(path, encoding="utf-8", errors="replace") as file:
        lines = [line.strip() for line in file]
    out = []
    section = None
    for code, value in zip(lines[0::2], lines[1::2]):
        if code == "0":
            if value == "ENDSEC":
                section = None
            elif section == "ENTITIES":
                out.append((value, {}))
        elif code == "2" and section is None:
            section = value
        elif section == "ENTITIES" and out:
            out[-1][1].setdefault(code, []).append(value)
    return [(kind, codes.get("8", [""])[0], codes) for kind, codes in out]


def arc_of(codes):
    """An arc's centre, radius and turn in degrees."""
    turn = (float(codes["51"][0]) - float(codes["50"][0])) % 360.0
    return [float(codes["10"][0]), float(codes["20"][0])], float(codes["40"][0]), turn


def one_crease(entities, path):
    crease = [e for e in entities if e[1] in ("CREASE", "CREASE_REVERSE")]
    check(len(crease) == 1 and crease[0][0] == "ARC",
          f"{path}: the crease is {[(e[0], e[1]) for e in crease]}")
    center, radius, turn = arc_of(crease[0][2])
    close(radius, 120.0, f"{path}: the crease's radius")
    close(turn, 80.0, f"{path}: the crease's turn")
    return center


def check_die_line(session, cli, work):
    design = Design(session)
    blank, area = strip(100.0, 140.0, 50.0, 130.0)
    sheet(design, blank, area)
    sketch, arc = drawn_arc(design, 120.0, 50.0, 130.0)
    design.add(fold(sketch, [arc], 90), "the fold")
    design.command({"cmd": "set_flat_pattern", "body": BODY, "reference_side": "front"})
    design.command({"cmd": "add_drawing", "size": "A3"})
    design.command({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                    "subject": {"type": "flat_pattern", "body": BODY}, "at": [200.0, 150.0],
                    "scale": "1:1"})
    view = design.query({"query": "drawing", "drawing": "D1"})["sheets"][0]["views"][0]
    drawn = [line for line in found_lists(view, "bend_lines") if line.get("arc")]
    check(len(drawn) == 1, f"the crease in the drawing: {str(view)[:1500]}")
    (a, b), center = drawn[0]["line"], drawn[0]["arc"]["center"]
    close(math.dist(a, center), 120.0, "the crease's radius in the drawing")
    close(math.dist(b, center), 120.0, "the crease's radius in the drawing")
    print("ok   the crease an arc in a drawing's Flat Pattern view")

    session.tool("document_save", {"document": design.document, "path": "strip.mitcad",
                                   "overwrite": True})
    steps = [{"cmd": "export_die_line", "body": BODY, "path": "strip.dxf"},
             {"cmd": "export_die_line", "body": BODY, "path": "strip.pdf"},
             {"cmd": "add_cut_sheet", "flat": True, "width": 400, "height": 300,
              "bodies": [BODY]},
             {"cmd": "export_cut_sheet", "drawing": "CutSheet1", "path": "strip-cut.dxf"}]
    script = os.path.join(work, "die-line.json")
    with open(script, "w", encoding="utf-8") as file:
        json.dump(steps, file)
    ran = subprocess.run([cli, "run", script, "--open", os.path.join(work, "strip.mitcad")],
                         cwd=work, capture_output=True, text=True, encoding="utf-8",
                         errors="replace", timeout=TIMEOUT)
    check(ran.returncode == 0, f"the exports: {ran.stdout[-2000:]} {ran.stderr[-2000:]}")

    entities = dxf_entities(os.path.join(work, "strip.dxf"))
    center = one_crease(entities, "the die line")
    outline = [e for e in entities if e[1] == "CUT"]
    arcs = sorted((arc_of(e[2]) for e in outline if e[0] == "ARC"), key=lambda a: a[1])
    check([round(a[1], 6) for a in arcs] == [100.0, 140.0], f"the outline's arcs: {arcs}")
    for middle, _, turn in arcs:
        close(turn, 80.0, "an outline arc's turn")
        check(math.dist(middle, center) <= NEAR, "the crease and the outline have one centre")
    ends = [(tuple(float(e[2][c][0]) for c in ("10", "20")),
             tuple(float(e[2][c][0]) for c in ("11", "21"))) for e in outline if e[0] == "LINE"]
    check(len(ends) == 2 and len(outline) == 4, f"the outline: {[(e[0], e[1]) for e in outline]}")
    for a, b in ends:
        reach = sorted((math.dist(a, center), math.dist(b, center)))
        close(reach[0], 100.0, "an end of the blank")
        close(reach[1], 140.0, "an end of the blank")
    with open(os.path.join(work, "strip.pdf"), "rb") as file:
        check(file.read(5) == b"%PDF-", "the die line's PDF")
    print("ok   the die line: the drawn blank, the crease one arc on its layer")
    one_crease(dxf_entities(os.path.join(work, "strip-cut.dxf")), "the cut sheet")
    print("ok   the crease one arc on the cut sheet")


def found_lists(value, key):
    """Every entry of the lists under this key, at any depth."""
    if isinstance(value, dict):
        out = list(value[key]) if isinstance(value.get(key), list) else []
        for inner in value.values():
            out += found_lists(inner, key)
        return out
    if isinstance(value, list):
        return [entry for inner in value for entry in found_lists(inner, key)]
    return []


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    cli = os.path.abspath(args.cli)

    session = Session(cli, work)
    check_strip(session)
    check_holes(session)
    check_line_arc_line(session)
    check_slanted_ends(session)
    check_lamp_shade(session)
    check_die_line(session, cli, work)
    session.close()
    print("sheet curved fold: all checks passed")


if __name__ == "__main__":
    main()

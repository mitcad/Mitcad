# SPDX-License-Identifier: MIT
"""Propellers with the real kernel (mitcad#7254), through `mitcad-cli mcp`:
the solids are cut, meshed, exported and read back, and held against
tools/propeller-reference.py, which shares no code with MitCad's.

    python3 propeller-test.py --cli <mitcad-cli> --work <folder> --case <case>

- generator: the reference's example of three blades with a round shank, an
  elliptical transition, the longest chord halfway out and a narrower station
  outside: its sections, hub, 120 degree spacing and swept diameter.
- blade: from the circle to the airfoil without a step; a generated profile
  and one of a coordinate file in one blade; constant pitch and blade angles.
- bodies: one blade, both hands, separate bodies, one solid, and with a
  swelling root.
- blend: the blend round the feet of one, two and three blades, and with a
  sharp trailing edge, every one tried; a failure prints the kernel's
  contours.
- tips: every tip within the diameter.
- join: what of a propeller the kernel's union keeps, one thing changed at a
  time; a failure prints the kernel's trace and leaves the operands as BREP.
- recompute: diameter, blade count, pitch, the middle chord by its name,
  profile and tip changed under features that stand on the hub and a blade;
  a station put in and taken out; undo, redo, saved and opened; STEP and 3MF.
- validation: what makes no propeller is refused in words and leaves nothing;
  a parameter that breaks the propeller is mended by the old value.
- study: the bodies in a Propeller study, with its own corrections.
- turbine: a wind turbine read and solved by a Wind Turbine study, against the
  propeller of the same chords (mitcad#8139).
- mcp: made and edited by the commands an agent has, with the reference's
  own examples, tool schemas and refusals.
"""

import argparse
import importlib.util
import json
import math
import os
import queue
import struct
import subprocess
import sys
import threading
import zipfile
from xml.etree import ElementTree

import test_time_scale

TIMEOUT = test_time_scale.limit(100)
PROTOCOL = "2025-11-25"
HERE = os.path.dirname(os.path.abspath(__file__))

spec = importlib.util.spec_from_file_location(
    "propeller_reference", os.path.join(os.path.dirname(HERE), "propeller-reference.py"))
reference = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reference)
# Enough for the shares below: its areas and volumes then move by less than
# a tenth of them.
reference.POINTS, reference.PLACES = 260, 100
PIECES = 160

# The surfaces are within 5e-6 of the outer radius of the definition's.
AREA_SHARE = 2e-4
VOLUME_SHARE = 3e-4
# The STL's largest distance from the surfaces, mm, and what a length and an
# angle (reference.leaning) read from its cut may be off by.
MESH = {"deviation": 0.01, "angle": 0.1}
MESH_LENGTH, MESH_ANGLE = 0.06, 0.05


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def near(actual, expected, share, what):
    check(abs(actual - expected) <= share * abs(expected),
          f"{what}: {actual}, not {expected}")


def within(actual, expected, most, what):
    check(abs(actual - expected) <= most, f"{what}: {actual}, not {expected}")


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace, **environment):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env={**os.environ, **environment})
        self.workspace = workspace
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "mitcad-propeller-test", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def call(self, name, arguments):
        return self.request("tools/call", {"name": name, "arguments": arguments})

    def tool(self, name, arguments):
        result = self.call(name, arguments)
        check(not result.get("isError"), f"{name}: {result} to {json.dumps(arguments)}")
        return result.get("structuredContent", {})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def items(answer, key):
    """A list answer's items (an array, or an object with them)."""
    return answer[key] if isinstance(answer, dict) else answer


class Design:
    """One design open in the session."""

    def __init__(self, session, document=None):
        self.session = session
        self.document = document or session.tool("document_create", {})["document"]

    def query(self, request):
        return self.session.tool("model_query", {"document": self.document,
                                                 "query": request})["result"]

    def command(self, command):
        content = self.session.tool("model_command", {"document": self.document,
                                                      "command": command})
        answer = content.get("result")
        check(isinstance(answer, dict), f"{json.dumps(command)}: {content}")
        return answer

    def refused(self, command, words):
        """A command that changes nothing, with `words` in its reason."""
        result = self.session.call("model_command", {"document": self.document,
                                                     "command": command})
        content = result.get("structuredContent", {})
        check(result.get("isError") and words in json.dumps(result) and not content.get("applied"),
              f"not refused with \"{words}\": {result} to {json.dumps(command)}")

    def good(self, uid):
        feature = self.query({"query": "feature", "uid": uid})
        check(feature.get("status") == "ok", f"{uid}: {feature}")
        return feature["def"]

    def add(self, definition):
        """The new feature's uid; it must be good."""
        uid = self.command({"cmd": "add_feature", "def": definition})["uid"]
        self.good(uid)
        return uid

    def edit(self, uid, **fields):
        """The propeller with some of its fields changed, None taken away."""
        definition = self.good(uid)
        for key, value in fields.items():
            if value is None:
                definition.pop(key, None)
            else:
                definition[key] = value
        self.command({"cmd": "edit_feature", "uid": uid, "def": definition})
        self.good(uid)

    def bodies(self):
        found = items(self.query({"query": "bodies", "properties": True}), "bodies")
        return {body["uid"]: body for body in found or []}

    def faces(self, body):
        """The names of its faces, all of them."""
        return sorted(name for face in self.face_list(body) for name in face["names"])

    def face_list(self, body, **fields):
        """Every face: a request that sets no `most` gets the first 40 over MCP."""
        return items(self.query({"query": "faces", "body": body, "most": 10000, **fields}), "faces")

    def parameters(self):
        found = items(self.query({"query": "parameters"}), "parameters")
        return {p["name"]: p["value"] for p in found or []}

    def blade(self, uid="F1", **fields):
        return self.query({"query": "propeller_blade", "uid": uid, **fields})

    def cut(self, body, distance, turn=0.0, level=None):
        """The body's section by the plane square to the direction `turn`
        degrees from x, `distance` from the axis; or level at z = `level`."""
        c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
        plane = ({"origin": [distance * c, distance * s, 0], "normal": [c, s, 0]}
                 if level is None else {"origin": [0, 0, level], "normal": [0, 0, 1]})
        return self.query({"query": "section", "plane": plane, "bodies": [body]})

    def export(self, name, form, **fields):
        self.session.tool("model_export", {
            "document": self.document, "path": name, "format": form, "overwrite": True, **fields})
        return os.path.join(self.session.workspace, name)

    def mesh(self, body, name="propeller.stl"):
        """The body's triangles, from its STL."""
        with open(self.export(name, "stl", bodies=[body], refinement=MESH), "rb") as file:
            data = file.read()
        count = struct.unpack_from("<I", data, 80)[0]
        check(len(data) == 84 + 50 * count and count > 100, f"{name}: {len(data)} bytes")
        return [[struct.unpack_from("<3f", data, 84 + 50 * i + 12 * corner) for corner in (1, 2, 3)]
                for i in range(count)]


# ---- The definitions ----

NACA_4412 = {"type": "naca_four_digit", "camber_ratio": "4 %", "camber_position_ratio": "40 %",
             "thickness_ratio": "12 %"}
NACA_0018 = {"type": "naca_four_digit", "camber_ratio": 0, "camber_position_ratio": 0,
             "thickness_ratio": "18 %"}


def circle(radius, diameter, **fields):
    return {"radius": radius, "section": {"type": "circle", "diameter": diameter}, **fields}


def ellipse(radius, chord, thickness, **fields):
    return {"radius": radius,
            "section": {"type": "ellipse", "chord": chord, "thickness": thickness}, **fields}


def airfoil(radius, chord, profile=None, **fields):
    section = {"type": "airfoil", "chord": chord}
    if profile:
        section["profile"] = profile
    return {"radius": radius, "section": section, **fields}


def propeller(**fields):
    """The reference's example; None takes a field away."""
    definition = {
        "type": "propeller", "plane": "xy", "diameter": "300 mm", "count": 3,
        "hub_diameter": "40 mm", "hub_length": "32 mm", "bore_diameter": "8 mm",
        "profile": NACA_4412,
        "stations": [circle(22, 14), circle(30, 14), ellipse(42, 20, 11), airfoil(75, 34),
                     airfoil(135, 18)],
        "pitch": "150 mm", "tip": {"type": "elliptical", "length": "12 mm"},
        "operation": "new_body"}
    definition.update(fields)
    return {key: value for key, value in definition.items() if value is not None}


def single(**fields):
    return propeller(output="single_blade", bore_diameter=None, **fields)


# ---- What a mesh says ----

def slice_of(triangles, distance, turn=0.0, hand=1.0):
    """The lines where the plane of Design.cut goes through a mesh's
    triangles, all one way round, their ends as the reference has points:
    against the way the blade moves, and the way it pulls. `hand` is -1 for a
    counterclockwise propeller."""
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    lines = []
    for triangle in triangles:
        ahead = [p[0] * c + p[1] * s - distance for p in triangle]
        ends = {}
        for i in range(3):
            a, b = ahead[i], ahead[(i + 1) % 3]
            if (a < 0) != (b < 0):
                share = a / (a - b)
                p, q = triangle[i], triangle[(i + 1) % 3]
                x, y, z = (p[k] + share * (q[k] - p[k]) for k in range(3))
                # In by one side of the triangle and out by another: which is
                # which goes by the way the triangle is turned.
                ends[a < 0] = (-hand * (y * c - x * s), z)
        if ends:
            lines.append((ends[True], ends[False]))
    check(len(lines) > 10, f"the mesh has no section {distance} mm from the axis")
    return lines


def farthest(triangles):
    """The diameter the mesh sweeps about z."""
    return 2 * max(math.hypot(p[0], p[1]) for triangle in triangles for p in triangle)


def check_blade_section(design, body, triangles, blade, radius, hand=1.0, turn=0.0):
    """One section of a body and its mesh against the reference blade's."""
    where = f"{radius} mm from the axis"
    near(design.cut(body, radius, turn)["area"], blade.section_area(radius), AREA_SHARE,
         f"the section's area {where}")
    lines, outline = slice_of(triangles, radius, turn, hand), blade.section(radius)
    within(reference.widest([end for line in lines for end in line])[0],
           reference.widest(outline)[0], MESH_LENGTH, f"the section's length {where}")
    angle, _ = reference.leaning(lines)
    wanted, longer = reference.leaning(list(zip(outline, outline[1:] + outline[:1])))
    if longer > 1.2:  # nearly a circle has no angle
        within(angle, wanted, MESH_ANGLE, f"the section's angle {where}")


def rounding(shank, hub):
    """The part of a round shank between a hub's surface and the plane that
    touches it, which a blade cut by the hub has more, mm³."""
    n = 2000
    total = 0.0
    for i in range(n):
        x = shank * ((i + 0.5) / n - 0.5)
        total += (0.5 * hub - math.sqrt(0.25 * hub * hub - x * x)) * 2 * math.sqrt(
            0.25 * shank * shank - x * x) * shank / n
    return total


# ---- generator ----

def generator(session):
    design = Design(session)
    uid = design.add(propeller())
    bodies = design.bodies()
    check([(b["uid"], b["name"]) for b in bodies.values()] == [("F1.b0", "Propeller")], f"{bodies}")
    body = "F1.b0"
    blade = reference.example()
    triangles = design.mesh(body)

    # The sections: the shank, the transition, the longest chord and out.
    for radius in (22, 36, 42, 60, 75, 100, 120, 135):
        check_blade_section(design, body, triangles, blade, radius)
    report = design.blade(uid, radii=[30, 36, 60, 100, 135])
    for section in report["sections"]:
        radius = section["radius"]
        within(section["chord"], blade.chord(radius), 1e-6, f"the chord at {radius}")
        within(section["blade_angle_deg"], math.degrees(blade.angle(radius)), 1e-6,
               f"the angle at {radius}")
    within(report["widest"]["radius"], 75, 0.05, "where the chord is the longest")
    within(report["widest"]["chord"], 34, 1e-6, "the longest chord")
    within(report["tip_start_radius"], blade.start, 1e-3, "where the tip starts")

    # The hub: a ring of 40 on 8, 32 long, half of it on either side.
    level = design.cut(body, 0, level=15.9)
    near(level["area"], math.pi / 4 * (40 ** 2 - 8 ** 2), 1e-6, "the hub's section")
    check(level["bodies"][0]["faces"] == 1 and level["bodies"][0]["holes"] == 1, f"{level}")
    box = bodies[body]["bbox"]
    within(box["max"][2], 16, 1e-3, "the hub's front")
    within(box["min"][2], -16, 1e-3, "the hub's back")

    # Three blades alike, 120 degrees apart, and nothing between them.
    within(report["spacing_deg"], 120, 1e-9, "the spacing")
    for turn in (120, 240):
        for radius in (36, 75, 120):
            check_blade_section(design, body, triangles, blade, radius, turn=turn)
    for turn in (60, 180, 300):
        between = design.cut(body, 100, turn)
        check(not between["area"], f"material between the blades at {turn}: {between}")

    swept = farthest(triangles)
    within(swept, 300, 0.05, "the swept diameter")
    check(swept <= 300.001, f"the blades sweep {swept} mm")

    # Turned as a whole, and pulling the other way on a face from below.
    design.edit(uid, start_angle="30 deg")
    near(design.cut(body, 75, 30)["area"], blade.section_area(75), AREA_SHARE, "turned by 30°")


# ---- blade ----

def selig(name, sides):
    """A coordinate file's text: from the trailing edge over the upper
    surface and back along the lower one."""
    lower, upper = sides
    points = upper[::-1] + lower[1:]
    return "\n".join([name, *(f" {x:.7f} {y:.7f}" for x, y in points)]) + "\n"


def check_tips(session):
    """Every end within the diameter, by its volume and its farthest point."""
    design = Design(session)
    kinds = [
        ({"type": "flat"}, ("flat",)),
        ({"type": "rounded", "length": 5, "chord_reference_ratio": "50 %"}, ("rounded", 5.0, 0.5)),
        ({"type": "elliptical", "length": 20, "chord_reference_ratio": "25 %"},
         ("elliptical", 20.0, 0.25)),
        ({"type": "raked", "length": 14, "rake_angle": "30 deg", "end_chord_ratio": "50 %"},
         ("raked", 14.0, 0.5, 30.0, 0.5)),
        ({"type": "pointed", "length": 18}, ("pointed", 18.0, 0.5))]
    stations = [circle(22, 14), ellipse(42, 20, 11), airfoil(75, 34), airfoil(125, 20)]
    uid = design.add(single(stations=stations, tip=kinds[0][0]))
    more = rounding(14, 40)
    outlines = reference.example().stations
    for tip, kind in kinds:
        if kind[0] != "flat":
            design.edit(uid, tip=tip)
        blade = reference.example(tip=kind, circles=1, stations=[
            (22.0, 14.0, outlines[0][2], None), (42.0, 20.0, outlines[2][2], None),
            (75.0, 34.0, outlines[3][2], None), (125.0, 20.0, outlines[3][2], None)])
        found = design.bodies()["F1.b1"]
        near(found["volume"], blade.volume(20.0, PIECES) + more, VOLUME_SHARE, f"a {kind[0]} tip")
        report = design.blade(uid)
        within(report["tip_start_radius"], blade.start, 1e-3, f"where a {kind[0]} tip starts")
        within(report["tip"][0], blade.end, 1e-3, f"where a {kind[0]} tip ends")
        swept = farthest(design.mesh("F1.b1", f"{kind[0]}.stl"))
        within(swept, 300, 0.05, f"the diameter with a {kind[0]} tip")
        pointed = kind[0] in ("elliptical", "pointed")
        check(("F1:blade1_tip" in design.faces("F1.b1")) != pointed,
              f"{kind[0]}: {design.faces('F1.b1')}")


def check_bodies(session):
    """One blade, the hub and the blades, one solid, and both hands."""
    design = Design(session)
    uid = design.add(single())
    alone = design.bodies()
    check([(b["uid"], b["name"]) for b in alone.values()] == [("F1.b1", "Blade 1")], f"{alone}")
    one = alone["F1.b1"]
    near(one["volume"], reference.example().volume(20.0, PIECES) + rounding(14, 40), VOLUME_SHARE,
         "one blade")
    # (The round shank's faces for themselves.)
    check(design.faces("F1.b1") == sorted(f"F1:blade1_{part}" for part in (
        "lower", "root", "shank_lower", "shank_trailing_edge", "shank_upper",
        "trailing_edge", "upper")), f"{design.faces('F1.b1')}")

    # The other hand is the same blade mirrored: across the way it moves,
    # not along the shaft.
    design.edit(uid, rotation="counterclockwise")
    other = design.bodies()["F1.b1"]
    near(other["volume"], one["volume"], 1e-6, "the other hand's volume")
    for axis, sign in enumerate((1, -1, 1)):
        within(other["center"][axis], sign * one["center"][axis], 1e-4, "the other hand's center")
    triangles = design.mesh("F1.b1", "counterclockwise.stl")
    check_blade_section(design, "F1.b1", triangles, reference.example(), 75, hand=-1.0)
    report = design.blade(uid)
    check(report["axis"] == [0, 0, 1] and report["motion"][1] == -1, f"{report}")
    lead, trail = report["stations"][3]["leading_edge"], report["stations"][3]["trailing_edge"]
    check(lead[1] < trail[1] and lead[2] > trail[2], f"the leading edge: {lead}, {trail}")

    # The hub with its bore and each blade.
    design.edit(uid, rotation=None, output="separate", bore_diameter="8 mm")
    parts = design.bodies()
    check([(b["uid"], b["name"]) for b in parts.values()] == [
        ("F1.b0", "Hub"), ("F1.b1", "Blade 1"), ("F1.b2", "Blade 2"), ("F1.b3", "Blade 3")],
        f"{parts}")
    ring = math.pi / 4 * (40 ** 2 - 8 ** 2) * 32
    near(parts["F1.b0"]["volume"], ring, 1e-6, "the hub alone")
    for number in (1, 2, 3):
        near(parts[f"F1.b{number}"]["volume"], one["volume"], 1e-6, f"blade {number}")

    # One solid of all of them: three blades, a single one, and two in line.
    for count in (3, 1, 2):
        design.edit(uid, output=None, count=count)
        whole = design.bodies()
        check(list(whole) == ["F1.b0"] and whole["F1.b0"]["kind"] == "solid", f"{whole}")
        near(whole["F1.b0"]["volume"], ring + count * one["volume"], 1e-5,
             f"the joined solid with {count} blades")
    # A swelling root: at the hub's surface a third as large again.
    design.edit(uid, count=3, transition={"length": "10 mm", "growth_ratio": "130 %"})
    blade = reference.example(transition=(10.0, 1.3))
    for radius in (22, 26, 30, 36):
        near(design.cut("F1.b0", radius)["area"], blade.section_area(radius), AREA_SHARE,
             f"the swelling root at {radius}")


def blade_case(session):
    # From the circle to the airfoil: no step anywhere.
    design = Design(session)
    uid = design.add(single())
    blade = reference.example()
    last = None
    for radius in (29, 31, 34, 38, 41, 43, 48, 56, 66, 74, 76):
        found = design.cut("F1.b1", radius)["area"]
        near(found, blade.section_area(radius), AREA_SHARE, f"the area at {radius}")
        check(last is None or abs(found - last) < 0.35 * last, f"a step at {radius}: {found}, {last}")
        last = found

    # A constant pitch at several radii, then angles of its own.
    triangles = design.mesh("F1.b1", "pitched.stl")
    for radius in (65, 80, 95, 110, 130):
        wanted = math.degrees(math.atan2(150, 2 * math.pi * radius))
        section = design.blade(uid, radii=[radius])["sections"][0]
        within(section["blade_angle_deg"], wanted, 1e-6, f"the pitch at {radius}")
        check_blade_section(design, "F1.b1", triangles, blade, radius)
    given = {42.0: 38.0, 75.0: 24.0, 105.0: 15.0, 135.0: 8.0}
    stations = [circle(22, 14), circle(30, 14),
                ellipse(42, 20, 11, blade_angle="38 deg"), airfoil(75, 34, blade_angle="24 deg"),
                airfoil(105, 27, blade_angle="15 deg"), airfoil(135, 18, blade_angle="8 deg")]
    design.edit(uid, pitch=None, stations=stations)
    rings = blade.stations
    twisted = reference.example(pitch=None, stations=[
        *rings[:2], (42.0, 20.0, rings[2][2], 38.0), (75.0, 34.0, rings[3][2], 24.0),
        (105.0, 27.0, rings[3][2], 15.0), (135.0, 18.0, rings[3][2], 8.0)])
    triangles = design.mesh("F1.b1", "angles.stl")
    for station in design.blade(uid)["stations"][2:]:
        within(station["blade_angle_deg"], given[round(station["radius"], 6)], 1e-6, "a given angle")
    for radius in (42, 60, 75, 90, 105, 120, 135):
        check_blade_section(design, "F1.b1", triangles, twisted, radius)

    # A file's profile for the blade and a generated one at one station.
    thin = reference.naca(0.02, 0.4, 0.09)
    answer = design.query({"query": "airfoil_profile", "file": selig("THIN SECTION", thin)})
    check(answer["file"]["name"] == "THIN SECTION", f"{answer}")
    stations = [circle(22, 14), ellipse(42, 20, 11), airfoil(75, 34, NACA_0018),
                airfoil(105, 27), airfoil(135, 18)]
    design.edit(uid, pitch="150 mm", profile=answer["profile"], stations=stations)
    for radius, sides, chord in ((75, reference.naca(0, 0, 0.18), 34), (105, thin, 27),
                                 (135, thin, 18)):
        wanted = abs(reference.area(reference.ring(sides, 0.25))) * chord ** 2
        near(design.cut("F1.b1", radius)["area"], wanted, 1e-3, f"the profile at {radius}")


# ---- blend ----

def blend_case(session):
    """What the blend adds round each foot, every propeller tried before the
    test fails, so that one run tells which feet the kernel cannot round."""
    sharp = {"type": "sharp"}
    cases = [("three blades", {}), ("one blade", {"count": 1}), ("two blades", {"count": 2}),
             ("one blade with a sharp trailing edge", {"count": 1, "trailing_edge": sharp})]
    # A fillet of 1.5 round a shank of 14: a square corner's section of
    # (1 - pi / 4) r² in front and behind, and 0.41 of it at the sides, where
    # the hub falls away and the corner opens to 110 degrees. Added up along
    # the rim on the hub, 0.684 of the square corner's round a circle of 14.
    square = (1 - math.pi / 4) * 1.5 ** 2 * math.pi * 14
    wrong = []
    for what, fields in cases:
        session.stderr.write(f"propeller-blend: {what}\n".encode("utf-8"))
        session.stderr.flush()
        design = Design(session)
        volumes = []
        for uid, radius in (("F1", None), ("F2", "1.5 mm")):
            # (Not Design.add: a failed one is told with the others.)
            session.call("model_command", {"document": design.document, "command": {
                "cmd": "add_feature", "def": propeller(**fields, blend_radius=radius)}})
            feature = design.query({"query": "feature", "uid": uid})
            body = design.bodies().get(f"{uid}.b0", {})
            volumes.append(body.get("volume", 0.0))
            if feature.get("status") != "ok" or body.get("kind") != "solid":
                wrong.append(f"{what}, blend {radius}: {json.dumps(feature.get('error', feature))}")
        share = (volumes[1] - volumes[0]) / (fields.get("count", 3) * square)
        print(f"{what}: {volumes[0]:.3f} mm³, with its blend {volumes[1]:.3f} mm³, "
              f"{share:.3f} of a square corner's")
        if not abs(share - 0.684) <= 0.02:
            wrong.append(f"{what}: the blend adds {share} of a square corner's, not 0.684")
    if wrong:
        with open(os.path.join(session.workspace, "mcp-stderr.txt"), encoding="utf-8",
                  errors="replace") as file:
            for line in file:
                if line.startswith("propeller-blend:") or "contour" in line:
                    print(line.rstrip()[:1500])
        fail("; ".join(wrong))


# ---- join ----

def join_case(session):
    """Each propeller's volume against the hub's and its blades', every one
    tried before the test fails, so that one run tells what the union needs."""
    ring = math.pi / 4 * 40 ** 2 * 32
    flat = {"type": "flat"}
    sharp = {"type": "sharp"}
    cases = [("one blade", {"count": 1}),
             ("one blade turned", {"count": 1, "start_angle": "50 deg"}),
             ("one blade with a flat tip", {"count": 1, "tip": flat}),
             ("one blade with a sharp trailing edge", {"count": 1, "trailing_edge": sharp}),
             ("one blade, flat and sharp", {"count": 1, "tip": flat, "trailing_edge": sharp}),
             ("three blades", {}),
             ("three blades, bored", {"bore_diameter": "8 mm"})]
    wrong = []
    for what, fields in cases:
        fields = {"bore_diameter": None, **fields}
        count = fields.get("count", 3)
        design = Design(session)
        volumes = []
        for uid, output in (("F1", "separate"), ("F2", None)):
            say = f"{what}, {output or 'joined'}"
            session.stderr.write(f"propeller-join: {say}\n".encode("utf-8"))
            session.stderr.flush()
            # (Not Design.add: a failed one is told with the others.)
            session.call("model_command", {"document": design.document, "command": {
                "cmd": "add_feature", "def": propeller(**fields, output=output)}})
            feature = design.query({"query": "feature", "uid": uid})
            volumes.append(sum(body["volume"] for name, body in design.bodies().items()
                               if name.startswith(uid + ".")))
            if feature.get("status") != "ok":
                wrong.append(f"{say}: {json.dumps(feature.get('error', feature))}")
        apart, joined = volumes
        hub = ring - (math.pi / 4 * 8 ** 2 * 32 if fields["bore_diameter"] else 0)
        print(f"{what}: joined {joined:.3f} mm³, apart {apart:.3f} mm³, the hub {hub:.3f} mm³")
        if not (apart > hub + 1000 * count and abs(joined - apart) <= 1e-5 * apart):
            wrong.append(f"{what}: joined {joined}, apart {apart}, the hub alone {hub}")
    if wrong:
        with open(os.path.join(session.workspace, "mcp-stderr.txt"), encoding="utf-8",
                  errors="replace") as file:
            for line in file:
                if line.startswith(("propeller-join:", "boolean-trace: ")) and "brep|" not in line:
                    print(line.rstrip()[:1500])
        print(f"the operands and results as BREP: {session.workspace}")
        fail("; ".join(wrong))


# ---- recompute ----

def check_files(session, design, body):
    """The propeller through STEP and 3MF."""
    volume = design.bodies()[body]["volume"]
    design.command({"cmd": "set_body_material", "uid": body, "material": "aluminum"})
    mass = design.query({"query": "properties", "bodies": [body]})
    near(mass["total"]["mass"], volume * 2.7e-6, 0.02, "its mass in aluminum, kg")
    design.export("propeller.step", "step", bodies=[body])
    back = Design(session)
    session.tool("model_import", {"document": back.document, "path": "propeller.step",
                                  "wrap": False})
    read = list(back.bodies().values())
    check(len(read) == 1 and read[0]["kind"] == "solid", f"{read}")
    near(read[0]["volume"], volume, 1e-5, "the STEP file's volume")

    path = design.export("propeller.3mf", "3mf", bodies=[body], refinement=MESH)
    total, far = 0.0, 0.0
    with zipfile.ZipFile(path) as package:
        for name in package.namelist():
            if not name.lower().endswith(".model"):
                continue
            root = ElementTree.fromstring(package.read(name))
            for mesh in (e for e in root.iter() if e.tag.split("}")[-1] == "mesh"):
                points = [tuple(float(v.get(axis)) for axis in "xyz")
                          for v in mesh.iter() if v.tag.split("}")[-1] == "vertex"]
                far = max(far, *(math.hypot(p[0], p[1]) for p in points))
                for triangle in (t for t in mesh.iter() if t.tag.split("}")[-1] == "triangle"):
                    a, b, c = (points[int(triangle.get(v))] for v in ("v1", "v2", "v3"))
                    total += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                              + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6
    near(total, volume, 5e-3, "the 3MF file's volume")
    within(far, 150, 0.03, "the 3MF file's radius")


def recompute(session):
    design = Design(session)
    design.command({"cmd": "add_parameter", "name": "Swept", "expression": "300 mm", "unit": "mm"})
    stations = [circle(22, 14), circle(30, 14), ellipse(42, 20, 11),
                {"radius_ratio": "50 %", "name": "Middle",
                 "section": {"type": "airfoil", "chord": "MiddleChord = 34 mm"}},
                {"radius_ratio": "90 %", "section": {"type": "airfoil", "chord": "18 mm"}}]
    uid = design.add(propeller(diameter="Swept", pitch="Pitch = 150 mm", stations=stations,
                               output="separate"))
    # What stands on it: a gauge by the named chord, a boss on the hub's
    # front and a hole through the second blade's upper surface.
    gauge = design.add({"type": "box", "plane": "xy", "corner": [200, 200], "length": "MiddleChord",
                        "width": 10, "height": 10, "operation": "new_body"})
    boss = design.add({"type": "cylinder", "plane": {"body": "F1.b0", "face": "F1:hub_front"},
                       "center": [0, 14], "diameter": 6, "height": 5, "operation": "join",
                       "participants": ["F1.b0"]})
    # Blade 2 at 120 degrees, 75 mm out.
    hole = design.add({"type": "cylinder", "plane": "xy", "center": [-37.5, 64.952], "diameter": 3,
                       "height": 40, "symmetric": True, "operation": "cut",
                       "participants": ["F1.b2"]})
    others = (gauge, boss, hole)
    names = {body: design.faces(body) for body in ("F1.b0", "F1.b1", "F1.b2")}
    check(any(name.startswith(f"{hole}:") for name in names["F1.b2"]), f"{names['F1.b2']}")

    def stands(what):
        for feature in (uid, *others):
            check(design.query({"query": "feature", "uid": feature})["status"] == "ok",
                  f"{what}: {feature}")
        for body, faces in names.items():
            check(design.faces(body) == faces, f"{what}: {body}: {design.faces(body)}")

    # The named chord drives the blade and the gauge.
    design.command({"cmd": "set_parameter", "name": "MiddleChord", "value": 38})
    stands("the chord")
    near(design.bodies()[f"{gauge}.b0"]["volume"], 3800, 1e-9, "the gauge")
    near(design.cut("F1.b1", 75)["area"], 38 ** 2 * abs(reference.area(
        reference.ring(reference.naca(0.04, 0.4, 0.12), 0.25))), AREA_SHARE, "the longer chord")

    # The diameter by its parameter: the shares move, the distances stay.
    design.command({"cmd": "set_parameter", "name": "Swept", "value": 330})
    stands("the diameter")
    radii = [station["radius"] for station in design.blade(uid)["stations"]]
    for found, wanted in zip(radii, (22, 30, 42, 82.5, 148.5)):
        within(found, wanted, 1e-9, "a station's radius")
    within(farthest(design.mesh("F1.b1", "wider.stl")), 330, 0.05, "the new diameter")
    design.command({"cmd": "set_parameter", "name": "Pitch", "value": 180})
    stands("the pitch")
    within(design.blade(uid, radii=[90])["sections"][0]["blade_angle_deg"],
           math.degrees(math.atan2(180, 2 * math.pi * 90)), 1e-6, "the new pitch")

    # Four blades and three again: the first ones and the hub are the same.
    design.edit(uid, count=4)
    design.good(boss)
    check("F1.b4" in design.bodies(), f"{design.bodies().keys()}")
    design.edit(uid, count=3)
    stands("the count")

    # A wind turbine and a propeller again (mitcad#8139): the same chords, the
    # sections as large, the names and the definition as they were.
    kept, named = design.good(uid), design.parameters()
    before = design.bodies()["F1.b1"]["volume"]
    design.edit(uid, used_as="wind_turbine")
    stands("a wind turbine")
    check(design.blade(uid)["wind_direction"] == [0, 0, -1], "where the wind blows to")
    near(design.bodies()["F1.b1"]["volume"], before, 2e-3, "the wind turbine's blade")
    near(design.cut("F1.b1", 82.5)["area"], 38 ** 2 * abs(reference.area(
        reference.ring(reference.naca(0.04, 0.4, 0.12), 0.25))), AREA_SHARE, "its named chord")
    check(design.parameters() == named, "the parameters of a wind turbine")
    design.edit(uid, used_as=None)
    stands("a propeller again")
    check(design.good(uid) == kept and design.parameters() == named, "the propeller again")
    near(design.bodies()["F1.b1"]["volume"], before, 1e-9, "the propeller's blade again")

    # Another profile and tip.
    before = design.bodies()["F1.b1"]["volume"]
    design.edit(uid, profile=NACA_0018)
    stands("the profile")
    check(design.bodies()["F1.b1"]["volume"] > 1.1 * before, "a thicker profile")
    design.edit(uid, tip={"type": "rounded", "length": "4 mm"})
    check(design.good(uid)["tip"]["type"] == "rounded", "the tip")
    for feature in others:
        design.good(feature)
    check("F1:blade1_tip" in design.faces("F1.b1"), "a rounded tip's face")
    design.edit(uid, tip={"type": "elliptical", "length": "12 mm"})
    stands("the tip")

    # A station put in keeps every other one, and changes no chord there.
    was = design.blade(uid, radii=[115])["sections"][0]["chord"]
    put = design.command({"cmd": "add_propeller_station", "uid": uid,
                          "station": {"radius": "115 mm", "name": "Outer"}})
    check(put["station"] == "s6" and put["index"] == 4, f"{put}")
    stands("a station more")
    within(design.blade(uid)["stations"][4]["chord"], was, 1e-4, "the new station's chord")
    design.command({"cmd": "edit_propeller_station", "uid": uid, "station": "s6",
                    "changes": {"section": {"chord": "30 mm"}}})
    design.command({"cmd": "set_parameter", "name": "MiddleChord", "value": 36})
    stands("both chords")
    near(design.bodies()[f"{gauge}.b0"]["volume"], 3600, 1e-9, "the gauge by the same name")
    edited = design.bodies()["F1.b1"]["volume"]
    design.command({"cmd": "remove_propeller_stations", "uid": uid, "stations": ["s6"]})
    stands("the station taken out")
    removed = design.bodies()["F1.b1"]["volume"]
    check(removed != edited and design.parameters()["MiddleChord"] == 36, "the named chord stays")

    # Undo, redo, saved and opened.
    design.command({"cmd": "undo"})
    near(design.bodies()["F1.b1"]["volume"], edited, 1e-9, "undone")
    design.command({"cmd": "redo"})
    near(design.bodies()["F1.b1"]["volume"], removed, 1e-9, "redone")
    session.tool("document_save", {"document": design.document, "path": "propeller.mitcad",
                                   "overwrite": True})
    opened = Design(session, session.tool("document_open", {"path": "propeller.mitcad"})["document"])
    check(opened.good(uid) == design.good(uid), "the definition opened")
    check(opened.parameters() == design.parameters(), "the parameters opened")
    for body, found in opened.bodies().items():
        near(found["volume"], design.bodies()[body]["volume"], 1e-9, f"{body} opened")
    opened.command({"cmd": "set_parameter", "name": "Swept", "value": 300})
    for feature in (uid, *others):
        opened.good(feature)

    whole = Design(session)
    whole.add(propeller())
    check_files(session, whole, "F1.b0")


# ---- validation ----

def validation(session):
    design = Design(session)

    def empty(what):
        check(not design.bodies() and not design.parameters(),
              f"{what} left {design.bodies()} {design.parameters()}")
        check(not design.query({"query": "timeline"})["features"], f"{what} left a feature")

    good = propeller()["stations"]
    for what, fields, words in [
            ("stations out of order", {"stations": [good[1], good[0], *good[2:]]}, "not in order"),
            ("stations in one place", {"stations": [good[0], *good]}, "same radius"),
            ("a bore as wide as the hub", {"bore_diameter": 40}, "bore is too large"),
            ("a hub of nothing", {"hub_diameter": 0}, "hub's diameter must be greater than zero"),
            ("a hub as large as the propeller", {"hub_diameter": 300}, "hub must be smaller"),
            ("a hub too short for the root", {"hub_length": 10}, "hub is too short"),
            ("a blend the hub has no room for", {"blend_radius": "30 mm"},
             "too short for the blend"),
            ("a station at the axis", {"stations": [circle(0, 14), *good[1:]]},
             "radius must be greater than zero"),
            ("a station outside", {"stations": [*good[:4], airfoil(151, 18)]}, "outside the propeller"),
            ("a chord of nothing", {"stations": [*good[:3], airfoil(75, 0), good[4]]},
             "chord must be greater than zero"),
            ("a profile without thickness", {"profile": {**NACA_4412, "thickness_ratio": 0}},
             "thickness"),
            ("half a blade", {"count": 2.5}, "whole number"),
            ("blades through each other", {"count": 9}, "run into each other"),
            ("a pitch and angles", {"stations": [*good[:3], airfoil(75, 34, blade_angle="20 deg"),
                                                 good[4]]}, "not both"),
            ("neither", {"pitch": None}, "blade angle at every station"),
            ("a tip longer than the blade", {"tip": {"type": "pointed", "length": 140}}, "tip")]:
        design.refused({"cmd": "add_feature", "def": propeller(**fields)}, words)
        empty(what)

    # A good one, broken by an edit and by a parameter.
    uid = design.add(propeller(diameter="Swept = 300 mm"))
    kept, volume = design.good(uid), design.bodies()["F1.b0"]["volume"]
    names = design.parameters()
    for fields, words in [({"count": 9}, "run into each other"), ({"bore_diameter": 60}, "bore"),
                          ({"stations": kept["stations"][:3]}, "last station must be an airfoil")]:
        design.refused({"cmd": "edit_feature", "uid": uid, "def": {**kept, **fields}}, words)
        check(design.good(uid) == kept and design.parameters() == names, f"{fields}: changed")
        near(design.bodies()["F1.b0"]["volume"], volume, 1e-12, f"{fields}: the solid")
    design.command({"cmd": "set_parameter", "name": "Swept", "value": 200})
    failed = design.query({"query": "feature", "uid": uid})
    check(failed["status"] == "error" and "outside the propeller" in json.dumps(failed), f"{failed}")
    check(not design.bodies(), f"a failed propeller shows {design.bodies()}")
    check(design.query({"query": "feature", "uid": uid})["def"] == kept, "the definition stays")
    design.command({"cmd": "set_parameter", "name": "Swept", "value": 300})
    design.good(uid)
    near(design.bodies()["F1.b0"]["volume"], volume, 1e-9, "mended")


# ---- study ----

def on_cylinder(blade, radius):
    """The reference blade's section where a cylinder of `radius` about the
    axis cuts it, laid flat, as the study reads a blade."""
    reach = radius - math.sqrt(radius ** 2 - (0.75 * blade.chord(radius)) ** 2)
    places = [radius - reach * i / 8 for i in range(9)]
    cuts = [blade.section(place) for place in places]
    points = []
    for along in zip(*cuts):
        def at(place, along=along):
            way = min(max((radius - place) / reach * 8, 0.0), 8 - 1e-9)
            i = int(way)
            a, b = along[i], along[i + 1]
            return [a[k] + (way - i) * (b[k] - a[k]) for k in (0, 1)]
        x, y = along[0]
        for _ in range(8):
            x, y = at(math.sqrt(radius ** 2 - x * x))
        points.append((radius * math.asin(x / radius), y))
    return reference.widest(points)


def study(session):
    """The reader's own tolerances: 3 % of the chord and 1 degree."""
    blade = reference.example()
    for fields, count, turns in [({}, 3, "clockwise"),
                                 ({"rotation": "counterclockwise", "count": 2, "output": "separate"},
                                  2, "counterclockwise")]:
        design = Design(session)
        uid = design.add(propeller(**fields))
        made = design.command({"cmd": "add_simulation_study", "kind": "propeller",
                               "bodies": list(design.bodies())})
        check(not made.get("error"), f"{made}")
        found = design.query({"query": "simulation_blade", "study": "Propeller1"})
        source = design.blade(uid)
        check(found["blades"] == source["blades"] == count, f"{found['blades']} blades")
        check(found["rotation"] == source["rotation"] == turns, f"{found['rotation']}")
        within(found["diameter"], source["diameter"], 0.2, "the diameter read")
        for read, wanted in zip(found["thrust_direction"], source["axis"]):
            within(read, wanted, 1e-3, "the way it pulls")
        read = [s for s in found["stations"] if 62 <= s["radius"] <= 72 or 80 <= s["radius"] <= 130]
        check(len(read) >= 8, f"{len(read)} stations read")
        for station in read:
            radius = station["radius"]
            chord, twist = on_cylinder(blade, radius)
            near(station["chord"], chord, 0.03, f"the chord read at {radius}")
            within(station["twist"], twist, 1.0, f"the twist read at {radius}")
            section = design.blade(uid, radii=[radius])["sections"][0]
            near(station["chord"], section["chord"], 0.05, f"the chord defined at {radius}")
            within(station["twist"], section["blade_angle_deg"], 2.0, f"the angle at {radius}")

    # What the user sets right stays theirs, and the study says so.
    design.command({"cmd": "edit_simulation_study", "name": "Propeller1",
                    "propeller": {"rotation_speed": 6000, "blade_start": 60}})
    corrected = design.query({"query": "simulation_blade", "study": "Propeller1"})
    check(corrected["blade_start"] >= 60 and corrected["stations"][0]["radius"] >= 60,
          f"the blades begin at {corrected['blade_start']}")
    design.command({"cmd": "edit_simulation_study", "name": "Propeller1",
                    "propeller": {"rotation_speed": 6000, "reverse": True}})
    reverse = design.query({"query": "simulation_blade", "study": "Propeller1"})
    check(reverse["thrust_direction"][2] < -0.999, f"{reverse['thrust_direction']}")
    check("rear edge ahead" in " ".join(reverse["notes"]), f"{reverse['notes']}")
    design.command({"cmd": "edit_simulation_study", "name": "Propeller1",
                    "propeller": {"rotation_speed": 6000}})
    check(design.query({"query": "simulation_check", "study": "Propeller1"})["ready"], "ready")
    design.command({"cmd": "solve_simulation_study", "name": "Propeller1"})
    solved = design.query({"query": "simulation_results", "study": "Propeller1"})
    check(solved["solved"] and solved["current"] and solved["thrust"] > 0, f"{solved}")
    design.edit("F1", pitch="120 mm")
    check(not design.query({"query": "simulation_results", "study": "Propeller1"})["current"],
          "another propeller's results are not current")


# ---- turbine ----

def wind_turbine(**fields):
    """A rotor of 900 mm for a tip speed ratio of about 6; None takes a field
    away."""
    definition = {
        "type": "propeller", "used_as": "wind_turbine", "plane": "xy", "diameter": "900 mm",
        "count": 3, "hub_diameter": "100 mm", "hub_length": "70 mm", "profile": NACA_4412,
        "stations": [airfoil(90, 70, blade_angle="24 deg"), airfoil(200, 64, blade_angle="9.5 deg"),
                     airfoil(320, 48, blade_angle="4.5 deg"), airfoil(430, 32, blade_angle="2 deg")],
        "tip": {"type": "elliptical", "length": "12 mm"}, "operation": "new_body"}
    definition.update(fields)
    return {key: value for key, value in definition.items() if value is not None}


def turbine(session):
    """A wind turbine of Propeller in a Wind Turbine study (mitcad#8139): read
    back with the reader's own tolerances, solved, against the propeller of the
    same chords, and what is refused."""
    study, point = "WindTurbine1", {"wind_speed": 8, "rotation_speed": 900}

    def solved(design, **fields):
        design.command({"cmd": "edit_simulation_study", "name": study,
                        "wind_turbine": {**point, **fields}})
        design.command({"cmd": "solve_simulation_study", "name": study})
        found = design.query({"query": "simulation_results", "study": study})
        check(found["solved"] and found["current"], f"{found}")
        return found

    # Of curved plates, as thick all along, whose square rear edge must not be
    # taken for the front one (W-559), and of airfoils.
    plates = [{**station, "section": {"type": "plate", "chord": station["section"]["chord"],
                                      "thickness": 2, "camber_ratio": 0.04}}
              for station in wind_turbine()["stations"]]
    for turns, fields in [("counterclockwise", {"stations": plates, "tip": {"type": "flat"}}),
                          ("clockwise", {"stations": plates, "tip": {"type": "flat"}}),
                          ("counterclockwise", {}), ("clockwise", {})]:
        design = Design(session)
        uid = design.add(wind_turbine(rotation=turns, **fields))
        name = design.command({"cmd": "add_simulation_study", "kind": "wind_turbine",
                               "bodies": list(design.bodies())})["name"]
        check(name == study, name)
        source = design.blade(uid)
        found = design.query({"query": "simulation_blade", "study": study})
        check(found["blades"] == source["blades"] == 3, f"{found['blades']} blades")
        check(found["rotation"] == source["rotation"] == turns, f"{found['rotation']}")
        within(found["diameter"], 900, 0.5, "the diameter read")
        check(source["wind_direction"] == [0, 0, -1], f"{source['wind_direction']}")
        for read, wanted in zip(found["wind_direction"], source["wind_direction"]):
            within(read, wanted, 1e-3, "where the wind blows to")
        read = [s for s in found["stations"] if 120 <= s["radius"] <= 420]
        check(len(read) >= 8, f"{len(read)} stations read")
        for station in read:
            section = design.blade(uid, radii=[station["radius"]])["sections"][0]
            near(station["chord"], section["chord"], 0.05, f"the chord at {station['radius']}")
            within(station["twist"], section["blade_angle_deg"], 2.0, f"twist at {station['radius']}")
            check(0.03 < station["camber"] < 0.05, f"camber {station['camber']}")
        check("wrong way" not in " ".join(found["notes"]), f"{found['notes']}")
        check(("The round one is taken" in " ".join(found["notes"])) == bool(fields),
              f"{found['notes']}")

    # What is not set yet, and what the method does not hold for.
    design.refused({"cmd": "solve_simulation_study", "name": study}, "there is no wind")
    design.command({"cmd": "edit_simulation_study", "name": study,
                    "wind_turbine": {**point, "rotation_speed": 9000}})
    design.refused({"cmd": "solve_simulation_study", "name": study}, "times the speed of sound")

    result = solved(design)
    curve, best = result["over_tip_speed_ratio"], result["best"]
    check(0 < result["power"] <= best["power"] and best["power_coefficient"] < 16 / 27, f"{best}")
    check(best in curve and all(row["power_coefficient"] <= best["power_coefficient"] for row in curve),
          "the best rotation speed is the top of its curve")
    check(4 < best["tip_speed_ratio"] < 8, f"{best}")
    check(result["starting_torque"] > 0, f"{result['starting_torque']}")
    near(solved(design, rotation_speed=best["rotation_speed"])["power"], best["power"], 1e-6,
         "the power at the best rotation speed")
    for key in ("over_wind", "over_wind_at_best"):
        winds = [row["wind_speed"] for row in result[key]]
        check(len(winds) > 10 and winds == sorted(winds) and 8 in winds, f"{key}: {winds}")
    field = design.query({"query": "simulation_field", "study": study})
    check(field["quantity"] == "power_per_length" and field["max"] > 0, f"{field['quantity']}")
    design.command({"cmd": "keep_simulation_result", "name": study, "result": "Turbine"})

    # The other side asked for, which leaves the study as it is.
    asked = design.query({"query": "simulation_blade", "study": study,
                          "wind_turbine": {"wind_from_other_side": True}})
    check(asked["wind_direction"][2] > 0.999 and "wrong way" in " ".join(asked["notes"]), f"{asked['notes']}")
    kept = design.query({"query": "simulation_blade", "study": study})
    check(kept["wind_direction"][2] < -0.999, f"{kept['wind_direction']}")

    # The wind from the other side, and the propeller of the same chords.
    turned = solved(design, wind_from_other_side=True)
    check(turned["wind_direction"][2] > 0.999 and turned["rotation"] == "counterclockwise",
          f"{turned['wind_direction']}, {turned['rotation']}")
    check((turned["best"] or {"power": 0})["power"] < 0.5 * best["power"], f"{turned['best']}")
    # It gives less from either side, more from the one found, and bulges
    # toward the wind that blows down.
    design.edit(uid, used_as=None)
    check(not design.query({"query": "simulation_results", "study": study})["current"],
          "another rotor's results are not current")
    given, other = solved(design), solved(design, wind_from_other_side=True)
    most, less = (rotor["best"]["power"] if rotor["best"] else 0 for rotor in (given, other))
    check(less <= most < 0.95 * best["power"] and most > 0, f"{less}, {most}, {best['power']}")
    check(given["wind_direction"][2] * other["wind_direction"][2] < -0.999,
          f"{given['wind_direction']}, {other['wind_direction']}")
    for rotor in (given, other):
        check(("cambered the wrong way" in " ".join(rotor["notes"])) == (rotor["wind_direction"][2] < 0),
              f"{rotor['wind_direction']}: {rotor['notes']}")

    # No rotor, and a ring round the tips.
    ringed = Design(session)
    ringed.command({"cmd": "add_simulation_study", "kind": "wind_turbine", "wind_turbine": point,
                    "bodies": [f"{ringed.add(wind_turbine())}.b0"]})
    round_tips = ringed.add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 920,
                             "height": 40, "symmetric": True, "operation": "new_body"})
    ringed.add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 880, "height": 50,
                "symmetric": True, "operation": "cut", "participants": [f"{round_tips}.b0"]})
    ringed.command({"cmd": "edit_simulation_study", "name": study,
                    "bodies": ["F1.b0", f"{round_tips}.b0"]})
    ringed.refused({"cmd": "solve_simulation_study", "name": study},
                   "a ring closes the blades' tips: only open wind turbines are calculated")
    ringed.command({"cmd": "edit_simulation_study", "name": study, "bodies": [f"{round_tips}.b0"]})
    ringed.refused({"cmd": "solve_simulation_study", "name": study}, "the axis was not found")


# ---- mcp ----

def examples(text):
    """The propeller definitions and commands in a page's JSON blocks."""
    decoder = json.JSONDecoder()
    found = []
    for block in text.split("```json")[1:]:
        rest = block.split("```")[0].strip()
        while rest:
            value, end = decoder.raw_decode(rest)
            found.append(value)
            rest = rest[end:].lstrip(" \n→")
    return found


def agent(session):
    listed = session.tool("model_reference", {})
    for name in ("add_propeller_station", "edit_propeller_station", "remove_propeller_stations"):
        check(name in listed["commands"], f"{name} is not listed")
    check("propeller_blade" in listed["queries"], "propeller_blade is not listed")
    check("propeller" in listed["features"], "the feature is not listed")
    page = session.tool("model_reference", {"section": "Propeller: a hub and equal blades",
                                            "extended": True})["text"]
    shown = examples(page)
    definitions = [value for value in shown if value.get("type") == "propeller"]
    commands = [value for value in shown if "cmd" in value]
    queries = [value for value in shown if "query" in value]
    check(len(definitions) >= 2 and len(commands) >= 3 and queries,
          f"the page has {len(definitions)} definitions, {len(commands)} commands")
    feature = session.tool("model_reference", {"feature": "propeller"})
    check("stations" in json.dumps(feature), f"{feature}")

    # The page's examples as they stand.
    for definition in definitions[1:]:
        Design(session).add(definition)
    design = Design(session)
    uid = design.add(definitions[0])
    check(uid == "F1", uid)
    for command in commands:
        design.command(command)
        design.good(uid)
    for query in queries:
        answer = design.query(query)
        check(answer["blades"] == definitions[0]["count"] and answer["status"] == "ok", f"{answer}")

    # Later edits by hand: a station by another's likeness, the hand, a
    # profile of its own, and taking it back.
    before = design.good(uid)
    ids = [station["id"] for station in before["stations"]]
    made = design.command({"cmd": "add_propeller_station", "uid": uid, "like": ids[-1],
                           "station": {"radius_ratio": "80 %", "name": "Copy"}})
    design.command({"cmd": "edit_propeller_station", "uid": uid, "station": made["station"],
                    "changes": {"section": {"profile": NACA_0018}}})
    design.edit(uid, rotation="counterclockwise")
    report = design.blade(uid)
    check(report["rotation"] == "counterclockwise" and report["axis"] == [0, 0, 1], f"{report}")
    check([s["id"] for s in report["stations"]].count(made["station"]) == 1, f"{report['stations']}")
    design.refused({"cmd": "edit_propeller_station", "uid": uid, "station": "s99",
                    "changes": {"name": "None"}}, "no such station")
    design.refused({"cmd": "remove_propeller_stations", "uid": uid, "stations": ids + [
        made["station"]]}, "two stations or more")
    for _ in range(3):
        design.command({"cmd": "undo"})
    check(design.good(uid) == before, "three edits taken back")


CASES = {"generator": generator, "blade": blade_case, "bodies": check_bodies,
         "blend": blend_case, "tips": check_tips, "join": join_case, "recompute": recompute,
         "validation": validation, "study": study, "turbine": turbine, "mcp": agent}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", required=True, choices=sorted(CASES))
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    # The kernel's trace, and its operands as files, to find a wrong join by;
    # of a blend its contours.
    traced = {"join": {"MITCAD_BOOLEAN_TRACE": "1", "MITCAD_BOOLEAN_DUMP": work},
              "blend": {"MITCAD_DRESSUP_TRACE": "contours"}}.get(args.case, {})
    session = Session(args.cli, work, **traced)
    CASES[args.case](session)
    session.close()
    print(f"propeller {args.case}: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

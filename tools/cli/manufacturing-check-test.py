# SPDX-License-Identifier: MIT
"""Manufacturing Check (mitcad#7292) with the real kernel, a method a run:

- a part with every fault of the method once: exactly those faults, each with
  its measured value within 0.01 mm or 0.1 degrees of the drawing's and its
  place where the drawing has it;
- the same part without them: nothing found;
- `--holes`: a part with 200 holes, every one with the same fault, so that
  every one is measured, described and placed.

The parts are drawn here from boxes, cylinders and sheet features; every
number expected is worked out from their sizes. The printed part's answers
are design_review's too: the same rules fail on the same bodies.

  python3 manufacturing-check-test.py --cli <mitcad-cli> --work <folder>
      --method sheet|milling|printing|molding [--holes]
"""

import argparse
import json
import math
import os
import queue
import subprocess
import sys
import threading
import time

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
PROTOCOL = "2025-06-18"
RECTANGLE = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
LENGTH = 0.01  # mm
ANGLE = 0.1  # degrees
COLUMNS, ROWS = 20, 10


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        # Without the user's tool libraries: the check's own cutter.
        environment = {k: v for k, v in os.environ.items() if k != "MITCAD_CAM_LIBRARY_DIR"}
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace], env=environment,
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "manufacturing-check-test",
                                                   "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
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
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out: {json.dumps(params)[:300]}")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)[:600]}: {json.dumps(content)[:1500]}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """One document of the session, all of it the design's own component."""

    def __init__(self, session):
        self.session = session
        self.document = session.tool("document_create", {})["document"]

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def add(self, definition):
        """A feature, made without an error; its uid."""
        uid = self.command({"cmd": "add_feature", "def": definition})["uid"]
        entry = next(f for f in self.query({"query": "timeline"})["features"] if f["uid"] == uid)
        check(entry.get("status", "ok") in ("ok", "warning"),
              f"{definition['type']} failed: {json.dumps(entry)[:800]}")
        return uid

    def box(self, corner, size, operation="cut"):
        return self.add({"type": "box", "plane": plane(corner), "corner": [0, 0], "length": size[0],
                         "width": size[1], "height": size[2], "operation": operation})

    def cylinder(self, center, diameter, height, operation="cut", axis=(0, 0, 1)):
        return self.add({"type": "cylinder", "plane": plane(center, axis), "center": [0, 0],
                         "diameter": diameter, "height": height, "operation": operation})

    def tapered(self, corner, size, operation, degrees=2.0):
        """A block whose walls lean in going up from z = corner[2]."""
        sketch = self.command({"cmd": "sketch.create"})["uid"]
        self.command({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner[:2],
                      "width": size[0], "height": size[1]})
        return self.add({"type": "extrude", "profiles": [{"sketch": sketch, "region": RECTANGLE}],
                         "start": {"type": "offset", "offset": corner[2]},
                         "extent": {"type": "distance", "distance": size[2],
                                    "taper": -math.radians(degrees)},
                         "operation": operation})

    def holes(self, feature, spacing):
        """The feature `COLUMNS` times along x and `ROWS` times along y."""
        return self.add({
            "type": "rectangular_pattern",
            "objects": {"type": "features", "features": [feature]},
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": COLUMNS,
                           "distance": spacing},
            "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": ROWS,
                           "distance": spacing},
            "distance_type": "spacing", "compute": "identical"})

    def checked(self, bodies, method=None, limits=None):
        """The one component of a check of these bodies."""
        request = {"query": "manufacturing_check", "bodies": bodies}
        if method:
            request["method"] = method
        if limits:
            request["limits"] = limits
        start = time.monotonic()
        answer = self.query(request)
        # For the log: of the test's time the check's own.
        print(f"  checked {len(bodies)} body or bodies in {time.monotonic() - start:.2f} s", flush=True)
        check("components" in answer and len(answer["components"]) == 1,
              f"not one component: {json.dumps(answer)[:1500]}")
        component = answer["components"][0]
        check(component["status"] in ("no_problems", "findings"),
              f"the check was not made: {json.dumps(component)[:1500]}")
        check((answer["problems"], answer["warnings"])
              == (component["problems"], component["warnings"]), "the sums are not the component's")
        return component


def plane(origin, normal=(0, 0, 1)):
    across = [0, 1, 0] if abs(normal[1]) < 0.5 else [1, 0, 0]
    return {"origin": list(origin), "normal": list(normal), "x_axis": across if normal[2] == 0 else [1, 0, 0]}


def limit(component, key):
    found = [entry for entry in component["limits"] if entry["key"] == key]
    check(len(found) == 1, f"no limit {key}: {component['limits']}")
    return found[0]


def told(finding):
    return json.dumps({k: finding.get(k) for k in
                       ("kind", "level", "message", "measured", "needed", "min", "max", "places")})[:700]


def compare(component, expected, what):
    """The findings are the expected ones: `(kind, level, measured, needed,
    near)`; None where the drawing says nothing. `near`: a point in the
    finding's box, None for a coordinate not looked at."""
    left = list(component["findings"])
    listing = "\n".join(told(f) for f in left)
    for kind, level, measured, needed, near in expected:
        found = next((f for f in left if f["kind"] == kind), None)
        check(found is not None, f"{what}: no {kind} found; there are:\n{listing}")
        left.remove(found)
        check(found["level"] == level, f"{what}: {kind} is a {found['level']}, not a {level}")
        for key, value in (("measured", measured), ("needed", needed)):
            if value is None:
                continue
            within = {"angle": ANGLE, "area": max(1.0, abs(value)) * 0.02}.get(found["measure"], LENGTH)
            check(found[key] is not None and abs(found[key] - value) <= within,
                  f"{what}: {kind} {key} {found[key]}, not {value}: {told(found)}")
        check(found["message"] and (found["advice"] or level == "info"),
              f"{what}: {kind} says nothing: {told(found)}")
        if near is None:
            continue
        check(any(p["kind"] == "face" for p in found["places"]), f"{what}: {kind} names no face: {told(found)}")
        check("min" in found, f"{what}: {kind} has no place: {told(found)}")
        for axis, value in enumerate(near):
            check(value is None or found["min"][axis] - 0.6 <= value <= found["max"][axis] + 0.6,
                  f"{what}: {kind} is not at {near}: {told(found)}")
    check(not left, f"{what}: {len(left)} findings more:\n" + "\n".join(told(f) for f in left))


def sound(component, what, info=()):
    """Nothing is wrong; `info` are the kinds of facts told."""
    check(component["status"] == "no_problems" and component["problems"] == 0 and component["warnings"] == 0,
          f"{what}: " + "\n".join(told(f) for f in component["findings"]))
    check([f["kind"] for f in component["findings"]] == list(info), f"{what}: {component['findings']}")


def every_hole(component, kind, measured, needed, faces=1):
    """The same finding at each of the holes and nothing else."""
    findings = [f for f in component["findings"] if f["level"] != "info"]
    kinds = sorted({f["kind"] for f in findings})
    check(kinds == [kind], f"found {kinds}, not only {kind}")
    check(len(findings) == COLUMNS * ROWS, f"{len(findings)} of {COLUMNS * ROWS} holes")
    for f in findings:
        check(abs(f["measured"] - measured) <= LENGTH and abs(f["needed"] - needed) <= LENGTH, told(f))
        check(len(f["places"]) >= faces, told(f))
    places = {tuple(round((f["min"][a] + f["max"][a]) / 2, 1) for a in range(2)) for f in findings}
    check(len(places) == COLUMNS * ROWS, f"the holes are said to be at {len(places)} places")


# Sheet metal: thickness 2, inside radius 3, K 0.3.
T, R, K = 2.0, 3.0, 0.3
PANEL = {"feature": "F3", "slot": 0}
# The side of the upper arm leans away from the flange in the L's corner: a
# bend end that touched it over a face would be no sheet body.
CORNERS = [(0, 0), (120, 0), (120, 60), (80, 60), (70, 100), (0, 100)]
# The region of six lines drawn one after another, each with its two points
# (curves c1, c4, ... c16).
L_REGION = "r{c1[c16,c4],c4[c1,c7],c7[c4,c10],c10[c7,c13],c13[c10,c16],c16[c13,c1]}"


def rules(design, manufacturing=None, **more):
    definition = {"type": "sheet_rules", "thickness": T, "bend_radius": R,
                  "allowance": {"type": "k_factor", "k": K}, "reference_side": "front",
                  "bend_relief": {"type": "rectangular", "width": 4, "depth": 2},
                  "corner_relief": {"type": "round", "width": 2, "depth": 3}, **more}
    if manufacturing:
        definition["manufacturing"] = manufacturing
    return design.add(definition)


def flange(design, body, panel, curve, length, **more):
    return design.add({"type": "sheet_flange", "body": body,
                       "boundary": {"panel": panel, "curve": curve}, "angle": math.pi / 2,
                       "length": {"mode": "tangent", "value": length}, **{"position": "edge", **more}})


def bracket(session, faulty):
    """An L of 120 x 100 with a flange on each of four edges: the bottom's
    is long, the one in the L's inside corner ends where the sheet goes on
    beside it (set in from the corner it has its reliefs), the top's
    is short, the left one's radius is tight; and holes by a bend, an edge,
    another hole, and too small ones."""
    design = Design(session)
    largest = 130 if faulty else 150
    rules(design, {"largest_blank": {"width": largest, "length": largest}, "longest_bend": 100})
    design.command({"cmd": "sketch.create"})
    for i, start in enumerate(CORNERS):
        design.command({"cmd": "sketch.add_line", "sketch": "F2", "start": list(start),
                        "end": list(CORNERS[(i + 1) % len(CORNERS)])})
    body = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [{"sketch": "F2", "region": L_REGION}]}) + ".b0"

    def edge(segment):
        return {"type": "sketch", "sketch": "F2", "segment": segment}

    def offsets(each):
        return {"offsets": {"start": each, "end": each}}

    flange(design, body, PANEL, edge("c1[c16,c4]"), 15, **({} if faulty else offsets(10)))
    flange(design, body, PANEL, edge("c7[c4,c10]"), 15, **({} if faulty else offsets(10)))
    flange(design, body, PANEL, edge("c13[c10,c16]"), 2 if faulty else 10, **offsets(10))
    flange(design, body, PANEL, edge("c16[c13,c1]"), 10, **offsets(20),
           **({"radius": 2} if faulty else {}))

    def hole(x, y, diameter):
        design.cylinder([x, y, -1], diameter, 4)

    hole(60, 5.5 if faulty else 12, 6)  # 2.5 mm from the bend at y = 0
    hole(115.5 if faulty else 110, 30, 6)  # 1.5 mm from the edge at x = 120
    hole(40, 50, 6)
    hole(47.2 if faulty else 60, 50, 6)  # 1.2 mm between them
    hole(20, 50, 1.5 if faulty else 4)
    design.box([60, 70, -1], [12, 1.2 if faulty else 3, 4])
    return design, body


def sheet(session):
    design, body = bracket(session, True)
    component = design.checked([body])
    check(component["method"] == "Sheet Metal" and component["method_from"] == "automatic",
          f"a sheet part is {component['method']} ({component['method_from']})")
    for key, value, source in (("hole_to_bend", 4, "default"), ("hole_to_edge", 3, "default"),
                               ("longest_bend", 100, "sheet_rules"), ("bend_radius", R, "sheet_rules")):
        entry = limit(component, key)
        check(entry["value"] == value and entry["source"] == source, f"{key}: {entry}")
    setback = R  # of a bend of 90 degrees
    across = 120 + 10 + math.pi / 2 * (2 + K * T)  # the left flange has a radius of 2
    compare(component, [
        ("hole_to_bend", "problem", 2.5, 4, (60, 5.5, None)),
        ("hole_to_edge", "problem", 1.5, 3, (115.5, 30, None)),
        ("web", "problem", 1.2, 2, (43.6, 50, None)),
        ("small_hole", "problem", 1.5, 2, (20, 50, None)),
        ("narrow_slot", "problem", 1.2, 2, (66, 70.6, None)),
        ("blank", "problem", across, 130, None),
        ("long_bend", "problem", 120, 100, (60, -2, None)),
        ("bend_radius", "warning", 2, R, (-2, 50, None)),
        ("short_flange", "problem", 2 + setback, 2.5 * T + setback, (40, 102, None)),
        ("no_relief", "problem", None, None, (80, 60, None)),
    ], "the faulty bracket")

    design, body = bracket(session, False)
    sound(design.checked([body]), "the sound bracket")
    laser_cut(session)
    channel(session)
    # What is no sheet has no flat pattern.
    design = Design(session)
    body = design.box([0, 0, 0], [30, 20, 10], "new_body") + ".b0"
    compare(design.checked([body], "Sheet Metal"),
            [("no_flat_pattern", "problem", None, None, None)], "a block as a sheet")


def laser_cut(session):
    """A laser cut sheet is not bent in a press: the blank's checks alone."""
    design = Design(session)
    rules(design, process="laser_sheet")
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 60, "height": 40})
    body = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [{"sketch": "F2", "region": RECTANGLE}]}) + ".b0"
    design.cylinder([4.5, 20, -1], 6, 4)
    component = design.checked([body])
    bending = {"hole_to_bend", "bend_radius", "longest_bend", "flange_ratio"}
    check(not bending & {entry["key"] for entry in component["limits"]},
          f"a laser cut sheet has limits of bending: {component['limits']}")
    compare(component, [("hole_to_edge", "problem", 1.5, 3, (4.5, 20, None))], "the laser cut sheet")


def channel(session):
    """A channel whose lips cross over each other: made lip, wall, lip,
    wall the last wall brings its lip down through the higher one; with the
    lower lip's wall first it is clear."""
    design = Design(session)
    rules(design)
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-60, 100],
                    "width": 65, "height": 20})
    body = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [{"sketch": "F2", "region": RECTANGLE}]}) + ".b0"
    made = []
    for segment, wall, lip in (("c2[c1,c3]", 40, 45), ("c4[c3,c1]", 25, 35)):
        side = flange(design, body, PANEL, {"type": "sketch", "sketch": "F2", "segment": segment}, wall,
                      position="inside")
        end = flange(design, body, {"feature": side, "slot": 0},
                     {"type": "generated", "feature": side, "slot": 51}, lip, position="inside")
        made.append((side, end))
    (high, high_lip), (low, low_lip) = made

    def order(features):
        design.command({"cmd": "set_bend_order", "body": body,
                        "bends": [{"feature": f, "slot": 0} for f in features]})
        return design.checked([body])

    compare(order([high_lip, high, low_lip, low]),
            [("bend_collision", "problem", None, None, (-25, 110, None))], "the channel's lips met")
    sound(order([low_lip, low, high_lip, high]), "the channel in the other order")


def sheet_holes(session):
    design = Design(session)
    rules(design)
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0],
                    "width": COLUMNS * 10, "height": ROWS * 10})
    body = design.add({"type": "sheet_face", "rules": "F1",
                       "profiles": [{"sketch": "F2", "region": RECTANGLE}]}) + ".b0"
    flange(design, body, PANEL, {"type": "sketch", "sketch": "F2", "segment": "c1[c4,c2]"}, 15)
    design.holes(design.cylinder([5, 5, -1], 1.5, 4), 10)
    every_hole(design.checked([body]), "small_hole", 1.5, 2)


def block(session, faulty):
    """A block of 100 x 60 x 40 with two round pockets, holes from above and
    the sides and a wall on top."""
    design = Design(session)
    body = design.box([0, 0, 0], [100, 60, 40], "new_body") + ".b0"
    # A round pocket with a bay: its one corner is sharp, or the bay round.
    design.cylinder([20, 20, 30], 20, 11)
    if faulty:
        design.box([20, 20, 30], [9, 9, 11])
    else:
        design.cylinder([27, 27, 30], 8, 11)
    # Another whose bay is a small round.
    design.cylinder([55, 20, 30], 20, 11)
    design.cylinder([55, 30, 30], 2 if faulty else 4, 11)
    design.cylinder([80, 15, -1], 3 if faulty else 5, 42)
    design.cylinder([80, 45, 35], 2 if faulty else 4, 6)
    design.cylinder([100, 30, 15], 6, 5, axis=(-1, 0, 0))
    if faulty:
        design.cylinder([0, 30, 15], 6, 5, axis=(1, 0, 0))
        design.cylinder([30, 60, 15], 6, 5, axis=(0, -1, 0))
        design.box([45, 25, 8], [10, 10, 10])  # a hollow with no way in
    design.box([20, 45, 40], [20, 0.5 if faulty else 3, 5], "join")
    return design, body


def milling(session):
    design, body = block(session, True)
    component = design.checked([body], "Milling")
    for key, value in (("smallest_cutter", 3), ("depth_to_diameter", 4), ("setups", 3)):
        entry = limit(component, key)
        check(entry["value"] == value and entry["source"] == "default", f"{key}: {entry}")
    compare(component, [
        ("unreachable", "problem", 600, None, (50, 30, 13)),
        ("setups", "warning", 4, 3, None),
        ("sharp_corner", "problem", 0, 1.5, (29, 29, 35)),
        ("tight_corner", "problem", 1, 1.5, (55, 31, 35)),
        ("deep_hole", "warning", 40, 30, (80, 15, 20)),
        ("narrow_flat_hole", "problem", 2, 3, (80, 45, 37)),
        ("thin_wall", "warning", 0.5, limit(component, "milled_wall")["value"], (30, 45.2, 42)),
    ], "the faulty block")

    design, body = block(session, False)
    component = design.checked([body], "Milling")
    sound(component, "the sound block", ["setups"])
    check(component["findings"][0]["measured"] <= 3, told(component["findings"][0]))
    # A larger cutter of the user's own asks for larger corners.
    kinds = [f["kind"] for f in design.checked([body], "Milling", {"smallest_cutter": 5})["findings"]]
    check(sorted(kinds) == ["narrow_flat_hole", "setups", "tight_corner"], f"with a cutter of 5 mm: {kinds}")
    in_a_setup(session)


def in_a_setup(session):
    """A body in a CNC setup: that setup's side and machine alone."""
    design = Design(session)
    body = design.box([0, 0, 0], [100, 60, 40], "new_body") + ".b0"
    design.command({"cmd": "cam_machine_put", "machine": {"id": "router", "machine": {
        "name": "Bench router", "controller": "grbl",
        "travel": {"min": [0, 0, -120], "max": [80, 400, 0]},
        "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                    "nose_diameter": 50, "nose_length": 80},
        "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}}}})
    design.command({"cmd": "cam_setup_add", "setup": {"machine": "router"}})
    component = design.checked([body])
    check(component["method"] == "Milling" and component["method_from"] == "automatic",
          f"a body in a setup is {component['method']} ({component['method_from']})")
    compare(component, [("machine_travel", "problem", 100, 80, None)], "the block on a small router")
    # A hole in its side: the setup from above does not reach it.
    design.cylinder([50, 60, 20], 6, 10, axis=(0, -1, 0))
    compare(design.checked([body]), [
        ("machine_travel", "problem", 100, 80, None),
        ("unreachable", "problem", math.pi * 6 * 10 + math.pi * 9, None, (50, 55, 20)),
    ], "the block with a hole in its side")


def milling_holes(session):
    design = Design(session)
    body = design.box([0, 0, 0], [COLUMNS * 10, ROWS * 10, 36], "new_body") + ".b0"
    design.holes(design.cylinder([5, 5, -1], 3, 38), 10)
    every_hole(design.checked([body], "Milling"), "deep_hole", 36, 30)


def tower(session, faulty):
    """A column of 10 x 10 with a shelf, a wall on top, a hole and a slot
    in its top, and a block beside it, on a small printer."""
    design = Design(session)
    height = 90 if faulty else 60
    body = design.box([-5, -5, 0], [10, 10, height], "new_body") + ".b0"
    if faulty:
        design.box([5, -5, 80], [10, 10, 5], "join")
    design.box([-4, -4, height], [8, 0.5 if faulty else 1.2, 5], "join")
    design.cylinder([-2.5, -1, height - 5], 0.5 if faulty else 2, 6)
    design.box([-3.5, 2, height - 5], [7, 0.4 if faulty else 1.2, 6])
    beside = design.box([-15.1 if faulty else -16, -5, 0], [10, 10, 10], "new_body") + ".b0"
    design.command({"cmd": "create_print_profile", "kind": "printer", "id": "bench", "name": "Bench printer",
                    "values": {"nozzle_diameter": 0.4, "max_print_height": 80,
                               "bed_shape": [[0, 0], [50, 0], [50, 50], [0, 50]]},
                    "choose": True})
    return design, body, beside


# The rules of design_review that are also the check's.
REVIEWED = {"overhang": "overhang", "thin-wall": "thin_wall",
            "outside-build-volume": "build_volume", "min-gap": "narrow_gap"}


def reviewed(design, component, what):
    """What design_review says of the bodies is what the check says."""
    review = design.query({"query": "design_review", "checks": list(REVIEWED), "print": True})
    check(not review["errors"], f"{what}: {review['errors']}")
    theirs = sorted({(REVIEWED[f["rule"]], f["target"]) for f in review["findings"]})
    ours = sorted({(f["kind"], f["body"]) for f in component["findings"] if f["kind"] in REVIEWED.values()})
    # A pair of bodies is told on one of them by each.
    gaps = {kind for kind, _ in theirs if kind == "narrow_gap"} == {kind for kind, _ in ours if kind == "narrow_gap"}
    rest = [t for t in theirs if t[0] != "narrow_gap"] == [o for o in ours if o[0] != "narrow_gap"]
    check(gaps and rest, f"{what}: design_review says {theirs}, the check {ours}")
    return review["findings"]


def printing(session):
    design, body, beside = tower(session, True)
    component = design.checked([body, beside], "3D Printing")
    nozzle = limit(component, "nozzle")
    check(nozzle["value"] == 0.4 and nozzle["source"] == "printer" and nozzle["from"] == "Bench printer",
          f"the nozzle: {nozzle}")
    compare(component, [
        ("overhang", "warning", 100, None, (10, 0, 80)),
        ("thin_wall", "problem", 0.5, 0.8, (0, -3.8, 92)),
        ("small_hole", "problem", 0.5, 0.8, (-2.5, -1, 87)),
        ("narrow_slot", "problem", 0.4, 0.8, (0, 2.2, 87)),
        ("build_volume", "problem", None, None, None),
        ("small_contact", "warning", 95, 80, (0, 0, 0)),
        ("narrow_gap", "problem", 0.1, limit(component, "printed_gap")["value"], None),
    ], "the faulty tower")
    # The same numbers as the print queries that design_review asks.
    said = reviewed(design, component, "the faulty tower")
    overhang = design.query({"query": "print_overhangs", "bodies": [body]})["overhang_area"]
    found = next(f for f in component["findings"] if f["kind"] == "overhang")
    check(abs(found["measured"] - overhang) <= 1e-3, f"the overhang is {found['measured']} and {overhang}")
    check(any(f["rule"] == "min-gap" and "0.10 mm" in f["message"] for f in said), f"{said}")

    design, body, beside = tower(session, False)
    component = design.checked([body, beside], "3D Printing")
    sound(component, "the sound tower")
    check(reviewed(design, component, "the sound tower") == [], "design_review finds something")


def printing_holes(session):
    design = Design(session)
    body = design.box([0, 0, 0], [COLUMNS * 5, ROWS * 5, 4], "new_body") + ".b0"
    design.holes(design.cylinder([2.5, 2.5, -1], 0.6, 6), 5)
    every_hole(design.checked([body], "3D Printing"), "small_hole", 0.6, 0.8)


def cover(session, faulty):
    """A plate of 60 x 40 x 2 with bosses, whose walls all lean 2 degrees,
    and a recess below."""
    design = Design(session)
    body = design.tapered([0, 0, 0], [60, 40, 2], "new_body") + ".b0"
    design.tapered([10, 10, 2], [10, 10, 1.5 if faulty else 0.9], "join")  # 3.5 mm in all
    design.tapered([30, 22, 2], [12, 12, 3 if faulty else 0.9], "join")  # 5 mm
    design.tapered([44, 6, 0], [8, 8, 1.5 if faulty else 0.8], "cut")  # 0.5 mm left
    if faulty:
        design.cylinder([10, 32, 2], 6, 0.9, "join")  # straight
        design.cylinder([45, 28, 3.5], 1, 6, axis=(-1, 0, 0))  # into the high boss's side
    else:
        design.tapered([7, 29, 2], [6, 6, 0.9], "join")
    return design, body


def molding(session):
    design, body = cover(session, True)
    component = design.checked([body], "Injection Molding")
    pull = component["pull"]
    check(pull["from"] == "automatic" and abs(abs(pull["direction"][2]) - 1) < 1e-9, f"the pull: {pull}")
    check(any("fewest undercuts" in note for note in component["notes"]), f"{component['notes']}")
    # From the boss's leaning side, at mid height 1.5 tan 2 degrees in.
    deep = 42 - 1.5 * math.tan(math.radians(2)) - 39
    compare(component, [
        ("undercut", "problem", math.pi * deep + math.pi / 4, None, (40.5, 28, 3.5)),
        ("low_draft", "warning", 0, 1, (10, 32, 2.5)),
        ("thin_wall", "problem", 0.5, 0.8, (48, 10, 1.8)),
        ("thick_wall", "warning", 5, 4, (36, 28, 5)),
        ("sink_mark", "warning", 3.5, 3, (15, 15, 3.5)),
    ], "the faulty cover")
    # Pulled along x, its sides are the undercuts: the pull is the user's.
    answer = design.query({"query": "manufacturing_check", "bodies": [body], "method": "Injection Molding",
                           "pull": "x"})["components"][0]
    check(answer["pull"]["from"] == "given" and abs(answer["pull"]["direction"][0]) > 0.999
          and not answer["notes"], f"pulled along x: {answer['pull']}, {answer['notes']}")

    design, body = cover(session, False)
    sound(design.checked([body], "Injection Molding"), "the sound cover")


def molding_holes(session):
    design = Design(session)
    body = design.tapered([0, 0, 0], [COLUMNS * 6, ROWS * 6, 2], "new_body") + ".b0"
    design.holes(design.cylinder([3, 3, -1], 2, 4), 6)
    every_hole(design.checked([body], "Injection Molding"), "low_draft", 0, 1)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--method", required=True, choices=["sheet", "milling", "printing", "molding"])
    parser.add_argument("--holes", action="store_true")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    session = Session(os.path.abspath(options.cli), work)
    run = {
        "sheet": (sheet, sheet_holes),
        "milling": (milling, milling_holes),
        "printing": (printing, printing_holes),
        "molding": (molding, molding_holes),
    }[options.method][options.holes]
    run(session)
    session.close()
    print(f"manufacturing check, {options.method}{' with 200 holes' if options.holes else ''}: all checks passed")


if __name__ == "__main__":
    main()

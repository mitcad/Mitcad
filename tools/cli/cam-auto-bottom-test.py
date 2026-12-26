# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model-api/src/cam.rs
# check-all sources: core/cam/src tools/cli/tests/cam_auto_bottom.json
"""Auto Bottom of milling Contour and Drill on the geometry kernel
(mitcad#2792, the follow-up of mitcad#2702; GitHub mitcad/Mitcad#807).

`mitcad-cli run tools/cli/tests/cam_auto_bottom.json` builds the plate (60 x
40 x 10 with a 30 x 20 pocket 4 mm deep, a 5 mm blind hole 5 mm deep at
(48, 20) and a 14 x 10 through-slot from (42, 26)), a router with a 6 mm
flat end mill and a 5 mm drill, and Setup 1 on it (the work zero at the
plate's top front left corner, its bottom at work Z -10), and saves it.
mitcad-cli mcp opens it (nothing is saved) and the test checks, every
operation with Bottom empty:

- `cam_auto_bottom` before each operation is added: the pocket's floor
  face gives -4 for an Inside Contour, the hole's wall -5 for a Drill, an
  Outside Contour of the top face cuts out to the stock's bottom (-10), a
  Pocket has no Auto Bottom of its own ({}); Contours on picked edges
  only (mitcad#3015, mitcad#3064): the pocket's top edges and its floor
  edges -4 (picked_floor), the slot's top edges and its bottom edges -10
  (stock_cutout), the plate's outside top edges (Outside) -10
  (stock_cutout); nothing is added by it;
- the pocket's and the slot's edges together (one input or two) are
  refused with "Auto Bottom finds no single depth under the picked
  edges. ..."; On the Line on edges with the general refusal as before;
- all of them added and generated: each up to date, the Contours and the
  Drill with the resolved Bottom and where it comes from (picked_floor,
  blind_hole, stock_cutout); the deepest Z of each operation's toolpath
  and of its moves in `cam_post` the resolved Bottom; the drill goes down
  at (48, 20);
- an explicit Drill Bottom of -10 wins: the drill goes through the plate
  (its deepest posted Z -10, `explicit`), the others as they were;
- a body in a placed component, turned a quarter about Z and moved (a 40
  x 30 x 12 block with a pocket 3 mm deep), in a setup of its own by its
  occurrence: the pocket's top edges give -3 (picked_floor) and the
  block's outside top edges -12 (stock_cutout), in the setup's work
  coordinates; Generate and the post of the pocket's contour reach -3,
  inside the pocket in work X and Y.

  python3 cam-auto-bottom-test.py --cli <mitcad-cli> --script <cam_auto_bottom.json> --work <folder>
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

TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"
NEAR = 1e-4  # mm: a computed depth against the expected one
POSTED = 5e-4  # mm: a posted Z (the program's decimals)

BODY = "F1.b0"
TOP = "F1:top"
FLOOR = "F2:bottom"
HOLE_WALL = "F3:side0"
HOLE = (48.0, 20.0)  # the hole's axis in work X and Y


def edge(a, b):
    """An edge's name: its two faces sorted by their text."""
    return "E{" + "|".join(sorted([a, b])) + "}"


def ring(face, feature):
    """The four edges between `face` and the side faces of box `feature`."""
    return [edge(face, f"{feature}:side{i}") for i in range(4)]


def edge_contour(side, groups, body=BODY, occurrence=None):
    """A Contour on picked edges, one input per group of edges."""
    inputs = []
    for edges in groups:
        picked = {"kind": "edges", "body": body, "edges": edges}
        if occurrence is not None:
            picked["occurrence"] = occurrence
        inputs.append(picked)
    return {"kind": {"type": "contour", "side": side}, "tool": 1, "inputs": inputs}


# The edges of the plate the edge-only cases pick (mitcad#3064).
POCKET_TOP = ring(TOP, "F2")
POCKET_FLOOR = ring(FLOOR, "F2")
SLOT_TOP = ring(TOP, "F4")
SLOT_BOTTOM = ring("F1:bottom", "F4")
OUTSIDE_TOP = ring(TOP, "F1")

NO_SINGLE_DEPTH = ("Auto Bottom finds no single depth under the picked edges. "
                   "Set Bottom explicitly for this selection.")
GENERAL = ("Auto Bottom needs level floor faces, edges beside an opening, or an outside "
           "contour on a top face.")

POCKET = "Pocket floor"
INSIDE = "Floor contour"
DRILL = "Blind hole"
CUTOUT = "Cutout"
# Each operation: its definition, its deepest Z, its Bottom's source.
OPERATIONS = [
    (POCKET, {"kind": {"type": "pocket"}, "tool": 1,
              "inputs": [{"kind": "face", "body": BODY, "face": FLOOR}]}, -4.0, None),
    (INSIDE, {"kind": {"type": "contour", "side": "inside"}, "tool": 1,
              "inputs": [{"kind": "face", "body": BODY, "face": FLOOR}]}, -4.0, "picked_floor"),
    (DRILL, {"kind": {"type": "drill", "canned_cycle": False}, "tool": 2,
             "inputs": [{"kind": "point", "at": {"body": BODY, "face": HOLE_WALL}}]},
     -5.0, "blind_hole"),
    (CUTOUT, {"kind": {"type": "contour", "side": "outside"}, "tool": 1,
              "inputs": [{"kind": "face", "body": BODY, "face": TOP}]}, -10.0, "stock_cutout"),
    # Edges only (mitcad#3015, mitcad#3064): the depth of the opening
    # beside them.
    ("Pocket top edges", edge_contour("inside", [POCKET_TOP]), -4.0, "picked_floor"),
    ("Pocket floor edges", edge_contour("inside", [POCKET_FLOOR]), -4.0, "picked_floor"),
    ("Slot top edges", edge_contour("inside", [SLOT_TOP]), -10.0, "stock_cutout"),
    ("Slot bottom edges", edge_contour("inside", [SLOT_BOTTOM]), -10.0, "stock_cutout"),
    ("Outside top edges", edge_contour("outside", [OUTSIDE_TOP]), -10.0, "stock_cutout"),
]

# A component placed a quarter turn about Z and moved (mitcad#3064): a
# 40 x 30 x 12 block in its own coordinates with a 16 x 12 pocket 3 mm
# deep from (10, 8). The placement takes (x, y, z) to (100 - y, 50 + x,
# 20 + z): the block spans X 70 to 100, Y 50 to 90, Z 20 to 32 in the
# design; a setup of that body alone has its work zero at (70, 50, 32),
# so the pocket spans work X 10 to 22 and Y 10 to 26, its floor at -3.
PLACED = "Placed block"
PLACEMENT = {"translation": [100, 50, 20], "rotation": {"axis": [0, 0, 1], "angle": math.pi / 2}}
PLACED_STOCK = ([0.0, 0.0, -12.0], [30.0, 40.0, 0.0])
PLACED_POCKET = ((10.0, 22.0), (10.0, 26.0))  # work X and Y
PLACED_FLOOR = -3.0


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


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
                                    "clientInfo": {"name": "mitcad-cam-auto-bottom-test",
                                                   "version": "1"}})
        self.notify("notifications/initialized")

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def request(self, method, params):
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            sys.exit(f"FAIL: {method} timed out")
        if not line:
            sys.exit(f"FAIL: mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            sys.exit(f"FAIL: {method}: {response}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            sys.exit(f"FAIL: {name} {json.dumps(arguments)[:400]}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Design:
    """A design opened in a session."""

    def __init__(self, session, path):
        self.session = session
        self.document = session.tool("document_open", {"path": path})["document"]

    def query(self, request):
        result = self.session.tool("model_query",
                                   {"document": self.document, "query": request})["result"]
        return json.loads(result) if isinstance(result, str) else result

    def command(self, command):
        result = self.session.tool("model_command",
                                   {"document": self.document, "command": command})["result"]
        return json.loads(result) if isinstance(result, str) else result


def near(actual, expected, tolerance, what):
    check(isinstance(actual, (int, float)) and abs(actual - expected) <= tolerance,
          f"{what}: {actual}, not {expected}")


def auto_bottom(design, setup, operation):
    """The panel's Auto Bottom of an operation not added yet."""
    return design.query({"query": "cam_auto_bottom", "setup": setup, "operation": operation})


def resolved(answer, z, source, what):
    check(answer.get("bottom_source") == source and not answer.get("error"),
          f"{what}: {answer}")
    near(answer.get("resolved_bottom"), z, NEAR, what)


def posted_depths(text, names):
    """The deepest Z of each operation's moves in a program: the lines
    after its comment `(<name>)` up to the next operation's."""
    headers = {f"({name})": name for name in names}
    deepest = {}
    current = None
    for raw in text.splitlines():
        line = raw.strip()
        if line in headers:
            current = headers[line]
            continue
        if current is None or not line or line.startswith("(") or line.startswith(";"):
            continue
        for word in line.split():
            if word[:1] in ("Z", "z"):
                try:
                    z = float(word[1:])
                except ValueError:
                    continue
                deepest[current] = min(deepest.get(current, z), z)
    return deepest


def check_generated(design, expected, setup="Setup 1"):
    """Generate, the toolpaths and the post of `setup` against `expected`
    ({name: (deepest Z, source)}); the toolpaths and each operation's
    deepest posted Z."""
    generated = design.command({"cmd": "cam_generate", "setup": setup})
    listed = generated["setups"][0]["operations"]
    paths = design.query({"query": "cam_toolpaths", "setup": setup})["operations"]
    check([o["name"] for o in listed] == list(expected),
          f"the operations generated: {[o['name'] for o in listed]}")
    for entry, path in zip(listed, paths):
        name = entry["name"]
        z, source = expected[name]
        check(entry["state"] == "up_to_date" and not entry.get("error"), f"{name}: {entry}")
        check(not path.get("error"), f"{name}'s toolpath: {path.get('error')}")
        near(path["bounds"][0][2], z, NEAR, f"{name}'s deepest toolpath Z")
        for result in (entry, path):
            if source is None:
                check("bottom_source" not in result, f"{name} has a Bottom source: {result}")
                continue
            check(result.get("bottom_source") == source,
                  f"{name}'s Bottom source: {result.get('bottom_source')}, not {source}")
            near(result.get("resolved_bottom"), z, NEAR, f"{name}'s resolved Bottom")
    text = design.query({"query": "cam_post", "setup": setup})["text"]
    deepest = posted_depths(text, list(expected))
    for name, (z, _) in expected.items():
        check(name in deepest, f"no posted move of {name}")
        near(deepest[name], z, POSTED, f"{name}'s deepest posted Z")
    return paths, deepest


def check_placed(design):
    """Edges of a body in a placed, moved occurrence (mitcad#3064): the
    depth beside them in the setup's work coordinates (see PLACED)."""
    created = design.command({"cmd": "create_component", "name": "Bracket",
                              "transform": PLACEMENT})
    occurrence = created["occurrence"]
    block = design.command({"cmd": "add_feature", "def": {
        "type": "box",
        "plane": {"type": "fixed", "origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "corner": [0, 0], "length": 40, "width": 30, "height": 12,
        "operation": "new_body"}})["uid"]
    body = f"{block}.b0"
    pocket = design.command({"cmd": "add_feature", "def": {
        "type": "box",
        "plane": {"type": "fixed", "origin": [0, 0, 9], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "corner": [10, 8], "length": 16, "width": 12, "height": 4,
        "operation": "cut", "participants": [body]}})["uid"]
    design.command({"cmd": "activate_component", "component": "C0"})
    design.command({"cmd": "cam_setup_add", "setup": {
        "name": PLACED, "machine": "router", "bodies": [{"body": body, "occurrence": occurrence}]}})
    setup = next(s for s in design.query({"query": "cam_setups"})["setups"]
                 if s["name"] == PLACED)
    for corner, expected in zip(("stock_min", "stock_max"), PLACED_STOCK):
        for axis in range(3):
            near(setup["work"][corner][axis], expected[axis], NEAR, f"{PLACED}'s {corner}")

    top = f"{block}:top"
    pocket_top = edge_contour("inside", [ring(top, pocket)], body, occurrence)
    outside_top = edge_contour("outside", [ring(top, block)], body, occurrence)
    resolved(auto_bottom(design, PLACED, dict(pocket_top, name="Placed pocket")),
             PLACED_FLOOR, "picked_floor", "the placed pocket's top edges")
    resolved(auto_bottom(design, PLACED, dict(outside_top, name="Placed outside")),
             PLACED_STOCK[0][2], "stock_cutout", "the placed block's outside top edges")

    design.command({"cmd": "cam_operation_add", "setup": PLACED,
                    "operation": dict(pocket_top, name="Placed pocket")})
    paths, deepest = check_generated(
        design, {"Placed pocket": (PLACED_FLOOR, "picked_floor")}, PLACED)
    bottom = [m["to"] for m in paths[0]["toolpath"]["moves"]
              if m["kind"] != "rapid" and abs(m["to"][2] - PLACED_FLOOR) <= NEAR]
    check(bottom, f"the placed pocket's contour reaches nothing at {PLACED_FLOOR}")
    (x0, x1), (y0, y1) = PLACED_POCKET
    for to in bottom:
        check(x0 - NEAR <= to[0] <= x1 + NEAR and y0 - NEAR <= to[1] <= y1 + NEAR,
              f"the placed pocket's contour at {to}, outside the pocket")
    print(f"ok   edges in a moved occurrence: the pocket's top edges {PLACED_FLOOR:g} "
          f"(posted {deepest['Placed pocket']:g}, inside the pocket in work X and Y), "
          f"the outside top edges {PLACED_STOCK[0][2]:g}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--script", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    plate = os.path.join(work, "plate.mitcad")
    built = subprocess.run([args.cli, "run", args.script, "--save", plate],
                           capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(built.returncode == 0,
          f"mitcad-cli run {os.path.basename(args.script)}:\n{built.stdout}\n{built.stderr}")
    print("ok   the plate and Setup 1 built on the geometry kernel")

    session = Session(args.cli, work)
    design = Design(session, os.path.basename(plate))

    # The panel's query before each operation is added.
    for name, operation, z, source in OPERATIONS:
        answer = auto_bottom(design, "Setup 1", dict(operation, name=name))
        if source is None:
            check(answer == {}, f"{name}'s Auto Bottom: {answer}")
            continue
        resolved(answer, z, source, f"{name}'s Auto Bottom")
    print("ok   cam_auto_bottom before the operations are added: -4 (floor), -5 (blind hole), "
          "-10 (cut-out), none for the pocket; edges: the pocket's top and floor -4, the "
          "through-slot's top and bottom -10, the plate's outside top -10")

    # Edges at two depths, as one input and as two, and On the Line.
    both = POCKET_TOP + SLOT_TOP
    for what, operation in (("one input", edge_contour("inside", [both])),
                            ("two inputs", edge_contour("inside", [POCKET_TOP, SLOT_TOP]))):
        answer = auto_bottom(design, "Setup 1", dict(operation, name="Both"))
        check(answer.get("error") == NO_SINGLE_DEPTH and "resolved_bottom" not in answer,
              f"the pocket's and the slot's edges as {what}: {answer}")
    answer = auto_bottom(design, "Setup 1",
                         dict(edge_contour("on", [SLOT_TOP]), name="Engrave"))
    check(str(answer.get("error", "")).startswith(GENERAL) and "resolved_bottom" not in answer,
          f"On the Line on edges: {answer}")
    setups = design.query({"query": "cam_setups"})["setups"]
    check(not setups[0].get("operations"), f"the query added operations: {setups[0]}")
    print("ok   the pocket's and the slot's edges together refused (one input and two), "
          "On the Line on edges refused as before")

    # The operations with Bottom empty: Generate, the toolpaths and the post.
    ids = {}
    for name, operation, _, _ in OPERATIONS:
        added = design.command({"cmd": "cam_operation_add", "setup": "Setup 1",
                                "operation": dict(operation, name=name)})
        ids[name] = added["operation"]
    expected = {name: (z, source) for name, _, z, source in OPERATIONS}
    paths, deepest = check_generated(design, expected)
    drill = next(p for p in paths if p["name"] == DRILL)
    bottom = [m["to"] for m in drill["toolpath"]["moves"]
              if m["kind"] != "rapid" and abs(m["to"][2] - expected[DRILL][0]) <= NEAR]
    check(bottom, f"{DRILL} reaches nothing at {expected[DRILL][0]}")
    for to in bottom:
        near(to[0], HOLE[0], NEAR, f"{DRILL}'s X at its bottom")
        near(to[1], HOLE[1], NEAR, f"{DRILL}'s Y at its bottom")
    print("ok   Generate, the toolpaths and the post with Bottom empty: "
          + ", ".join(f"{name} {deepest[name]:g}" for name in expected)
          + f"; the drill at ({HOLE[0]:g}, {HOLE[1]:g})")

    # An explicit Bottom wins: the drill through the plate.
    design.command({"cmd": "cam_operation_edit", "operation": ids[DRILL],
                    "changes": {"depths": {"bottom": -10}}})
    expected[DRILL] = (-10.0, "explicit")
    _, deepest = check_generated(design, expected)
    print(f"ok   an explicit Drill Bottom of -10: {DRILL} posted down to {deepest[DRILL]:g}, "
          "the others as they were")

    check_placed(design)
    session.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())

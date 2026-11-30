# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/document/cam.rs core/model/src/document/cam core/model-api/src/cam.rs
# check-all sources: core/cam/src tools/cli/tests/cam_auto_bottom.json
"""Auto Bottom of milling Contour and Drill on the geometry kernel
(mitcad#2792, the follow-up of mitcad#2702; GitHub mitcad/Mitcad#807).

`mitcad-cli run tools/cli/tests/cam_auto_bottom.json` builds the plate (60 x
40 x 10 with a 30 x 20 pocket 4 mm deep and a 5 mm blind hole 5 mm deep at
(48, 20)), a router with a 6 mm flat end mill and a 5 mm drill, and Setup 1
on it (the work zero at the plate's top front left corner, its bottom at
work Z -10), and saves it. mitcad-cli mcp opens it (nothing is saved) and
the test checks, every operation with Bottom empty:

- `cam_auto_bottom` before each operation is added: the pocket's floor
  face gives -4 for an Inside Contour, the hole's wall -5 for a Drill, an
  Outside Contour of the top face cuts out to the stock's bottom (-10), a
  Pocket has no Auto Bottom of its own ({}); nothing is added by it;
- Pocket and Inside Contour on the floor face, Drill on the hole's wall and
  an Outside Contour on the top face, added and generated: each up to date,
  the Contours and the Drill with the resolved Bottom and where it comes
  from (picked_floor, blind_hole, stock_cutout); the deepest Z of each
  operation's toolpath and of its moves in `cam_post` -4, -4, -5 and -10;
  the drill goes down at (48, 20);
- an explicit Drill Bottom of -10 wins: the drill goes through the plate
  (its deepest posted Z -10, `explicit`), the others as they were.

  python3 cam-auto-bottom-test.py --cli <mitcad-cli> --script <cam_auto_bottom.json> --work <folder>
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading

TIMEOUT = 600
PROTOCOL = "2025-11-25"
NEAR = 1e-4  # mm: a computed depth against the expected one
POSTED = 5e-4  # mm: a posted Z (the program's decimals)

BODY = "F1.b0"
TOP = "F1:top"
FLOOR = "F2:bottom"
HOLE_WALL = "F3:side0"
HOLE = (48.0, 20.0)  # the hole's axis in work X and Y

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
]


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


def check_generated(design, expected):
    """Generate, the toolpaths and the post of Setup 1 against `expected`
    ({name: (deepest Z, source)}); the program's text."""
    generated = design.command({"cmd": "cam_generate", "setup": "Setup 1"})
    listed = generated["setups"][0]["operations"]
    paths = design.query({"query": "cam_toolpaths", "setup": "Setup 1"})["operations"]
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
    text = design.query({"query": "cam_post", "setup": "Setup 1"})["text"]
    deepest = posted_depths(text, list(expected))
    for name, (z, _) in expected.items():
        check(name in deepest, f"no posted move of {name}")
        near(deepest[name], z, POSTED, f"{name}'s deepest posted Z")
    return paths, deepest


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
        answer = design.query({"query": "cam_auto_bottom", "setup": "Setup 1",
                               "operation": dict(operation, name=name)})
        if source is None:
            check(answer == {}, f"{name}'s Auto Bottom: {answer}")
            continue
        check(answer.get("bottom_source") == source and not answer.get("error"),
              f"{name}'s Auto Bottom: {answer}")
        near(answer.get("resolved_bottom"), z, NEAR, f"{name}'s Auto Bottom")
    setups = design.query({"query": "cam_setups"})["setups"]
    check(not setups[0].get("operations"), f"the query added operations: {setups[0]}")
    print("ok   cam_auto_bottom before the operations are added: -4 (floor), -5 (blind hole), "
          "-10 (cut-out), none for the pocket")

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

    session.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())

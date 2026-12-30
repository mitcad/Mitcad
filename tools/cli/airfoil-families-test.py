# SPDX-License-Identifier: MIT
"""The NACA five-digit, modified four-digit, 6-series and 6A-series airfoils
with the real kernel (mitcad#6187), through `mitcad-cli mcp`.

- A section of each family, by its designation, on a chord of 300 mm: one
  region, whose area is the one of the family's formulas, extruded 10 mm.
- One airfoil made another family's, one after another: the extrusion's
  faces and the hole through it stay, and the design saved and reopened has
  the same solid.
- A wing with a five-digit root and a 6A-series tip, the tip's thickness and
  lift following the root's by formulas: the volume of its sections; other
  families at either end, with a hole in the tip that stays; a trailing
  edge too thin for the wing refused in words.

The curves' ids depend on how many control points a shape takes, so the
region and the faces are read from the design, not written here.

AREAS and the wings' volumes are computed, not published: integrated from
the formulas that docs/airfoils.md describes by a program that shares no code
with MitCad's (the wing's by Simpson's rule on its sections, which is exact
for a panel without twist).

    python3 airfoil-families-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"

CHORD = 300.0
# The section's area on a chord of 1.
AREAS = {
    "NACA 2412": 0.08228209,
    "NACA 23012": 0.08231355,
    "NACA 23112": 0.08235067,
    "NACA 0012-64": 0.08688773,
    "NACA 2409-34": 0.06345408,
    "NACA 63-212": 0.07548997,
    "NACA 65-415 a=0.5": 0.09692514,
    "NACA 63A409": 0.05973425,
}
# From a 300 mm root to a 180 mm tip over 800 mm, mm³: 23012 to 63A210, and
# 63-212 to 2412 with a sharp trailing edge.
WING, SHARP_WING = 3616123.67, 3650328.32
# The curves are within 2e-6 of the chord of the formulas'.
SHARE = 1e-4


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def near(actual, expected, share):
    return abs(actual - expected) <= share * abs(expected)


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
        self.request("initialize", {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "mitcad-airfoil-families-test", "version": "1"}})
        self.notify("notifications/initialized")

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

    def notify(self, method):
        self.send({"jsonrpc": "2.0", "method": method})

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        check(not result.get("isError"), f"{name} {json.dumps(arguments)}: {result}")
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
        check(isinstance(answer, dict) and not answer.get("error"),
              f"{json.dumps(command)}: {content}")
        return answer

    def failing(self, command, words):
        """A command that is applied and leaves a feature failed with `words`."""
        content = self.session.tool("model_command", {"document": self.document,
                                                      "command": command})
        answer = content.get("result")
        check(content.get("applied") and isinstance(answer, dict)
              and words in str(answer.get("error")),
              f"{json.dumps(command)}: no failure with \"{words}\": {content}")

    def refused(self, command, words):
        result = self.session.request("tools/call", {"name": "model_command", "arguments": {
            "document": self.document, "command": command}})
        check(result.get("isError") and words in json.dumps(result),
              f"{json.dumps(command)}: not refused with \"{words}\": {result}")

    def add(self, definition):
        """The new feature's uid; it must be good."""
        uid = self.command({"cmd": "add_feature", "def": definition})["uid"]
        self.good(uid)
        return uid

    def good(self, uid):
        feature = self.query({"query": "feature", "uid": uid})
        check(feature.get("status") == "ok", f"{uid}: {feature}")
        return feature

    def region(self, sketch):
        """The sketch's only region: its key and its area."""
        regions = items(self.query({"query": "profiles", "sketch": sketch, "measures": True}),
                        "profiles")
        check(len(regions) == 1, f"{sketch}: one region, got {regions}")
        return regions[0]["region"], regions[0]["area"]

    def volume(self, body):
        bodies = items(self.query({"query": "bodies", "volumes": True}), "bodies")
        found = [b["volume"] for b in bodies if b["uid"] == body]
        check(len(found) == 1, f"no body {body}: {bodies}")
        return found[0]

    def faces(self, body):
        faces = items(self.query({"query": "faces", "body": body, "most": 100000}), "faces")
        return sorted(name for face in faces for name in face["names"])

    def profile(self, designation):
        """The inputs a designation gives, as a wing's definition takes them."""
        answer = self.query({"query": "airfoil_profile", "designation": designation})
        check(answer["designation"] == designation, f"{designation}: {answer}")
        return answer["profile"]


def section(design, designation, **fields):
    """A sketch on XY with the airfoil, chord 300 mm: the sketch's uid and
    the airfoil the command answers."""
    sketch = design.command({"cmd": "sketch.create", "plane": "xy"})["uid"]
    made = design.command({"cmd": "sketch.airfoil", "sketch": sketch,
                           "designation": designation, "chord": CHORD, **fields})
    return sketch, made["airfoil"]


def extruded(design, sketch):
    key, _ = design.region(sketch)
    uid = design.add({"type": "extrude", "profiles": [{"sketch": sketch, "region": key}],
                      "extent": {"type": "distance", "distance": 10},
                      "operation": "new_body"})
    return f"{uid}.b0"


def check_sections(design):
    for designation, share in AREAS.items():
        sketch, _ = section(design, designation)
        _, area = design.region(sketch)
        check(near(area, share * CHORD ** 2, SHARE),
              f"{designation}: an area of {area}, not {share * CHORD ** 2}")
        volume = design.volume(extruded(design, sketch))
        check(near(volume, 10 * area, 5e-5), f"{designation}: a volume of {volume}")
        # The one that ends in a point has no face there.
        s = design.query({"query": "sketch", "uid": sketch})
        pointed = s["airfoils"][0]["trailing_edge"] is None
        check(pointed == (designation.startswith(("NACA 63-", "NACA 65-"))),
              f"{designation}: {s['airfoils']}")


def check_changes(session):
    """One airfoil through the families, with a finite trailing edge."""
    design = Design(session)
    sketch, airfoil = section(design, "NACA 2412",
                              trailing_edge={"type": "custom", "thickness": 1})
    body = extruded(design, sketch)
    # A hole through the section's thick part, on the extrusion's end.
    hole = design.add({"type": "cylinder", "plane": "xy", "center": [100, 5], "diameter": 8,
                       "height": 10, "operation": "cut", "participants": [body]})
    region, _ = design.region(sketch)
    names = design.faces(body)
    check(len(names) == 6, f"five faces and the hole's: {names}")
    for designation in [*AREAS, "NACA 2412"]:
        answer = design.command({"cmd": "sketch.edit_airfoil", "sketch": sketch,
                                 "airfoil": airfoil["id"], "designation": designation})
        for name in ("upper", "lower", "trailing_edge", "chord", "quarter_chord"):
            check(answer["airfoil"][name] == airfoil[name], f"{designation}: {name}: {answer}")
        design.good(hole)
        check(design.region(sketch)[0] == region, f"{designation}: another region")
        check(design.faces(body) == names, f"{designation}: {design.faces(body)}")
    design.command({"cmd": "sketch.edit_airfoil", "sketch": sketch, "airfoil": airfoil["id"],
                    "designation": "NACA 63A409"})
    volume = design.volume(body)
    session.tool("document_save", {"document": design.document,
                                   "path": "airfoil-families.mitcad", "overwrite": True})
    opened = Design(session, session.tool(
        "document_open", {"path": "airfoil-families.mitcad"})["document"])
    opened.good(hole)
    check(opened.faces(body) == names, f"reopened: {opened.faces(body)}")
    check(near(opened.volume(body), volume, 1e-9), f"reopened: {opened.volume(body)}, {volume}")
    s = opened.query({"query": "sketch", "uid": sketch})
    check(s["airfoils"][0]["designation"] == "NACA 63A409", f"reopened: {s['airfoils']}")


def panel(root, tip, **fields):
    return {"type": "wing", "plane": "xy", "span": 800, "root_chord": 300, "tip_chord": 180,
            "root_profile": root, "tip_profile": tip, "operation": "new_body", **fields}


def check_wing(session):
    design = Design(session)
    root = {"type": "naca_five_digit", "design_lift_coefficient": "Lift = 0.3",
            "camber_position_ratio": "15 %", "thickness_ratio": "Thick = 12 %"}
    tip = {"type": "naca_six_a_series", "series": "63A",
           "design_lift_coefficient": "Lift - 0.1", "thickness_ratio": "Thick - 0.02"}
    uid = design.add(panel(root, tip))
    body = f"{uid}.b0"
    names = design.faces(body)
    check(names == sorted(f"{uid}:{face}" for face in
                          ("upper", "lower", "trailing_edge", "root", "tip")), f"{names}")
    volume = design.volume(body)
    check(near(volume, WING, SHARE), f"the wing has {volume}, not {WING}")

    # Something in the tip, a plane on the root and both ends by one value.
    hole = design.add({"type": "cylinder", "plane": {"body": body, "face": f"{uid}:tip"},
                       "center": [10, 3], "diameter": 5, "height": -20, "operation": "cut",
                       "participants": [body]})
    plane = design.add({"type": "construction_plane", "definition": {
        "type": "offset", "plane": {"body": body, "face": f"{uid}:root"}, "distance": 10}})
    names = design.faces(body)
    design.command({"cmd": "set_parameter", "name": "Thick", "value": 0.15})
    design.good(hole)
    thicker = design.volume(body)
    check(thicker > 1.2 * volume, f"thicker: {thicker} after {volume}")
    check(design.faces(body) == names, f"thicker: {design.faces(body)}")
    # Beyond a family's range the wing fails with the reason; back, it is good.
    design.failing({"cmd": "set_parameter", "name": "Lift", "value": 2.5}, "lift coefficient")
    failed = design.query({"query": "feature", "uid": uid})
    check(failed["status"] == "error" and "lift coefficient" in json.dumps(failed), f"{failed}")
    design.command({"cmd": "set_parameter", "name": "Lift", "value": 0.3})
    design.good(hole)

    # Other families at both ends: what stands on the faces stays.
    for left, right in (("NACA 0015-64", "NACA 23112"), ("NACA 2412", "NACA 64A212")):
        design.command({"cmd": "edit_feature", "uid": uid,
                        "def": panel(design.profile(left), design.profile(right))})
        for feature in (uid, hole, plane):
            design.good(feature)
        check(design.faces(body) == names, f"{left}, {right}: {design.faces(body)}")

    # A 6-series end is pointed: with a finite one the wing asks for one edge.
    pointed = panel(design.profile("NACA 63-212"), design.profile("NACA 2412"))
    design.refused({"cmd": "add_feature", "def": pointed}, "sharp trailing edge")
    other = design.add({**pointed, "trailing_edge": {"type": "sharp"}})
    volume = design.volume(f"{other}.b0")
    check(near(volume, SHARP_WING, SHARE), f"the sharp wing has {volume}, not {SHARP_WING}")
    check(len(design.faces(f"{other}.b0")) == 4, f"{design.faces(f'{other}.b0')}")

    # A 6A-series edge is 0.0042 of the thickness: enough for a long, thin
    # panel, and too thin for one of 1 % on a small chord.
    thin = design.profile("NACA 63A006")
    design.add({"type": "wing", "plane": "xy", "span": 3000, "root_chord": 200,
                "tip_chord": 80, "root_profile": thin, "operation": "new_body"})
    thin = design.profile("NACA 63A001")
    design.refused({"cmd": "add_feature", "def": {
        "type": "wing", "plane": "xy", "span": 2000, "root_chord": 60,
        "root_profile": thin, "operation": "new_body"}}, "too thin")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    session = Session(args.cli, work)
    check_sections(Design(session))
    check_changes(session)
    check_wing(session)
    session.close()
    print("airfoil families: the sections' areas, one airfoil through all of them, "
          "wings between them")
    return 0


if __name__ == "__main__":
    sys.exit(main())

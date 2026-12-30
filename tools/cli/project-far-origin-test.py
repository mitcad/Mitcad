# SPDX-License-Identifier: MIT
"""Project far from the origin with the real kernel (mitcad#3555, the
reported case of mitcad#3422).

The reported case rebuilt: a DXF drawing whose own coordinates lie 215 km
from the origin (a 60 x 40 rectangle from X = -215,000,000 mm, Y = 0, with
a round hole of radius 8 at its middle), written into the work folder and
inserted into Sketch1 on XY at those coordinates (`sketch.import_dxf`, by
`mitcad-cli run`, which saves it); then, through `mitcad-cli mcp`, the
plate with the hole extruded 20 mm up as a new body. The same with the
equivalent native profile at the origin (`sketch.add_rectangle` and
`sketch.add_circle`). In each design, linked and unlinked:

- Project of the bore's face into a sketch on XZ, a plane parallel to the
  hole's axis (x = X, y = -Z): its rectangle, the two rims seen edge on and
  the two silhouettes 16 mm apart, with its four corners shared (215 km
  away the two silhouettes were one); the same projection again adds
  nothing and says the curves are in the sketch already.
- The extrusion's new side edges (along Z) and then its far face's edges
  (at Z = 20) picked one at a time into a sketch on XZ and into one on XY:
  each comes in as what it projects to (a line, a point where it is seen
  end on, the far rim's circle or its line seen edge on); one that is the
  same as a line projected before adds nothing and says so, an end or a
  point where one is already is that point (215 km away an edge 10 mm from
  another was taken for it).

The faces and edges are found by the `faces` and `edges` queries with
their geometry, and what each pick must give is worked out from that
geometry. The far design with its sketches is saved in the work folder as
project-far-origin.mitcad.

    python3 project-far-origin-test.py --cli <mitcad-cli> --work <folder>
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

FAR = -215_000_000.0  # the drawing's own X, mm
WIDTH, DEPTH, HEIGHT = 60.0, 40.0, 20.0
CENTER = (30.0, 20.0)  # of the hole, from the rectangle's corner
RADIUS = 8.0
AREA = WIDTH * DEPTH - math.pi * RADIUS ** 2  # the plate's region
PLACE = 1e-5  # mm: two places are the same, wherever they are
ALREADY = "in the sketch already"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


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
            "clientInfo": {"name": "mitcad-project-far-origin-test", "version": "1"}})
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
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Design:
    """One design open in the session; `name` says which in messages."""

    def __init__(self, session, document, name):
        self.session = session
        self.document = document
        self.name = name

    def query(self, request):
        return self.session.tool("model_query", {"document": self.document,
                                                 "query": request})["result"]

    def command(self, command):
        """The command's own answer."""
        content = self.session.tool("model_command", {"document": self.document,
                                                      "command": command})
        answer = content.get("result")
        check(isinstance(answer, dict) and not answer.get("error"),
              f"{self.name}: {json.dumps(command)}: {content}")
        return answer

    def sketch(self, uid):
        return self.query({"query": "sketch", "uid": uid})

    def save(self, path):
        # A run before this one left its file in the work folder.
        self.session.tool("document_save", {"document": self.document, "path": path,
                                            "overwrite": True})


def drawing(x0):
    """The DXF drawing (millimetres): the rectangle's four lines from
    (x0, 0) and the hole's circle, at their own coordinates."""
    def num(value):
        return repr(float(value))

    corners = [(x0, 0.0), (x0 + WIDTH, 0.0), (x0 + WIDTH, DEPTH), (x0, DEPTH)]
    codes = ["0", "SECTION", "2", "HEADER", "9", "$INSUNITS", "70", "4", "0", "ENDSEC",
             "0", "SECTION", "2", "ENTITIES"]
    for k, a in enumerate(corners):
        b = corners[(k + 1) % 4]
        codes += ["0", "LINE", "8", "0", "10", num(a[0]), "20", num(a[1]),
                  "11", num(b[0]), "21", num(b[1])]
    codes += ["0", "CIRCLE", "8", "0", "10", num(x0 + CENTER[0]), "20", num(CENTER[1]),
              "40", num(RADIUS)]
    codes += ["0", "ENDSEC", "0", "EOF"]
    return "\n".join(codes) + "\n"


def far_design(cli, work, session):
    """The drawing inserted at its own coordinates by mitcad-cli run, saved
    and opened: Sketch1's uid."""
    dxf = os.path.join(work, "far-drawing.dxf")
    with open(dxf, "w", encoding="ascii", newline="\n") as out:
        out.write(drawing(FAR))
    script = [
        {"comment": "SPDX-License-Identifier: MIT. Written by project-far-origin-test.py."},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf},
    ]
    path = os.path.join(work, "far-drawing.json")
    with open(path, "w", encoding="utf-8") as out:
        json.dump(script, out, indent=1)
    result = subprocess.run([cli, "run", path, "--save", os.path.join(work, "far-drawing.mitcad")],
                            capture_output=True, timeout=TIMEOUT)
    check(result.returncode == 0,
          f"far: inserting the drawing failed ({result.returncode}):\n"
          f"{result.stdout.decode(errors='replace')}\n{result.stderr.decode(errors='replace')}")
    document = session.tool("document_open", {"path": "far-drawing.mitcad"})["document"]
    design = Design(session, document, "far")
    s = design.sketch("F1")
    curves = [e for e in s["entities"] if e["type"] != "point"]
    check(len(curves) == 5, f"far: the drawing's four lines and circle, got {s}")
    return design, "F1"


def near_design(session):
    """The equivalent native profile at the origin: Sketch1's uid."""
    document = session.tool("document_create", {})["document"]
    design = Design(session, document, "near")
    uid = design.command({"cmd": "sketch.create"})["uid"]
    design.command({"cmd": "sketch.add_rectangle", "sketch": uid, "corner": [0, 0],
                    "width": WIDTH, "height": DEPTH})
    design.command({"cmd": "sketch.add_circle", "sketch": uid, "center": list(CENTER),
                    "diameter": 2 * RADIUS})
    return design, uid


def extrude(design, profile):
    """The plate with the hole extruded HEIGHT up as a new body: its uid."""
    s = design.sketch(profile)
    plates = [r for r in s["regions"] if abs(r["area"] - AREA) <= 1e-4 * AREA]
    check(len(plates) == 1, f"{design.name}: one region of the plate with its hole, got {s}")
    made = design.command({"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": profile, "region": plates[0]["key"]}],
        "extent": {"type": "distance", "distance": HEIGHT}, "operation": "new_body"}})
    body = f"{made['uid']}.b0"
    feature = design.query({"query": "feature", "uid": made["uid"]})
    check(feature.get("status") == "ok", f"{design.name}: the extrusion: {feature}")
    return body


def items(answer, key):
    """A faces or edges answer's items (an array, or an object with them)."""
    return answer[key] if isinstance(answer, dict) else answer


def near(p, q):
    return abs(p[0] - q[0]) <= PLACE and abs(p[1] - q[1]) <= PLACE


def to_sketch(plane, p):
    """Where a design point projects to in a sketch on `plane` whose origin
    is the design origin: XY (x = X, y = Y) or XZ (x = X, y = -Z)."""
    return (p[0], p[1]) if plane == "xy" else (p[0], -p[2])


class Picture:
    """What a sketch must hold: lines, circles and points, each once."""

    def __init__(self):
        self.lines = []
        self.circles = []
        self.points = []

    def has_point(self, p):
        return any(near(p, q) for q in self.points)

    def add_point(self, p):
        if not self.has_point(p):
            self.points.append(p)

    def has_line(self, a, b):
        return any((near(a, p) and near(b, q)) or (near(a, q) and near(b, p))
                   for p, q in self.lines)

    def has_circle(self, c, r):
        return any(near(c, d) and abs(r - s) <= PLACE for d, s in self.circles)

    def check(self, s, what):
        """The sketch `s` holds exactly this."""
        entities = s["entities"]
        lines = [e for e in entities if e["type"] == "line"]
        circles = [e for e in entities if e["type"] == "circle"]
        points = [e for e in entities if e["type"] == "point"]
        curves = [e for e in entities if e["type"] != "point"]
        for a, b in self.lines:
            check(any((near(a, l["geometry"]["start"]) and near(b, l["geometry"]["end"]))
                      or (near(b, l["geometry"]["start"]) and near(a, l["geometry"]["end"]))
                      for l in lines), f"{what}: no line {a}-{b} in {s}")
        for c, r in self.circles:
            check(any(near(c, e["geometry"]["center"])
                      and abs(e["geometry"]["radius"] - r) <= PLACE for e in circles),
                  f"{what}: no circle about {c} of radius {r} in {s}")
        check(len(curves) == len(self.lines) + len(self.circles),
              f"{what}: {len(self.lines)} lines and {len(self.circles)} circles, got {s}")
        for p in self.points:
            at = [e for e in points if near(p, e["at"])]
            check(len(at) == 1, f"{what}: one point at {p}, got {len(at)} in {s}")
        check(len(points) == len(self.points), f"{what}: {len(self.points)} points, got {s}")


def says_already(answer):
    return any(ALREADY in w for w in answer.get("warnings") or [] if isinstance(w, str))


def new_sketch(design, plane):
    return design.command({"cmd": "sketch.create", "plane": plane})["uid"]


def project(design, sketch, source, body, linked):
    return design.command({"cmd": "sketch.project", "sketch": sketch, "source": source,
                           "body": body, "linked": linked})


def check_bore(design, body, x0, linked):
    """The bore's face projected into a sketch on XZ, and again."""
    what = f"{design.name}, linked {linked}, the bore"
    faces = items(design.query({"query": "faces", "body": body, "geometry": True,
                                "surface": "cylinder"}), "faces")
    check(len(faces) == 1, f"{what}: one cylindrical face, got {faces}")
    bore = faces[0]
    check(abs(bore["radius"] - RADIUS) <= PLACE, f"{what}: {bore}")
    face = bore["names"][0]
    sketch = new_sketch(design, "xz")
    project(design, sketch, face, body, linked)
    left, right = x0 + CENTER[0] - RADIUS, x0 + CENTER[0] + RADIUS
    picture = Picture()
    picture.lines = [((left, 0.0), (right, 0.0)), ((left, -HEIGHT), (right, -HEIGHT)),
                     ((left, 0.0), (left, -HEIGHT)), ((right, 0.0), (right, -HEIGHT))]
    picture.points = [(left, 0.0), (right, 0.0), (left, -HEIGHT), (right, -HEIGHT)]
    s = design.sketch(sketch)
    picture.check(s, what)
    records = len(s.get("projections") or [])
    check(records == (1 if linked else 0), f"{what}: {records} projections in {s}")
    again = project(design, sketch, face, body, linked)
    check(again.get("entities") == [], f"{what}: projected again: {again}")
    check(says_already(again), f"{what}: projected again, no warning: {again}")
    s = design.sketch(sketch)
    picture.check(s, f"{what} again")
    check(len(s.get("projections") or []) == records, f"{what} again: {s}")


def projected(plane, edge):
    """What an edge projects to in a sketch on `plane`: ("line", a, b),
    ("point", p) or ("circle", centre, radius)."""
    if edge["curve"] == "line":
        a, b = to_sketch(plane, edge["start"]), to_sketch(plane, edge["end"])
        if near(a, b):
            return ("point", a)
        return ("line", a, b)
    check(edge["curve"] == "circle", f"an edge of a line or a circle: {edge}")
    c, r = edge["center"], edge["radius"]
    check(abs(abs(edge["normal"][2]) - 1.0) <= 1e-9, f"a rim about Z: {edge}")
    if plane == "xy":
        return ("circle", to_sketch(plane, c), r)
    # Seen edge on: the line across it.
    return ("line", (c[0] - r, -c[2]), (c[0] + r, -c[2]))


def check_picks(design, body, plane, linked):
    """The side edges and then the far face's edges, one at a time, into a
    new sketch on `plane`."""
    what = f"{design.name}, linked {linked}, edges into a sketch on {plane.upper()}"
    edges = items(design.query({"query": "edges", "body": body, "geometry": True, "most": 100000}), "edges")
    def heights(e):
        """The lowest and highest Z of its ends (a circle's: its centre's)."""
        ends = [e["start"][2], e["end"][2]] if e["curve"] == "line" else [e["center"][2]]
        return min(ends), max(ends)

    sides = [e for e in edges if e["curve"] == "line"
             and abs(heights(e)[0]) <= PLACE and abs(heights(e)[1] - HEIGHT) <= PLACE]
    far_face = [e for e in edges if e["curve"] in ("line", "circle")
                and all(abs(z - HEIGHT) <= PLACE for z in heights(e))]
    # The rectangle's four corners and the bore's seam; the rectangle's
    # four sides and the rim.
    check(len(sides) == 5, f"{what}: five side edges, got {sides}")
    check(len(far_face) == 5, f"{what}: five edges of the far face, got {far_face}")
    sketch = new_sketch(design, plane)
    picture = Picture()
    for edge in sides + far_face:
        item = projected(plane, edge)
        step = f"{what}: {edge['name']} ({item})"
        answer = project(design, sketch, edge["name"], body, linked)
        if item[0] == "line":
            _, a, b = item
            if picture.has_line(a, b):
                check(answer.get("entities") == [], f"{step}: in the sketch already: {answer}")
                check(says_already(answer), f"{step}: no warning: {answer}")
            else:
                check(not says_already(answer), f"{step}: taken for another: {answer}")
                picture.lines.append((a, b))
                picture.add_point(a)
                picture.add_point(b)
        elif item[0] == "point":
            if picture.has_point(item[1]):
                check(answer.get("entities") == [], f"{step}: a point there already: {answer}")
            picture.add_point(item[1])
        else:
            _, c, r = item
            check(not picture.has_circle(c, r) and not says_already(answer),
                  f"{step}: taken for another: {answer}")
            picture.circles.append((c, r))
            picture.add_point(c)
        picture.check(design.sketch(sketch), step)


def check_design(design, profile, x0):
    body = extrude(design, profile)
    for linked in (True, False):
        check_bore(design, body, x0, linked)
        for plane in ("xz", "xy"):
            check_picks(design, body, plane, linked)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    session = Session(args.cli, work)
    near_one, profile = near_design(session)
    check_design(near_one, profile, 0.0)
    far_one, profile = far_design(args.cli, work, session)
    check_design(far_one, profile, FAR)
    far_one.save("project-far-origin.mitcad")
    session.close()
    print("project far from the origin: the bore and the edges, near and 215 km away, "
          "linked and unlinked")
    return 0


if __name__ == "__main__":
    sys.exit(main())

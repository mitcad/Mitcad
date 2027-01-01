# SPDX-License-Identifier: MIT
"""Steel frames for the real kernel's tests of plates, copes and frame welds
(mitcad#7286; build-frame-plates-test.py and build-cope-test.py).

A design in a session of `mitcad-cli mcp`: tubes whose sections are drawn
in sketches, placed by the Build tab's commands along the lines of a 3D
sketch, and the questions the tests ask of them, each body where the design
places it. No library, no files but the tests' own; all geometry is
synthetic.
"""

import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mcp-eval"))

from mcp_client import McpError  # noqa: E402


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def close(a, b, what, tolerance):
    check(abs(a - b) <= tolerance, f"{what}: {a}, not {b} (within {tolerance})")


def native(value):
    """An answer as the server gives it: a value, or its text."""
    return json.loads(value) if isinstance(value, str) else value


def square_section(size, wall):
    """The sketch of a square tube about the origin."""
    half = size / 2.0
    entities = []
    for k, r in enumerate((half, half - wall)):
        n = 8 * k
        corners = [[-r, -r], [r, -r], [r, r], [-r, r]]
        entities += [{"id": f"p{n + i + 1}", "type": "point", "at": p} for i, p in enumerate(corners)]
        entities += [{"id": f"c{n + i + 5}", "type": "line", "start": f"p{n + i + 1}",
                      "end": f"p{n + (i + 1) % 4 + 1}"} for i in range(4)]
    return {"type": "sketch", "plane": "xy", "entities": entities}


def round_section(radius, wall):
    """The sketch of a round tube about the origin."""
    return {"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, 0]},
        {"id": "c2", "type": "circle", "center": "p1", "radius": radius},
        {"id": "c3", "type": "circle", "center": "p1", "radius": radius - wall}]}


def beam_section(width, depth, flange, web, across=False):
    """The sketch of an I beam about the origin: its web along y, or along x
    with `across`."""
    b, h, w, i = width / 2.0, depth / 2.0, web / 2.0, depth / 2.0 - flange
    corners = [[-b, -h], [b, -h], [b, -i], [w, -i], [w, i], [b, i],
               [b, h], [-b, h], [-b, i], [-w, i], [-w, -i], [-b, -i]]
    n = len(corners)
    entities = [{"id": f"p{k + 1}", "type": "point", "at": [y, x] if across else [x, y]}
                for k, (x, y) in enumerate(corners)]
    entities += [{"id": f"c{n + k + 1}", "type": "line", "start": f"p{k + 1}", "end": f"p{(k + 1) % n + 1}"}
                 for k in range(n)]
    return {"type": "sketch", "plane": "xy", "entities": entities}


class Frame:
    """A document of the session, new or opened."""

    def __init__(self, server, path=None):
        self.server = server
        opened = (server.tool("document_open", {"path": path}) if path
                  else server.tool("document_create", {}))
        self.document = opened["document"]

    def run(self, command):
        """A command's result; no feature of the design may fail by it."""
        try:
            answer = native(self.server.command(self.document, command)["result"])
        except McpError as error:
            fail(f"{command}: {error}")
        self.sound(command["cmd"])
        return answer

    def refused(self, command, words):
        """A command refused with these words."""
        try:
            self.server.command(self.document, command)
        except McpError as error:
            check(words in str(error), f"{command}: “{words}” is not in: {error}")
            return
        fail(f"{command}: not refused")

    def ask(self, query):
        try:
            return native(self.server.query(self.document, query))
        except McpError as error:
            return fail(f"{query}: {error}")

    def sound(self, what):
        """Every feature evaluates."""
        for feature in self.ask({"query": "timeline"})["features"]:
            check(feature["status"] == "ok", f"{what}: {feature}")

    def section(self, definition):
        """A tube's section: its sketch and the region inside its outline."""
        sketch = self.run({"cmd": "add_feature", "def": definition})["uid"]
        regions = [r["region"] for r in self.ask({"query": "profiles", "sketch": sketch}) if r["outline"]]
        check(len(regions) == 1, f"the outline of {sketch}: {regions}")
        return {"section": {"sketch": sketch, "region": regions[0]}}

    def members(self, part, lines, corners="none"):
        """A tube along each line (two points in the design), as drawn or its
        corners treated."""
        sketch = self.run({"cmd": "sketch3d.create"})["uid"]
        curves = []
        for start, end in lines:
            made = self.run({"cmd": "sketch3d.add_line", "sketch": sketch, "start": start, "end": end})["made"]
            curves.append({"sketch": sketch, "curve": made[0] if isinstance(made, list) else made})
        placed = self.run({"cmd": "build_place", "part": part, "lines": {"curves": curves, "corners": corners}})
        members = placed["members"]
        check(len(members) == len(lines), f"a member on each line: {placed}")
        return members

    def placed(self):
        """Every body where the design places it: volume, box, place."""
        return self.ask({"query": "instances", "properties": True})

    def bodies(self):
        """The bodies as placed, by their uids and by their components."""
        placed = self.placed()
        return {**{b["component"]: b for b in placed}, **{b["body"]: b for b in placed}}

    def path(self, body):
        """A placed body's occurrence as the Build commands take it: from the
        component they work in, not from the root."""
        host = [o for o in self.ask({"query": "build_host"})["path"].split("/") if o]
        path = body["path"]
        check(path[:len(host)] == host, f"{path} is not in the component of {host}")
        return "/".join(path[len(host):])

    def faces(self, body, surface):
        """A body's faces of a surface type, as the design places them: what
        the `faces` query gives, `origin` and `axis` or `normal` moved."""
        rows = body["transform"]

        def placed(vector, point):
            return [sum(rows[i][k] * vector[k] for k in range(3)) + (rows[i][3] if point else 0.0)
                    for i in range(3)]

        out = []
        for face in self.ask({"query": "faces", "body": body["body"], "geometry": True, "surface": surface})["faces"]:
            face["origin"] = placed(face["origin"], True)
            for key in ("axis", "normal"):
                if key in face:
                    face[key] = placed(face[key], False)
            out.append(face)
        return out

    def distance(self, a, b):
        """The least distance between two bodies as placed."""
        def side(body):
            path = "/".join(body["path"])
            return {"body": body["body"], "occurrence": path} if path else {"body": body["body"]}
        return self.ask({"query": "measure", "a": side(a), "b": side(b)})["between"]["distance"]

    def overlaps(self):
        """The pairs of bodies that run into each other: the threaded joints
        and the others."""
        pairs = self.ask({"query": "interference"})["pairs"]
        return ([p for p in pairs if p["kind"] == "thread"], [p for p in pairs if p["kind"] != "thread"])

    def cut_row(self, member):
        """A member's row of the Cut List."""
        rows = [r for r in self.ask({"query": "build_cut_list"})["rows"] if member in r["components"]]
        check(len(rows) == 1, f"a row of {member}: {rows}")
        return rows[0]

    def save(self, path):
        self.server.tool("document_save", {"document": self.document, "path": path, "overwrite": True})

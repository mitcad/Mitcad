# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model/src/cam core/model-cam/src/cam
# check-all sources: core/cam/src/ops core/cam/src/stock.rs core/sketch/src/text.rs core/sketch/src/text_overlap.rs
# check-all sources: core/sketch/src/regions.rs geometry/src/text.cpp geometry/src/sketch_ref.cpp
"""A Pocket round raised text on a recessed plaque, made with MitCad's own
Text in the default font, on the geometry kernel (mitcad#5770, the
follow-up of mitcad#5747, whose report showed Pocket passes across the
fork of a raised y).

The plaque: a 72 x 40 block from z -4 to 2.5 (F1), a 64 x 32 recess from
(4, 4) down to z 0 (its floor F2:bottom), a round opening of 4 mm through
it at (8.5, 20) left of the text, and "Lyziko" in the default font (the
bundled Droid Sans, no font given), 16 mm high, its baseline from
(14, 12) on the floor, every letter's ink raised 2.5 mm and joined: flush
with the plaque's top. The y has its curved tail and its fork, the i its
dot, the o a round opening (its counter, floor of its own).

1. Where the y's outline comes from, stage by stage (the question
   mitcad#5747 left open: does the y reach Pocket as overlapping islands?):
   - the font: the font file's own y (read here from the bundled file) is
     one contour;
   - the text: the sketch's profiles are the font's contours, one region of
     ink per contour (the y one region bounded by its one contour, of the
     contour's exact area), the o's counter a region of its own, no curves
     crossing;
   - the extrude: the floor's boundary edges beside the y chain into one
     closed loop whose ends all lie on the font's outline, and the whole
     floor into one loop per outline (the recess, the opening, each
     letter's, the counter);
   - the CAM outlines (`cam_face_loops`, `outline::chains`,
     `outline::regions`): the y's top face is one closed outline, and the
     floor gives two regions (the floor round the letters and the
     counter), so every letter is an island.
2. Three Pockets of the floor in Setup 1, without Stock Contours, so that
   each cuts over the floor's round opening (mitcad#7120) and says so, while
   the letters, which stand above the floor, stay islands: a 1 mm end mill
   (stepover 0.4, no stock to leave), a 2 mm one with Order by Depth
   (stepover 0.8, 0.2 mm on the walls) and a 3 mm one (stepover 1.5).
   Each generates; every feed move below the top keeps the tool's radius plus the stock to leave
   (less 0.02 mm) from every letter as the font draws it and from the
   walls, and none runs inside a letter; the cuts at the floor clear the
   opening's middle; no rapid runs sideways below the top; Order by Depth
   cuts level by level. The posted program has the preview's points and no
   others.
3. Simulate (`cam_simulate` on a 0.05 mm grid with the plaque): no rapid
   cuts, no gouge; every node inside a letter (0.06 mm from its outline)
   is uncut, the y's arm beside the fork too; every node of the floor the
   1 mm tool fits (its radius from every outline) is cut down to the
   floor, the middle of the y's fork and of the o's counter and the whole
   round opening too.
4. The post with the gate on (`cam_post` with `check`): written, not
   held.
5. A refused case: a Pocket of the o's counter (its sketch profile) with a
   6 mm end mill, which does not fit it, fails in words; it has no moves,
   the post of the setup is refused and Simulate too, so no program is
   issued; the other three alone post as before.

  python3 cam-pocket-text-plaque-test.py --cli <mitcad-cli> --font <DroidSans.ttf> --work <folder>
"""

import argparse
import bisect
import json
import math
import os
import queue
import re
import struct
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(900)
PROTOCOL = "2025-11-25"

TEXT = "Lyziko"
HEIGHT = 16.0  # mm, the text's height (its em)
BASELINE = [14.0, 12.0]
RECESS = ((4.0, 4.0), (68.0, 36.0))  # the recess in the plaque's x and y
FLOOR_Z = 0.0  # the floor in the model
TOP_Z = 2.5  # the plaque's and the letters' top in the model
OPENING = ((8.5, 20.0), 2.0)  # the round opening: centre and radius
Y_GLYPH = 1  # the y is the text's second character

# How much nearer than the tool's radius plus the stock to leave a cut may
# come to an outline as the font draws it: the engine's own 0.01 mm and
# the CAM outlines' and the arcs' lines.
CLEAR_TOLERANCE = 0.02
# Simulate's grid and how far inside a letter or the reachable floor a
# node is read.
GRID = 0.05
INSIDE = 0.06
# A posted coordinate against the preview's (the post's three decimals).
POSTED = 1.5e-3
# Ends of edges that are one vertex (mm).
VERTEX = 1e-5
# A boundary vertex on the font's outline (mm).
ON_OUTLINE = 1e-3

BODY = "F1.b0"
SETUP = "Setup 1"
# Name, tool, stepover, stock to leave, step down, Order by Depth.
POCKETS = [
    ("Lettering 1 mm", 1, 0.4, 0.0, 1.25, False),
    ("Lettering 2 mm by depth", 2, 0.8, 0.2, 1.0, True),
    ("Lettering 3 mm", 3, 1.5, 0.0, 2.5, False),
]
TOOLS = {1: 1.0, 2: 2.0, 3: 3.0, 4: 6.0}
REFUSED = "Counter 6 mm"
# The note of a Pocket that cuts over a picked face's holes (mitcad#7120).
CUT_OVER = ("Holes in the floor are cleared over: nothing may stand in them, no clamping screw "
            "either.")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


# --- The font file ---------------------------------------------------------


class Font:
    """The glyph outlines of a TrueType font file: its `glyf` contours as
    lines and quadratic Bezier pieces, in font units."""

    def __init__(self, path):
        with open(path, "rb") as f:
            self.data = f.read()
        count = struct.unpack(">H", self.data[4:6])[0]
        self.tables = {}
        for i in range(count):
            record = self.data[12 + 16 * i: 28 + 16 * i]
            _, offset, length = struct.unpack(">III", record[4:])
            self.tables[record[:4].decode("latin1")] = (offset, length)
        head = self.tables["head"][0]
        self.units_per_em = struct.unpack(">H", self.data[head + 18: head + 20])[0]
        self.long_loca = struct.unpack(">h", self.data[head + 50: head + 52])[0] != 0

    def glyph_id(self, char):
        data, at = self.data, self.tables["cmap"][0]
        for i in range(struct.unpack(">H", data[at + 2: at + 4])[0]):
            _, _, offset = struct.unpack(">HHI", data[at + 4 + 8 * i: at + 12 + 8 * i])
            sub = at + offset
            if struct.unpack(">H", data[sub: sub + 2])[0] != 4:
                continue
            twice = struct.unpack(">H", data[sub + 6: sub + 8])[0]
            n = twice // 2
            ends = struct.unpack(f">{n}H", data[sub + 14: sub + 14 + twice])
            starts = struct.unpack(f">{n}H", data[sub + 16 + twice: sub + 16 + 2 * twice])
            deltas = struct.unpack(f">{n}h", data[sub + 16 + 2 * twice: sub + 16 + 3 * twice])
            ranges_at = sub + 16 + 3 * twice
            ranges = struct.unpack(f">{n}H", data[ranges_at: ranges_at + twice])
            c = ord(char)
            for k in range(n):
                if starts[k] <= c <= ends[k]:
                    if ranges[k] == 0:
                        return (c + deltas[k]) & 0xFFFF
                    address = ranges_at + 2 * k + ranges[k] + 2 * (c - starts[k])
                    g = struct.unpack(">H", data[address: address + 2])[0]
                    return (g + deltas[k]) & 0xFFFF if g else 0
        sys.exit(f"FAIL: the font has no {char!r}")

    def contours(self, char):
        """The character's contours, each a list of pieces: ((x, y), (x, y))
        lines and ((x, y), (x, y), (x, y)) quadratic curves."""
        data, gid = self.data, self.glyph_id(char)
        loca = self.tables["loca"][0]
        if self.long_loca:
            a, b = struct.unpack(">II", data[loca + 4 * gid: loca + 4 * gid + 8])
        else:
            a, b = (2 * v for v in struct.unpack(">HH", data[loca + 2 * gid: loca + 2 * gid + 4]))
        if a == b:
            return []
        g = self.tables["glyf"][0] + a
        n = struct.unpack(">h", data[g: g + 2])[0]
        check(n >= 0, f"{char!r} is a composite glyph, which this test does not read")
        ends = struct.unpack(f">{n}H", data[g + 10: g + 10 + 2 * n])
        instructions = struct.unpack(">H", data[g + 10 + 2 * n: g + 12 + 2 * n])[0]
        p = g + 12 + 2 * n + instructions
        total = ends[-1] + 1
        flags = []
        while len(flags) < total:
            flag = data[p]
            p += 1
            flags.append(flag)
            if flag & 8:
                flags.extend([flag] * data[p])
                p += 1
        coordinates = []
        for short, same in ((2, 16), (4, 32)):
            values, v = [], 0
            for flag in flags[:total]:
                if flag & short:
                    v += data[p] if flag & same else -data[p]
                    p += 1
                elif not flag & same:
                    v += struct.unpack(">h", data[p: p + 2])[0]
                    p += 2
                values.append(v)
            coordinates.append(values)
        out, start = [], 0
        for end in ends:
            points = [(coordinates[0][i], coordinates[1][i], flags[i] & 1)
                      for i in range(start, end + 1)]
            out.append(pieces(points))
            start = end + 1
        return out


def midpoint(a, b):
    return ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0)


def pieces(points):
    """A TrueType contour's points (x, y, on the curve) as pieces, the
    on-curve points between two off-curve ones put in."""
    first = next((i for i, p in enumerate(points) if p[2]), None)
    if first is None:
        start = midpoint(points[0], points[1])
        points = points[1:] + points[:1]
        sequence = [(start[0], start[1], 1)] + points + [(start[0], start[1], 1)]
    else:
        sequence = points[first:] + points[:first] + [points[first]]
    out, at, control = [], sequence[0][:2], None
    for x, y, on in sequence[1:]:
        if on:
            out.append((at, (x, y)) if control is None else (at, control, (x, y)))
            at, control = (x, y), None
        elif control is None:
            control = (x, y)
        else:
            joint = midpoint(control, (x, y))
            out.append((at, control, joint))
            at, control = joint, (x, y)
    return out


def cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


def contour_area(contour):
    """The exact signed area of a contour of lines and quadratic pieces
    (counter-clockwise positive)."""
    area = 0.0
    for piece in contour:
        a, c = piece[0], piece[-1]
        area += cross(a, c) / 2.0
        if len(piece) == 3:
            b = piece[1]
            area += cross((b[0] - a[0], b[1] - a[1]), (c[0] - a[0], c[1] - a[1])) / 3.0
    return area


def piece_point(piece, t):
    if len(piece) == 2:
        (a, b) = piece
        return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
    a, b, c = piece
    u = 1.0 - t
    return (u * u * a[0] + 2 * u * t * b[0] + t * t * c[0],
            u * u * a[1] + 2 * u * t * b[1] + t * t * c[1])


def contour_box(contour):
    """The contour's tight box: its pieces' ends and the extremes of its
    curves."""
    xs, ys = [], []
    for piece in contour:
        ts = [0.0, 1.0]
        if len(piece) == 3:
            for k in range(2):
                d = piece[0][k] - 2 * piece[1][k] + piece[2][k]
                if abs(d) > 1e-12:
                    t = (piece[0][k] - piece[1][k]) / d
                    if 0.0 < t < 1.0:
                        ts.append(t)
        for t in ts:
            x, y = piece_point(piece, t)
            xs.append(x)
            ys.append(y)
    return (min(xs), min(ys)), (max(xs), max(ys))


def dense(contour, steps=8):
    """The contour as a closed polygon, its curves in `steps` lines each
    (eight: within 0.002 mm of these letters' curves)."""
    out = []
    for piece in contour:
        n = 1 if len(piece) == 2 else steps
        for i in range(n):
            out.append(piece_point(piece, i / n))
    return out


# --- Plane geometry --------------------------------------------------------


def seg_point_distance(a, b, p):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length2 = dx * dx + dy * dy
    t = 0.0 if length2 == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2))
    return math.hypot(a[0] + t * dx - p[0], a[1] + t * dy - p[1])


def segments_cross(a, b, c, d):
    def side(p, q, r):
        return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    s1, s2 = side(a, b, c), side(a, b, d)
    s3, s4 = side(c, d, a), side(c, d, b)
    return ((s1 > 0) != (s2 > 0)) and ((s3 > 0) != (s4 > 0)) and s1 != 0 and s2 != 0 \
        and s3 != 0 and s4 != 0


def seg_seg_distance(a, b, c, d):
    if segments_cross(a, b, c, d):
        return 0.0
    return min(seg_point_distance(c, d, a), seg_point_distance(c, d, b),
               seg_point_distance(a, b, c), seg_point_distance(a, b, d))


class Ink:
    """Where each letter's ink is: for every row 0.005 mm apart, where its
    outlines cross the row, sorted; a point is in the ink when an odd
    number of them lie to its right (the counters are no ink)."""

    STEP = 0.005

    def __init__(self, letters):
        self.glyphs = {}
        for glyph, polygons in letters.items():
            xs = [p[0] for polygon in polygons for p in polygon]
            ys = [p[1] for polygon in polygons for p in polygon]
            j0 = math.floor(min(ys) / self.STEP)
            rows = [[] for _ in range(math.ceil(max(ys) / self.STEP) - j0 + 1)]
            for polygon in polygons:
                n = len(polygon)
                for i in range(n):
                    a, b = polygon[i], polygon[(i + 1) % n]
                    if a[1] == b[1]:
                        continue
                    low, high = min(a[1], b[1]), max(a[1], b[1])
                    for j in range(math.ceil(low / self.STEP), math.ceil(high / self.STEP)):
                        y = j * self.STEP
                        if low <= y < high:
                            rows[j - j0].append(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]))
            for row in rows:
                row.sort()
            self.glyphs[glyph] = (j0, rows, (min(xs), min(ys), max(xs), max(ys)))

    def at(self, p):
        """The glyph whose ink `p` is in, or None."""
        j = round(p[1] / self.STEP)
        for glyph, (j0, rows, box) in self.glyphs.items():
            if not (box[0] <= p[0] <= box[2] and box[1] - self.STEP <= p[1] <= box[3] + self.STEP):
                continue
            k = j - j0
            if 0 <= k < len(rows):
                row = rows[k]
                if (len(row) - bisect.bisect_right(row, p[0])) % 2 == 1:
                    return glyph
        return None


class Walls:
    """Every outline the floor's pocket keeps clear of, in work X and Y:
    the letters as the font draws them and the recess's sides; segments in
    a hash of 1 mm cells. The round opening is none: it is cut over."""

    CELL = 1.0

    def __init__(self, letters, opening, recess):
        self.ink = Ink(letters)
        self.opening = opening  # (centre, radius)
        self.recess = recess  # ((x0, y0), (x1, y1))
        self.cells = {}
        self.segments = []
        for polygons in letters.values():
            for polygon in polygons:
                for i in range(len(polygon)):
                    self.add(polygon[i], polygon[(i + 1) % len(polygon)])

    def key(self, x, y):
        return (math.floor(x / self.CELL), math.floor(y / self.CELL))

    def add(self, a, b):
        index = len(self.segments)
        self.segments.append((a, b))
        i0, j0 = self.key(min(a[0], b[0]), min(a[1], b[1]))
        i1, j1 = self.key(max(a[0], b[0]), max(a[1], b[1]))
        for i in range(i0, i1 + 1):
            for j in range(j0, j1 + 1):
                self.cells.setdefault((i, j), []).append(index)

    def near(self, lo, hi, reach):
        i0, j0 = self.key(lo[0] - reach, lo[1] - reach)
        i1, j1 = self.key(hi[0] + reach, hi[1] + reach)
        found = set()
        for i in range(i0, i1 + 1):
            for j in range(j0, j1 + 1):
                found.update(self.cells.get((i, j), ()))
        return [self.segments[k] for k in found]

    def letter_at(self, p):
        """The glyph whose ink `p` is in, or None."""
        return self.ink.at(p)

    def distance(self, a, b, reach):
        """The segment's distance from every outline, up to `reach`."""
        lo = (min(a[0], b[0]), min(a[1], b[1]))
        hi = (max(a[0], b[0]), max(a[1], b[1]))
        best = reach
        for c, d in self.near(lo, hi, reach):
            best = min(best, seg_seg_distance(a, b, c, d))
        (x0, y0), (x1, y1) = self.recess
        for p in (a, b):
            best = min(best, p[0] - x0, x1 - p[0], p[1] - y0, y1 - p[1])
        return best

    def in_opening(self, p):
        (cx, cy), radius = self.opening
        return math.hypot(p[0] - cx, p[1] - cy) < radius

    def in_recess(self, p):
        (x0, y0), (x1, y1) = self.recess
        return x0 < p[0] < x1 and y0 < p[1] < y1


# --- The session -------------------------------------------------------------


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
                                    "clientInfo": {"name": "mitcad-cam-pocket-text-plaque-test",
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
            sys.exit(f"FAIL: {method}: {str(response)[:2000]}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def call(self, name, arguments):
        """The tool's answer and whether it was an error."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return result.get("structuredContent", {}), bool(result.get("isError"))

    def tool(self, name, arguments):
        content, error = self.call(name, arguments)
        if error:
            sys.exit(f"FAIL: {name} {json.dumps(arguments)[:400]}: {str(content)[:2000]}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def parsed(result):
    return json.loads(result) if isinstance(result, str) else result


class Design:
    """A new design in a session."""

    def __init__(self, session):
        self.session = session
        self.document = session.tool("document_create", {})["document"]

    def query(self, request):
        return parsed(self.session.tool("model_query",
                                        {"document": self.document, "query": request})["result"])

    def command(self, command):
        return parsed(self.session.tool("model_command",
                                        {"document": self.document, "command": command})["result"])

    def refused_query(self, request):
        """The words a refused query gives; FAIL when it is answered."""
        content, error = self.session.call("model_query",
                                           {"document": self.document, "query": request})
        check(error, f"{request['query']} was answered: {str(content)[:600]}")
        return str(content.get("error", content))


# --- The plaque ----------------------------------------------------------


def box(origin_z, corner, size, height, operation):
    definition = {"type": "box",
                  "plane": {"type": "fixed", "origin": [0, 0, origin_z], "normal": [0, 0, 1],
                            "x_axis": [1, 0, 0]},
                  "corner": corner, "length": size[0], "width": size[1], "height": height,
                  "operation": operation}
    if operation != "new_body":
        definition["participants"] = [BODY]
    return {"cmd": "add_feature", "def": definition}


def build(design):
    """The plaque, the text and its letters raised; the text sketch's uid,
    the text's id, its profiles and the extrude's uid."""
    design.command(box(-4.0, [0, 0], (72.0, 40.0), 6.5, "new_body"))
    (x0, y0), (x1, y1) = RECESS
    design.command(box(FLOOR_Z, [x0, y0], (x1 - x0, y1 - y0), 3.0, "cut"))
    (cx, cy), radius = OPENING
    design.command({"cmd": "add_feature", "def": {
        "type": "cylinder",
        "plane": {"type": "fixed", "origin": [0, 0, -5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "center": [cx, cy], "diameter": 2 * radius, "height": 10, "operation": "cut",
        "participants": [BODY]}})
    sketch = design.command({"cmd": "sketch.create", "plane": "xy"})["uid"]
    added = design.command({"cmd": "sketch.add_text", "sketch": sketch, "text": TEXT,
                            "at": BASELINE, "height": HEIGHT})
    texts = added.get("texts") or []
    check(len(texts) == 1, f"sketch.add_text: {added}")
    text = texts[0]
    profiles = design.query({"query": "profiles", "sketch": sketch, "measures": True})
    if isinstance(profiles, dict):
        profiles = profiles.get("profiles", profiles.get("regions", []))
    ink = [p["region"] for p in profiles if p.get("outline")]
    extrude = design.command({"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": sketch, "region": r} for r in ink],
        "extent": {"type": "distance", "distance": TOP_Z - FLOOR_Z}, "operation": "join"}})["uid"]
    feature = design.query({"query": "feature", "uid": extrude})
    check(feature.get("status", "ok") == "ok", f"the letters' extrude: {str(feature)[:600]}")
    return sketch, text, profiles, extrude


def machine():
    tools = []
    for number, diameter in TOOLS.items():
        tools.append({"number": number, "name": f"{diameter:g} mm flat end mill",
                      "shape": {"kind": "flat"}, "diameter": diameter,
                      "flute_length": max(4.0, 3 * diameter), "length": 25,
                      "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 150}})
    return {"cmd": "cam_machine_put", "machine": {
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": tools}}}


def to_work(frame, p):
    d = [p[k] - frame["origin"][k] for k in range(3)]
    return [sum(d[k] * frame[axis][k] for k in range(3)) for axis in ("x", "y", "z")]


def split_name(edge):
    """The two face names of an edge's name `E{a|b}`."""
    if not (edge.startswith("E{") and edge.endswith("}")):
        return []
    inner, parts, depth, at = edge[2:-1], [], 0, 0
    for i, ch in enumerate(inner):
        if ch in "({[":
            depth += 1
        elif ch in ")}]":
            depth -= 1
        elif ch == "|" and depth == 0:
            parts.append(inner[at:i])
            at = i + 1
    parts.append(inner[at:])
    return parts


def loops_of(ends):
    """Edges given by their two ends chained end to end: the loops, each
    `(closed, edge indices)`; closed when each of its vertices has two
    edge ends."""
    vertices = []
    ends_at = []

    def vertex(p):
        for k, q in enumerate(vertices):
            if math.dist(p, q) <= VERTEX:
                return k
        vertices.append(p)
        return len(vertices) - 1

    for a, b in ends:
        ends_at.append((vertex(a), vertex(b)))
    parent = list(range(len(ends)))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    by_vertex = {}
    for e, (va, vb) in enumerate(ends_at):
        by_vertex.setdefault(va, []).append(e)
        by_vertex.setdefault(vb, []).append(e)
    for edges in by_vertex.values():
        for e in edges[1:]:
            parent[find(e)] = find(edges[0])
    groups = {}
    for e in range(len(ends)):
        groups.setdefault(find(e), []).append(e)
    out = []
    for edges in groups.values():
        used = {}
        for e in edges:
            for v in ends_at[e]:
                used[v] = used.get(v, 0) + 1
        out.append((all(n == 2 for n in used.values()), edges))
    return out


# --- 1. Where the y's outline comes from ----------------------------------


def stage_font(font):
    contours = {k: font.contours(ch) for k, ch in enumerate(TEXT)}
    y = contours[Y_GLYPH]
    check(len(y) == 1, f"the font's y has {len(y)} contours")
    print(f"ok   the font: the y is one contour of {len(y[0])} pieces "
          f"(lines and quadratic curves), {abs(contour_area(y[0])):.1f} square font units")
    return contours


def stage_text(contours, text, profiles, scale):
    """The sketch's regions are the font's contours, one each."""
    check(not any(p.get("curves_cross") for p in profiles),
          f"the text's closed curves cross: {profiles}")
    by_region = {p["region"]: p for p in profiles}
    expected = {}
    for k, glyph in contours.items():
        areas = [contour_area(c) for c in glyph]
        for j, area in enumerate(areas):
            # TrueType draws ink clockwise and counters counter-clockwise.
            if area < 0:
                holes = sum(a for i, a in enumerate(areas) if a > 0 and i != j)
                expected[f"r{{{text}.g{k}.c{j}}}"] = ((-area - holes) * scale * scale, True)
            else:
                expected[f"r{{{text}.g{k}.c{j}}}"] = (area * scale * scale, False)
    check(sorted(by_region) == sorted(expected),
          f"the text's regions: {sorted(by_region)}, the font's contours give {sorted(expected)}")
    for region, (area, ink) in expected.items():
        found = by_region[region]
        check(bool(found.get("outline")) == ink,
              f"{region}: outline {found.get('outline')}, the font's {'ink' if ink else 'counter'}")
        check(abs(found["area"] - area) <= 1e-6 * area + 1e-9,
              f"{region}: {found['area']:.9f} mm2, the font's contour {area:.9f} mm2")
    y = f"r{{{text}.g{Y_GLYPH}.c0}}"
    print(f"ok   the text: {len(expected)} regions, one per contour of the font, of their exact "
          f"areas; the y one region {y} of {by_region[y]['area']:.4f} mm2; no curves cross")


def placements(contours, top_faces, text):
    """Each glyph's font units placed in the model (x0, y0, scale) by its
    first ink contour's top face's box."""
    out = {}
    scales = []
    for k, glyph in contours.items():
        j = next(i for i, c in enumerate(glyph) if contour_area(c) < 0)
        face = top_faces.get(f"{text}.g{k}.c{j}")
        check(face is not None, f"no top face of {text}.g{k}.c{j}: {sorted(top_faces)}")
        (gx0, gy0), (gx1, gy1) = contour_box(glyph[j])
        lo, hi = face["bbox"]["min"], face["bbox"]["max"]
        s = (hi[0] - lo[0]) / (gx1 - gx0)
        check(abs((hi[1] - lo[1]) / (gy1 - gy0) - s) <= 1e-5 * s,
              f"glyph {k}'s top face's box {lo} {hi} is not the font's contour's scaled")
        scales.append(s)
        out[k] = (lo[0] - gx0 * s, lo[1] - gy0 * s, s)
    check(max(scales) - min(scales) <= 1e-6 * max(scales), f"the letters' scales: {scales}")
    return out


def placed(placement, p):
    x0, y0, s = placement
    return (x0 + p[0] * s, y0 + p[1] * s)


def stage_extrude(design, contours, text, place, floor_names):
    """The floor's boundary: one closed loop per outline, the y's on the
    font's outline."""
    edges = design.query({"query": "edges", "body": BODY, "geometry": True, "most": 100000})
    if isinstance(edges, dict):
        edges = edges.get("edges", [])
    floor_edges = []
    letters = {}
    pattern = re.compile(r":side\(" + re.escape(text) + r"\.g(\d+)\.c(\d+)")
    for edge in edges:
        faces = split_name(edge.get("name", ""))
        if len(faces) != 2 or not any(f in floor_names for f in faces):
            continue
        ends = (tuple(edge["start"]), tuple(edge["end"]))
        floor_edges.append(ends)
        other = faces[1] if faces[0] in floor_names else faces[0]
        found = pattern.search(other)
        if found:
            letters.setdefault((int(found.group(1)), int(found.group(2))), []).append(ends)
    loops = loops_of(floor_edges)
    outlines = sum(len(c) for c in contours.values())
    check(all(closed for closed, _ in loops) and len(loops) == outlines + 2,
          f"the floor's boundary: {len(loops)} loops ({sum(1 for c, _ in loops if not c)} open), "
          f"not one per letter outline ({outlines}), the recess and the opening")
    y = [(k, v) for k, v in letters.items() if k[0] == Y_GLYPH]
    check(len(y) == 1, f"the y's outlines on the floor: {[k for k, _ in y]}")
    y_edges = y[0][1]
    y_loops = loops_of(y_edges)
    check(len(y_loops) == 1 and y_loops[0][0],
          f"the y's edges on the floor make {len(y_loops)} loops, closed: "
          f"{[c for c, _ in y_loops]}")
    outline = [placed(place[Y_GLYPH], p) for p in dense(contours[Y_GLYPH][0], 256)]
    farthest = 0.0
    for a, b in y_edges:
        for p in (a, b):
            check(abs(p[2] - FLOOR_Z) <= 1e-6, f"a y edge's end off the floor: {p}")
            d = min(seg_point_distance(outline[i], outline[(i + 1) % len(outline)], p[:2])
                    for i in range(len(outline)))
            farthest = max(farthest, d)
    check(farthest <= ON_OUTLINE, f"a y edge's end {farthest:.6f} mm off the font's outline")
    print(f"ok   the extrude: the floor's boundary is {len(loops)} closed loops (each letter "
          f"outline, the recess, the opening); the y's {len(y_edges)} edges make one closed "
          f"loop, every end on the font's outline (within {farthest * 1000:.4f} um)")


def outlines(design, side, faces):
    answer = design.query({"query": "cam_contour_outlines", "setup": SETUP, "changes": {
        "kind": {"type": "contour", "side": side}, "tool": 1,
        "inputs": [{"kind": "face", "body": BODY, "face": f} for f in faces]}})
    check(not answer.get("error"), f"cam_contour_outlines of {faces}: {answer}")
    return answer.get("outlines", [])


def stage_cam(design, y_top, floor_names):
    found = outlines(design, "outside", [y_top])
    check(len(found) == 1 and found[0].get("closed"),
          f"the y's top face as CAM outlines: {found}")
    floor = outlines(design, "inside", floor_names)
    check(len(floor) == 2 and all(o.get("closed") for o in floor),
          f"the floor as CAM regions: {floor}")
    print("ok   the CAM outlines: the y's top face is one closed outline; the floor is two "
          "regions (round the letters, and the o's counter), every letter an island")


# --- 2. The Pockets ---------------------------------------------------------


def pocket(name, tool, stepover, stock, step_down, by_depth, inputs):
    return {"name": name, "kind": {"type": "pocket"}, "tool": tool, "inputs": inputs,
            "depths": {"step_down": step_down}, "stepover": stepover,
            "stock_to_leave": stock, "entry": {"kind": "plunge"},
            "order_by_depth": by_depth}


def moves_of(operation):
    """(kind, from, to, arc centre, ccw) of each move after the first."""
    out, at = [], None
    for m in operation["toolpath"]["moves"]:
        to = m["to"]
        if at is not None:
            out.append((m["kind"], at, to, m.get("center"), m.get("ccw")))
        at = to
    return out


def pieces_of(move):
    """A move as lines: an arc within 0.1 um."""
    kind, a, b, centre, ccw = move
    if kind != "arc" or centre is None:
        return [(a, b)]
    radius = math.hypot(a[0] - centre[0], a[1] - centre[1])
    start = math.atan2(a[1] - centre[1], a[0] - centre[0])
    end = math.atan2(b[1] - centre[1], b[0] - centre[0])
    sweep = end - start
    if ccw:
        while sweep <= 0:
            sweep += 2 * math.pi
    else:
        while sweep >= 0:
            sweep -= 2 * math.pi
    if radius <= 1e-9:
        return [(a, b)]
    step = 2 * math.acos(max(-1.0, 1 - 1e-4 / radius))
    n = max(1, math.ceil(abs(sweep) / max(step, 1e-6)))
    points = []
    for i in range(n + 1):
        t = start + sweep * i / n
        z = a[2] + (b[2] - a[2]) * i / n
        points.append([centre[0] + radius * math.cos(t), centre[1] + radius * math.sin(t), z])
    points[-1] = list(b)
    return list(zip(points, points[1:]))


def check_toolpath(name, operation, walls, radius, stock, floor):
    """Every feed below the top keeps clear; no rapid sideways below it; the
    cuts at the floor clear the middle of the round opening."""
    limit = radius + stock - CLEAR_TOLERANCE
    feeds = 0
    nearest = math.inf
    middle = math.inf  # from the opening's middle to a cut at the floor
    for move in moves_of(operation):
        kind, a, b = move[0], move[1], move[2]
        sideways = math.hypot(b[0] - a[0], b[1] - a[1]) > 1e-9
        if kind == "rapid":
            check(not sideways or (a[2] >= -1e-6 and b[2] >= -1e-6),
                  f"{name}: a rapid below the top from {a} to {b}")
            check(b[2] >= -1e-6, f"{name}: a rapid down into the stock to {b}")
            continue
        check(min(a[2], b[2]) >= floor - 1e-6, f"{name}: a cut below the floor at {a} {b}")
        if max(a[2], b[2]) >= -1e-6:
            continue
        feeds += 1
        for p, q in pieces_of(move):
            d = walls.distance(p, q, limit + 0.05)
            nearest = min(nearest, d)
            check(d >= limit, f"{name}: a cut from ({p[0]:.4f}, {p[1]:.4f}, {p[2]:.4f}) to "
                  f"({q[0]:.4f}, {q[1]:.4f}, {q[2]:.4f}) comes {d:.4f} mm from an outline, "
                  f"less than {limit:.4f}")
            glyph = walls.letter_at(p)
            check(glyph is None, f"{name}: a cut inside letter {glyph} of {TEXT!r} at {p}")
            check(walls.in_recess(p), f"{name}: a cut outside the floor at {p}")
            if max(p[2], q[2]) <= floor + 1e-3:
                middle = min(middle, seg_point_distance(p, q, walls.opening[0]))
    check(feeds > 100, f"{name}: only {feeds} cutting moves below the top")
    check(middle <= radius + CLEAR_TOLERANCE,
          f"{name}: the cuts at the floor come {middle:.4f} mm from the round opening's middle: "
          f"it is gone round, not cut over")
    return feeds, nearest


def check_by_depth(name, operation):
    """Order by Depth: the cutting levels never go back up."""
    levels = []
    for kind, a, b, _, _ in moves_of(operation):
        if kind != "rapid" and abs(a[2] - b[2]) <= 1e-9 and b[2] < -1e-6:
            if not levels or abs(levels[-1] - b[2]) > 1e-6:
                levels.append(b[2])
    check(len(levels) >= 3 and all(x >= y - 1e-9 for x, y in zip(levels, levels[1:])),
          f"{name}: its levels in the order cut: {levels}")
    return levels


def posted_sections(text, names):
    """Each operation's posted points (mode, [x, y, z]): the lines after its
    comment `(<name>)` up to the next operation's."""
    headers = {f"({name})": name for name in names}
    out = {name: [] for name in names}
    current, mode, at = None, 0, [0.0, 0.0, 0.0]
    for raw in text.splitlines():
        line = raw.strip()
        if line in headers:
            current = headers[line]
            continue
        if not line or line.startswith("(") or line.startswith(";"):
            continue
        moved = False
        for word in line.split():
            letter, value = word[:1].upper(), word[1:]
            try:
                number = float(value)
            except ValueError:
                continue
            if letter == "G" and number in (0.0, 1.0, 2.0, 3.0):
                mode = int(number)
            elif letter in "XYZ":
                at["XYZ".index(letter)] = number
                moved = True
        if moved and current is not None:
            out[current].append((mode, list(at)))
    return out


def bucketed(points):
    buckets = {}
    for p in points:
        key = tuple(round(v / POSTED) for v in p)
        buckets.setdefault(key, []).append(p)
    return buckets


def has(buckets, p):
    key = tuple(round(v / POSTED) for v in p)
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            for dz in (-1, 0, 1):
                for q in buckets.get((key[0] + dx, key[1] + dy, key[2] + dz), ()):
                    if all(abs(q[k] - p[k]) <= POSTED for k in range(3)):
                        return True
    return False


def check_post(text, operations):
    """The posted feed points are the preview's, and the preview's feeds
    are all posted; no rapid sideways below the top."""
    names = [o["name"] for o in operations]
    sections = posted_sections(text, names)
    for operation in operations:
        name = operation["name"]
        posted = sections[name]
        check(posted, f"nothing posted for {name}")
        preview = [m[2] for m in moves_of(operation) if m[0] != "rapid"]
        mine = bucketed(preview)
        feeds = [p for mode, p in posted if mode != 0]
        theirs = bucketed(feeds)
        for p in feeds:
            check(has(mine, p), f"{name}: a posted point not in the preview: {p}")
        for p in preview:
            check(has(theirs, p), f"{name}: a preview point not posted: {p}")
        previous = None
        for mode, p in posted:
            if mode == 0 and previous is not None \
                    and math.hypot(p[0] - previous[0], p[1] - previous[1]) > POSTED:
                check(p[2] >= -POSTED and previous[2] >= -POSTED,
                      f"{name}: a posted rapid below the top from {previous} to {p}")
            previous = p
    return {name: len(sections[name]) for name in names}


def motion(text):
    """The program's lines that move or cut, for comparing two posts."""
    return [line.strip() for line in text.splitlines()
            if line.strip() and not line.strip().startswith("(")
            and re.search(r"[XYZ]-?\d", line)]


# --- 3. Simulate ------------------------------------------------------------


def heights_of(simulated):
    grid = simulated["grid"]
    nx, ny = grid["nx"], grid["ny"]
    out = []
    runs = simulated["heights"]
    for i in range(0, len(runs), 2):
        out.extend([runs[i]] * runs[i + 1])
    check(len(out) == nx * ny, f"the heights cover {len(out)} nodes of {nx} x {ny}")
    return out


def node_height(simulated, heights, p):
    grid = simulated["grid"]
    i = round((p[0] - grid["origin"][0]) / grid["step"][0])
    j = round((p[1] - grid["origin"][1]) / grid["step"][1])
    check(0 <= i < grid["nx"] and 0 <= j < grid["ny"], f"{p} is off the grid")
    x = grid["origin"][0] + i * grid["step"][0]
    y = grid["origin"][1] + j * grid["step"][1]
    return heights[j * grid["nx"] + i] / 1000.0, (x, y)


def check_simulated(simulated, walls, floor, radius, probes):
    """No rapid cuts, no gouge; the letters uncut, the floor the smallest
    tool fits cut down to it; the named probes as they say."""
    check(not simulated.get("rapid_cuts"), f"Simulate's rapid cuts: {simulated.get('rapid_cuts')}")
    remaining = simulated.get("remaining")
    check(remaining is not None, f"Simulate has no remaining material: {sorted(simulated)}")
    check(not remaining.get("gouges") and remaining.get("gouge", 0.0) <= remaining["tolerance"],
          f"Simulate's gouges: {remaining.get('gouge')} at {remaining.get('gouges')}")
    heights = heights_of(simulated)
    grid = simulated["grid"]
    nx, ny = grid["nx"], grid["ny"]
    stride = max(1, round(0.25 / grid["step"][0]))
    letters, cleared, opened = {}, 0, 0
    for j in range(0, ny, stride):
        y = grid["origin"][1] + j * grid["step"][1]
        for i in range(0, nx, stride):
            x = grid["origin"][0] + i * grid["step"][0]
            p = (x, y)
            if not walls.in_recess(p):
                continue
            z = heights[j * nx + i] / 1000.0
            glyph = walls.letter_at(p)
            d = walls.distance(p, p, radius + INSIDE)
            if glyph is not None:
                if d >= INSIDE:
                    check(z >= -1e-3, f"Simulate cuts letter {TEXT[glyph]!r} to {z} at "
                          f"({x:.3f}, {y:.3f})")
                    letters[glyph] = letters.get(glyph, 0) + 1
            elif d >= radius + INSIDE:
                check(abs(z - floor) <= 0.01, f"the floor at ({x:.3f}, {y:.3f}) is at {z}, "
                      f"not cut down to {floor}")
                cleared += 1
                opened += walls.in_opening(p)
    check(len(letters) == len(TEXT) and cleared > 1000 and opened > 100,
          f"Simulate read {letters} nodes of the letters, {cleared} of the floor, {opened} of "
          "them over the round opening")
    for what, p, expected in probes:
        z, at = node_height(simulated, heights, p)
        check(abs(z - expected) <= 0.01,
              f"Simulate: {what} at ({at[0]:.3f}, {at[1]:.3f}) is at {z}, not {expected}")
    return letters, cleared


# --- The test ---------------------------------------------------------------


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--font", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    font = Font(args.font)
    contours = stage_font(font)

    session = Session(args.cli, work)
    design = Design(session)
    sketch, text, profiles, extrude = build(design)
    print(f"ok   the plaque built: the recess, the opening and {TEXT!r} raised "
          f"(sketch {sketch}, text {text}, extrude {extrude})")

    # The floor's faces (level with the floor, facing up) and the letters'
    # top faces, by their boxes.
    faces = design.query({"query": "faces", "body": BODY, "geometry": True,
                          "normal": [0, 0, 1], "normal_tolerance": 1e-6})
    if isinstance(faces, dict):
        faces = faces.get("faces", [])
    floor_names, top_faces = [], {}
    end = re.compile(r":end\(r\{(" + re.escape(text) + r"\.g\d+\.c\d+)\}\)$")
    for face in faces:
        box_z = (face["bbox"]["min"][2], face["bbox"]["max"][2])
        names = face.get("names", [])
        if all(abs(z - FLOOR_Z) <= 1e-6 for z in box_z):
            floor_names.extend(n for n in names if n not in floor_names)
        for name in names:
            found = end.search(name)
            if found and all(abs(z - TOP_Z) <= 1e-6 for z in box_z):
                top_faces[found.group(1)] = dict(face, name=name)
    check(floor_names, f"no floor face at z {FLOOR_Z}: {faces}")
    scale_font = HEIGHT / font.units_per_em
    place = placements(contours, top_faces, text)
    scale = place[Y_GLYPH][2]
    print(f"     the letters are {scale:.9f} mm per font unit (the height over the em: "
          f"{scale_font:.9f})")
    stage_text(contours, text, profiles, scale)
    stage_extrude(design, contours, text, place, floor_names)

    design.command(machine())
    design.command({"cmd": "cam_setup_add", "setup": {"machine": "router"}})
    setup = design.query({"query": "cam_setups"})["setups"][0]
    frame = setup["work"]
    floor = to_work(frame, [0, 0, FLOOR_Z])[2]
    # The work zero is the top of the bodies' bounding box, which carries the
    # kernel's 1e-7 mm tolerance; the checks below allow 1e-6 mm.
    check(abs(to_work(frame, [0, 0, TOP_Z])[2]) <= 1e-6, f"the work zero is not at the top: {frame}")
    stage_cam(design, top_faces[f"{text}.g{Y_GLYPH}.c0"]["name"], floor_names)

    # The outlines Pocket keeps clear of, in work X and Y.
    def work_xy(p):
        w = to_work(frame, [p[0], p[1], FLOOR_Z])
        return (w[0], w[1])

    letters = {k: [[work_xy(placed(place[k], p)) for p in dense(c)] for c in glyph]
               for k, glyph in contours.items()}
    (ox, oy), radius = OPENING
    (x0, y0), (x1, y1) = RECESS
    walls = Walls(letters, (work_xy((ox, oy)), radius), (work_xy((x0, y0)), work_xy((x1, y1))))

    # 2. The Pockets.
    inputs = [{"kind": "face", "body": BODY, "face": f} for f in floor_names]
    ids = {}
    for name, tool, stepover, stock, step_down, by_depth in POCKETS:
        ids[name] = design.command({"cmd": "cam_operation_add", "setup": SETUP, "operation":
                                    pocket(name, tool, stepover, stock, step_down, by_depth,
                                           inputs)})["operation"]
    generated = design.command({"cmd": "cam_generate", "setup": SETUP})["setups"][0]
    for entry in generated["operations"]:
        check(entry["state"] == "up_to_date" and not entry.get("error"),
              f"{entry['name']}: {entry}")
        check(CUT_OVER in (entry.get("notes") or []),
              f"{entry['name']} does not say that it cuts over the round opening: {entry}")
    paths = design.query({"query": "cam_toolpaths", "setup": SETUP})["operations"]
    by_name = {o["name"]: o for o in paths}
    for name, tool, _, stock, _, by_depth in POCKETS:
        operation = by_name[name]
        check(not operation.get("error"), f"{name}'s toolpath: {operation.get('error')}")
        feeds, nearest = check_toolpath(name, operation, walls, TOOLS[tool] / 2.0, stock, floor)
        levels = f", its levels {check_by_depth(name, operation)} in order" if by_depth else ""
        print(f"ok   {name}: {feeds} cuts below the top, the nearest {nearest:.4f} mm from an "
              f"outline (radius plus stock {TOOLS[tool] / 2.0 + stock:g}){levels}")

    # 3. Simulate with the plaque.
    simulated = design.query({"query": "cam_simulate", "setup": SETUP, "resolution": GRID,
                              "max_nodes": 1300000})
    y_place = place[Y_GLYPH]
    counter = next(c for c in contours[5] if contour_area(c) > 0)
    (cx0, cy0), (cx1, cy1) = contour_box(counter)
    probes = [
        ("the y's arm beside its fork", work_xy(placed(y_place, (378.0, 350.0))), 0.0),
        ("the y's fork between its arms", work_xy(placed(y_place, (502.0, 1000.0))), floor),
        ("the round opening", walls.opening[0], floor),
        ("the o's counter", work_xy(placed(place[5], ((cx0 + cx1) / 2, (cy0 + cy1) / 2))), floor),
    ]
    check(walls.letter_at(probes[0][1]) == Y_GLYPH, "the arm's probe is not in the y")
    check(walls.letter_at(probes[1][1]) is None and walls.letter_at(probes[3][1]) is None,
          "a floor probe is in a letter")
    read, cleared = check_simulated(simulated, walls, floor, TOOLS[1] / 2.0, probes)
    print(f"ok   Simulate on a {GRID:g} mm grid: no rapid cuts, no gouge; "
          f"{sum(read.values())} nodes inside the letters uncut ({read.get(Y_GLYPH, 0)} in the "
          f"y, its arm beside the fork too), {cleared} nodes of the floor the 1 mm tool fits cut "
          f"to {floor:g}, the fork's middle, the counter's and the round opening too")

    # 4. The post with the gate on.
    post = design.query({"query": "cam_post", "setup": SETUP, "check": True})
    check(not post.get("blocked") and post.get("text"),
          f"the gated post: {str(post)[:2000]}")
    counts = check_post(post["text"], [by_name[name] for name, *_ in POCKETS])
    print(f"ok   the post with the gate on: written, every posted cut a preview point and every "
          f"preview cut posted ({counts}), no rapid below the top")

    # 5. A tool too large for the o's counter: refused, no program issued.
    counter_region = f"r{{{text}.g5.c1}}"
    refused = design.command({"cmd": "cam_operation_add", "setup": SETUP, "operation": pocket(
        REFUSED, 4, 2.4, 0.0, 2.5, False,
        [{"kind": "region", "sketch": sketch, "region": counter_region}])})["operation"]
    generated = design.command({"cmd": "cam_generate", "setup": SETUP})["setups"][0]
    states = {o["name"]: o for o in generated["operations"]}
    failed = states[REFUSED]
    check(failed["state"] == "failed" and "does not fit" in str(failed.get("error")),
          f"{REFUSED}: {failed}")
    for name, *_ in POCKETS:
        check(states[name]["state"] == "up_to_date", f"{name} after {REFUSED}: {states[name]}")
    paths = design.query({"query": "cam_toolpaths", "setup": SETUP})["operations"]
    mine = next(o for o in paths if o["name"] == REFUSED)
    check(mine.get("error") and not (mine.get("toolpath") or {}).get("moves"),
          f"{REFUSED}'s toolpath: {str(mine)[:600]}")
    words = design.refused_query({"query": "cam_post", "setup": SETUP, "check": True})
    check(REFUSED in words, f"the post's refusal does not name {REFUSED}: {words}")
    design.refused_query({"query": "cam_simulate", "setup": SETUP})
    alone = design.query({"query": "cam_post", "setup": SETUP, "check": True,
                          "operations": [ids[name] for name, *_ in POCKETS]})
    check(not alone.get("blocked") and alone.get("text"), f"the post of the three: {str(alone)[:600]}")
    check(motion(alone["text"]) == motion(post["text"]),
          "the post of the three alone moves otherwise than the setup's before")
    print(f"ok   {REFUSED} (operation {refused}): refused in words ({failed['error']}), no moves; "
          f"the setup's post refused ({words}) and Simulate too; the other three alone post the "
          "same moves as before")
    session.close()
    print("cam pocket text plaque: passed")


if __name__ == "__main__":
    main()

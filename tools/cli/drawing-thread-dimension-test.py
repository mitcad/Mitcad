# SPDX-License-Identifier: MIT
"""A thread's dimension in a section view and end on, on the real kernel
(mitcad#4653, follow-up of mitcad#4573, whose own tests ran on the mock
kernel).

Through `mitcad-cli mcp` (as the application's drawing editor works) the
test builds a turned part, a cylinder of 60 along Z from z 0 to 50
(Sketch1 F1, Extrude1 F2), with a bore at M40x3's minor diameter (36.75)
from its top face down to a floor at z 20 (Plane1 F3 at z 20, Sketch2 F4,
Extrude2 F5), and a cosmetic Thread M40x3 (F6) 25 long from the bore's
mouth, ending inside the bore at z 25.

The reported bore of 36 lies 0.38 mm inside M40x3's minor diameter:
further than the tenth of the thread's depth by which the drawing's thread
convention finds a thread's lines. A second part with that bore checks
that its section draws no thread and says why (mitcad#4628).

The drawing on A3 (third angle): the front view at 1:1 (view 1), the view
above it (view 2, looking down the bore: the thread end on) and a section
through the axis (view 3), whose body's lines a view line style draws
extra wide (as in the reported screenshot); the style names the body with
the occurrence that places its component, as a click on its line gives
them. The checks:

- the section draws the thread by ISO 6410: its roots thin on the major
  diameter (40 apart), 25 long;
- a click on a root picks the thread (`drawing_pick`); Type: Auto there
  reads "M40x3" with the value 40, picks the thread's lines, and its
  extension lines run on the roots, 40 apart;
- the line across the thread's end, inside the bore, is drawn extra wide
  as the body's other lines (not with the plain wide pen), in the drawing
  query (which the sheet and File > Print draw), in the PDF (its line
  width) and in the DXF (its layer);
- a click on that end line picks it (mitcad#5472: `drawing_pick` names
  the thread's end line, Auto and Linear), and a Linear dimension from the
  mouth's face line to it reads the thread's length, 25;
- end on, the root's thin three-quarter circle has the radius 20; a click
  on it gives the same "M40x3" of 40;
- in the second part, with the bore of 36, the section draws no roots and
  warns "thread M40x3 not drawn: the hole's Ø36 does not match the
  thread's minor diameter Ø36.75".

With `MITCAD_DRAWING_TRACE=strokes` the server's standard error lists the
kernel's lines of each view; the test prints how the kernel gave the
section's lines (straight lines or curves).

  python3 drawing-thread-dimension-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import collections
import json
import math
import os
import queue
import re
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"
BODY = "F2.b0"
BORE_FACE = "F5:side(c1)"
DRAWING = "D1"
FRONT, ABOVE, SECTION = 1, 2, 3
# The part (mm): its height, the bore's floor, the thread's length.
HEIGHT, FLOOR, THREAD = 50.0, 20.0, 25.0
# M40x3: its major diameter, its minor diameter (40 - 1.082532 x 3) the
# bore that fits it, and the reported bore of 36 that does not.
MAJOR, FITTING_BORE, REPORTED_BORE = 40.0, 36.7524, 36.0
DESIGNATION = "M40x3"
# The warning of the reported bore of 36 (mitcad#4628).
MISFIT = "thread M40x3 not drawn: the hole's Ø36 does not match the thread's minor diameter Ø36.75"
# How near (sheet mm) a line lies to where it is expected; the PDF and the
# DXF write four decimals and more.
NEAR = 1e-6
FILE_NEAR = 1e-3


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli_path, workspace):
        self.stderr_path = os.path.join(workspace, "mcp-stderr.txt")
        self.stderr = open(self.stderr_path, "wb")
        env = dict(os.environ)
        env["MITCAD_DRAWING_TRACE"] = "strokes"
        self.process = subprocess.Popen([cli_path, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env=env)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-thread-dimension-test",
                                                   "version": "1"}})
        message = {"jsonrpc": "2.0", "method": "notifications/initialized"}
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
        message = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()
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

    def tool(self, name, arguments):
        failed, content = self.try_tool(name, arguments)
        if failed:
            fail(f"{name} {json.dumps(arguments)[:600]}: {content}")
        return content

    def try_tool(self, name, arguments):
        """A tool's answer as (failed, content), for a call whose failure
        the caller explains."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return bool(result.get("isError")), result.get("structuredContent", {})

    def strokes(self, view, stage="kernel"):
        """The traced strokes of a view at a stage, as (curve, kind, points)."""
        self.stderr.flush()
        out = []
        pattern = re.compile(rf"drawing-trace: stroke {stage} view={view} seen=\d kind=(\S+) "
                             r"source=\S+ points=(\S*) curve=(\S+)")
        with open(self.stderr_path, encoding="utf-8", errors="replace") as f:
            for line in f:
                m = pattern.search(line)
                if m:
                    out.append((m.group(3), m.group(1), m.group(2)))
        return out

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """One document of the session."""

    def __init__(self, session):
        self.session = session
        self.document = session.tool("document_create", {})["document"]

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def try_command(self, command):
        failed, content = self.session.try_tool("model_command", {"document": self.document,
                                                                  "command": command, "hints": False})
        return failed, (content if failed else native(content["result"]))

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def sheet(self):
        return self.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]

    def export(self, path, fmt):
        return self.session.tool("model_export", {"document": self.document, "path": path,
                                                  "format": fmt, "overwrite": True,
                                                  "drawing": {"drawing": DRAWING}})


def build(design, bore):
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 60})
    design.command({"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
        "extent": {"type": "distance", "distance": HEIGHT}, "operation": "new_body"}})
    design.command({"cmd": "add_feature", "def": {
        "type": "construction_plane",
        "definition": {"type": "offset", "plane": "xy", "distance": FLOOR}}})
    design.command({"cmd": "sketch.create", "plane": "F3"})
    design.command({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": bore})
    design.command({"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F4", "region": "r{c1}"}],
        "extent": {"type": "distance", "distance": 40}, "operation": "cut",
        "participants": [BODY]}})
    # The thread 25 long from the bore's top end, its mouth. A partial
    # thread is measured from the end its face's cylinder's axis points to
    # (`location`, by default `high_end`); the bore's axis points down to its
    # floor, so the thread is measured from the other end. Which way the
    # axis points is the kernel's, so it is read from the threads query.
    def thread(location):
        return {"type": "thread", "faces": [{"body": BODY, "face": BORE_FACE}],
                "thread": {"designation": DESIGNATION, "class": "6H"}, "length": THREAD,
                "location": location}

    def threads():
        found = design.query({"query": "threads"})
        if isinstance(found, dict):
            found = found.get("threads", [])
        check(len(found) == 1, f"one thread expected: {found}")
        return found

    design.command({"cmd": "add_feature", "def": thread("high_end")})
    t = threads()[0]
    if abs(max(t["start"][2], t["end"][2]) - HEIGHT) > 1e-3:
        # Measured from the floor: the axis points down.
        design.command({"cmd": "edit_feature", "uid": t["feature"], "def": thread("low_end")})
        t = threads()[0]
    check(t.get("designation") == DESIGNATION and t.get("internal") is True,
          f"the thread is not an internal {DESIGNATION}: {t}")
    check(abs(t.get("radius", 0.0) - bore / 2.0) <= 1e-4, f"the thread's face is not the bore of {bore:g}: {t}")
    zs = sorted([t["start"][2], t["end"][2]])
    check(abs(zs[0] - (HEIGHT - THREAD)) <= 1e-4 and abs(zs[1] - HEIGHT) <= 1e-4,
          f"the thread does not run from z 25 to the mouth at z 50: {t}")
    print(f"ok   the part built: a bore of {bore:g} with a cosmetic {DESIGNATION} from its mouth to z 25 "
          f"(minor diameter {t['minor_diameter']:.3f})")


def group_of(sheet, view_id):
    entry = next(v for v in sheet["views"] if v["id"] == view_id)
    check(entry.get("box") is not None and not entry.get("broken"), f"view {view_id} is not drawn: {entry}")
    group = next((g for g in sheet["groups"] if g.get("id") == entry.get("group")), None)
    check(group is not None, f"no group of view {view_id}: {entry}")
    return entry, group


def lines_of(group, pen=None):
    return [(tuple(i["line"][0]), tuple(i["line"][1]), i["pen"]) for i in group.get("items", [])
            if "line" in i and (pen is None or i["pen"] == pen)]


def length(a, b):
    return math.hypot(b[0] - a[0], b[1] - a[1])


def annotation(design, annotation_id):
    entry = next((a for a in design.sheet()["annotations"] if a["id"] == annotation_id), None)
    check(entry is not None, f"no annotation {annotation_id}")
    return entry


def check_thread_dimension(entry, what):
    check(not entry.get("broken"), f"{what}: the dimension is broken: {entry}")
    check(entry.get("type") == "diameter", f"{what}: not a diameter: {entry}")
    check(entry.get("label") == DESIGNATION, f"{what}: reads {entry.get('label')!r}, not {DESIGNATION}: {entry}")
    check(abs(entry.get("value", 0.0) - MAJOR) <= NEAR, f"{what}: its value is not 40: {entry}")
    picks = entry.get("picks") or []
    check(len(picks) == 1 and picks[0].get("drawn") == {"kind": "thread"}
          and picks[0].get("face") == BORE_FACE, f"{what}: not the thread's lines picked: {entry}")


def pdf_lines(path):
    """The PDF's stroked lines: (width, (x0, y0), (x1, y1)) in its user
    space, the sheet's millimetres."""
    with open(path, "rb") as f:
        text = f.read().decode("latin-1")
    out = []
    width = None
    number = r"(-?[\d.]+)"
    token = re.compile(rf"{number} w\b|{number} {number} m {number} {number} l S")
    for m in token.finditer(text):
        if m.group(1) is not None:
            width = float(m.group(1))
        else:
            a = (float(m.group(2)), float(m.group(3)))
            b = (float(m.group(4)), float(m.group(5)))
            out.append((width, a, b))
    return out


def dxf_lines(path):
    """The DXF's LINE entities: (layer, (x0, y0), (x1, y1))."""
    with open(path, encoding="utf-8", errors="replace") as f:
        raw = [line.strip() for line in f]
    pairs = list(zip(raw[0::2], raw[1::2]))
    out = []
    i = 0
    while i < len(pairs):
        code, value = pairs[i]
        if code == "0" and value == "LINE":
            fields = {}
            i += 1
            while i < len(pairs) and pairs[i][0] != "0":
                fields.setdefault(pairs[i][0], pairs[i][1])
                i += 1
            out.append((fields.get("8"), (float(fields["10"]), float(fields["20"])),
                        (float(fields["11"]), float(fields["21"]))))
            continue
        i += 1
    return out


def same_line(a, b, p, q, near):
    def close(u, v):
        return abs(u[0] - v[0]) <= near and abs(u[1] - v[1]) <= near

    return (close(a, p) and close(b, q)) or (close(a, q) and close(b, p))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)

    session = Session(args.cli, work)
    design = Design(session)
    build(design, FITTING_BORE)
    drawing(design)

    # 1. The section draws the thread: its roots thin on the major diameter.
    sheet = design.sheet()
    entry, group = group_of(sheet, SECTION)
    check(not thread_warnings(entry), f"the fitting bore's section warns: {entry}")
    section_scale = entry["scale"]
    kinds = collections.Counter(curve for curve, _, _ in session.strokes(SECTION))
    print(f"info the kernel's lines of the section by kind: {dict(kinds)}")
    roots = [(a, b) for a, b, _ in lines_of(group, "thin")
             if abs(length(a, b) - section_scale * THREAD) <= 1e-4]
    if len(roots) != 2:
        traced = "\n".join(" ".join(s) for s in session.strokes(SECTION)[:60])
        fail(f"the section does not draw the thread's two roots, 25 long: {lines_of(group, 'thin')}\n"
             f"the kernel's lines of the section:\n{traced}")
    check_section(design, work, sheet, entry, group, roots)

    # 5. The reported bore of 36, which does not fit M40x3: its section
    # draws no thread and says why (mitcad#4628).
    reported = Design(session)
    build(reported, REPORTED_BORE)
    drawing(reported)
    entry, group = group_of(reported.sheet(), SECTION)
    roots = [(a, b) for a, b, _ in lines_of(group, "thin")
             if abs(length(a, b) - entry["scale"] * THREAD) <= 1e-4]
    check(not roots, f"the bore of 36's section draws thread roots: {roots}")
    check(thread_warnings(entry) == [MISFIT], f"the bore of 36's section does not warn \"{MISFIT}\": {entry}")
    print(f"ok   the bore of 36: no thread drawn in the section, which warns \"{MISFIT}\"")

    session.close()
    print("PASS: drawing-thread-dimension")


def thread_warnings(entry):
    """A view's warnings about threads not drawn."""
    return [w for w in entry.get("warnings") or [] if isinstance(w, str) and "not drawn" in w]


def drawing(design):
    """The drawing on A3: the front view, the view above it, a section
    through the axis whose body's lines are drawn extra wide."""
    design.command({"cmd": "add_drawing", "size": "A3", "projection": "third_angle"})
    added = design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "base",
                            "direction": "front", "at": [110, 170], "scale": "1:1"})
    check(added.get("view") == FRONT, f"the front view: {added}")
    added = design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "projected",
                            "parent": FRONT, "side": "above"})
    check(added.get("view") == ABOVE, f"the view above: {added}")
    front, _ = group_of(design.sheet(), FRONT)
    # The front view sees the part from the side, its axis upright through
    # the middle of the view's box: the section's line runs along it, past
    # the box's ends.
    (x0, y0), (x1, y1) = front["box"]
    axis_x = (x0 + x1) / 2.0
    low, high = min(y0, y1) - 10.0, max(y0, y1) + 10.0
    added = design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "section",
                            "parent": FRONT, "line": [[axis_x, low], [axis_x, high]], "at": [300, 170]})
    check(added.get("view") == SECTION, f"the section: {added}")
    # Drawn (group_of says why not), before its line style.
    sheet = design.sheet()
    entry, group = group_of(sheet, SECTION)
    # The body as the view shows it: the design's body lies in its
    # component, which an occurrence places, so the line style names both,
    # as a click on one of the body's lines gives them (the drawing
    # editor's way). A body alone names a body at the design's top level.
    drawn = sorted((line for line in lines_of(group) if line[2] != "thin"),
                   key=lambda line: -length(line[0], line[1]))
    check(drawn, f"the section draws no wide lines: {entry}")
    a, b, _ = drawn[0]
    at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    pick = design.query({"query": "drawing_pick", "drawing": DRAWING, "view": SECTION, "at": at,
                         "want": "edge"}).get("pick") or {}
    check(pick.get("body") == BODY, f"a click on the section's longest line at {at} picks {pick}, "
                                    f"not the body {BODY}")
    style = {"cmd": "edit_drawing_line", "drawing": DRAWING, "view": SECTION, "body": BODY,
             "width": "extra_thick"}
    if pick.get("occurrence"):
        style["occurrence"] = pick["occurrence"]
    failed, answer = design.try_command(style)
    if failed:
        found = design.query({"query": "bodies"})
        fail(f"model_command {json.dumps(style)}: {answer}\n"
             f"the design's bodies: {json.dumps(found)[:2000]}\n"
             f"the section's entry: {json.dumps(entry)[:1500]}")


def check_section(design, work, sheet, entry, group, roots):
    """The fitting bore's section and end on: the roots, Auto on them, the
    end line's pen in the query, the PDF and the DXF."""
    section_scale = entry["scale"]
    (a0, b0), (a1, b1) = roots
    # The roots run along the axis, 40 apart.
    u = ((b0[0] - a0[0]) / length(a0, b0), (b0[1] - a0[1]) / length(a0, b0))
    n = (-u[1], u[0])
    apart = abs((a1[0] - a0[0]) * n[0] + (a1[1] - a0[1]) * n[1])
    check(abs(apart - section_scale * MAJOR) <= 1e-4, f"the roots lie {apart} apart, not 40: {roots}")
    print("ok   the section draws the thread's roots thin, 40 apart, 25 long")

    # 2. A click on a root picks the thread; Auto there reads M40x3 and spans 40.
    middle = ((a0[0] + b0[0]) / 2.0, (a0[1] + b0[1]) / 2.0)
    picked = design.query({"query": "drawing_pick", "drawing": DRAWING, "view": SECTION, "at": list(middle)})
    check(picked.get("thread") == DESIGNATION and (picked.get("pick") or {}).get("drawn") == {"kind": "thread"},
          f"a click on the root does not pick the thread: {picked}")
    away = (middle[0] - 30.0 * n[0], middle[1] - 30.0 * n[1])
    added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": SECTION,
                            "type": "dimension", "picks": [list(middle)], "at": list(away)})
    dimension = annotation(design, added["annotation"])
    check_thread_dimension(dimension, "Auto on the section's root")
    sheet = design.sheet()
    drawn = next((g for g in sheet["groups"] if g.get("id") == f"A{added['annotation']}"), None)
    check(drawn is not None, f"no group of the dimension {added['annotation']}")
    along = [(a, b) for a, b, _ in lines_of(drawn)
             if length(a, b) > 1e-6 and abs(((b[0] - a[0]) * n[0] + (b[1] - a[1]) * n[1])) <= 1e-9]
    for root in roots:
        on = [(a, b) for a, b in along
              if abs((a[0] - root[0][0]) * n[0] + (a[1] - root[0][1]) * n[1]) <= 1e-6]
        check(on, f"no extension line of the dimension on the root {root}: {along}")
    print(f"ok   Auto on the root reads \"{dimension['label']}\" of {dimension['value']:g}, its extension "
          "lines on the roots")

    # 3. The line across the thread's end inside the bore: extra wide as the
    # body's lines, in the query, the PDF and the DXF.
    _, group = group_of(sheet, SECTION)
    # The roots' ends paired across the axis: the thread's two ends.
    ends = [(a0, a1), (b0, b1)] if length(a0, a1) < length(a0, b1) else [(a0, b1), (b0, a1)]
    end_lines = []
    for p, q in ends:
        for a, b, pen in lines_of(group):
            if same_line(a, b, p, q, 1e-4):
                end_lines.append((a, b, pen))
    check(len(end_lines) == 1, f"one line across the thread's end expected (its other end is the mouth's "
                               f"face): {end_lines} of {ends}")
    end_a, end_b, end_pen = end_lines[0]
    check(end_pen == "extra_thick", f"the line across the thread's end is drawn {end_pen}, not extra wide "
                                    "as the body's lines")
    print("ok   the line across the thread's end is drawn extra wide, as the body's lines (sheet and print)")
    pdf = os.path.join(work, "thread.pdf")
    design.export("thread.pdf", "pdf")
    widths = [w for w, a, b in pdf_lines(pdf) if same_line(a, b, end_a, end_b, FILE_NEAR)]
    check(widths and all(w is not None and abs(w - 0.7) <= 1e-6 for w in widths),
          f"the PDF draws the end line with widths {widths}, not 0.7")
    dxf = os.path.join(work, "thread.dxf")
    design.export("thread.dxf", "dxf")
    layers = [layer for layer, a, b in dxf_lines(dxf) if same_line(a, b, end_a, end_b, FILE_NEAR)]
    check(layers and all(layer == "EXTRA_THICK" for layer in layers),
          f"the DXF has the end line on the layers {layers}, not EXTRA_THICK")
    print("ok   the PDF draws it 0.7 mm wide and the DXF on its extra wide layer")

    check_end_line(design, ends, (end_a, end_b), u)

    # 4. End on: the root's thin three-quarter circle; a click on it gives
    # the same thread dimension.
    entry, group = group_of(sheet, ABOVE)
    arcs = [i["arc"] for i in group.get("items", []) if "arc" in i and i["pen"] == "thin"]
    check(len(arcs) == 1 and abs(arcs[0]["radius"] - entry["scale"] * MAJOR / 2.0) <= 1e-4,
          f"the view above does not draw the root's three-quarter circle of 40: {arcs}")
    arc = arcs[0]
    middle_angle = (arc["start"] + arc["end"]) / 2.0
    on = [arc["center"][0] + arc["radius"] * math.cos(middle_angle),
          arc["center"][1] + arc["radius"] * math.sin(middle_angle)]
    added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": ABOVE,
                            "type": "dimension", "picks": [on],
                            "at": [arc["center"][0] + 40.0, arc["center"][1] + 40.0]})
    check_thread_dimension(annotation(design, added["annotation"]), "Auto on the root's circle end on")
    print("ok   end on, Auto on the root's three-quarter circle reads M40x3 of 40")


def check_end_line(design, ends, end_line, u):
    """The line across the thread's end inside the bore as a dimension's
    pick (mitcad#5472): a click on it names the end line, and a Linear
    dimension from the mouth's face line to it reads the thread's length."""
    end_a, end_b = end_line
    # Which end of the thread's axis lies inside the bore (z 25).
    found = design.query({"query": "threads"})
    if isinstance(found, dict):
        found = found.get("threads", [])
    inner = "start" if abs(found[0]["start"][2] - (HEIGHT - THREAD)) <= 1e-4 else "end"
    # A quarter of the way along it: inside the bore, clear of the axis's
    # centreline and of the roots' ends.
    on_end = [end_a[0] + 0.25 * (end_b[0] - end_a[0]), end_a[1] + 0.25 * (end_b[1] - end_a[1])]
    for kind in (None, "linear"):
        asked = {"query": "drawing_pick", "drawing": DRAWING, "view": SECTION, "at": on_end}
        if kind:
            asked["type"] = kind
        picked = design.query(asked)
        pick = picked.get("pick") or {}
        check(picked.get("thread") == DESIGNATION and picked.get("thread_end") is True
              and pick.get("drawn") == {"kind": "thread_end", "end": inner} and pick.get("face") == BORE_FACE,
              f"a click ({kind or 'auto'}) on the line across the thread's end does not pick it: {picked}")
    print("ok   a click on the line across the thread's end picks it, named as the thread's end line")

    # The mouth's face line: the other end's roots, run on past the major
    # diameter to the section's top line (the bore's wall at 18.4, the
    # part's side at 30).
    mouth = next((p, q) for p, q in ends if not same_line(p, q, end_a, end_b, 1e-4))
    middle = ((mouth[0][0] + mouth[1][0]) / 2.0, (mouth[0][1] + mouth[1][1]) / 2.0)
    across = ((mouth[1][0] - mouth[0][0]) / length(*mouth), (mouth[1][1] - mouth[0][1]) / length(*mouth))
    scale = length(end_a, end_b) / MAJOR
    on_top = [middle[0] + across[0] * 25.0 * scale, middle[1] + across[1] * 25.0 * scale]
    along = "vertical" if abs(u[1]) > abs(u[0]) else "horizontal"
    beside = [middle[0] + across[0] * 45.0 * scale, middle[1] + across[1] * 45.0 * scale]
    added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": SECTION,
                            "type": "linear", "picks": [on_top, on_end], "along": along, "at": beside})
    entry = annotation(design, added["annotation"])
    check(not entry.get("broken") and entry.get("type") == "linear"
          and abs(entry.get("value", 0.0) - THREAD) <= NEAR,
          f"a Linear from the mouth's face line to the thread's end line does not read 25: {entry}")
    picks = entry.get("picks") or []
    check(len(picks) == 2 and picks[1].get("drawn") == {"kind": "thread_end", "end": inner},
          f"the Linear's second pick is not the thread's end line: {entry}")
    print(f"ok   a Linear from the mouth's face line to the thread's end line reads {entry['value']:g}")


if __name__ == "__main__":
    main()

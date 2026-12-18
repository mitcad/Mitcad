# SPDX-License-Identifier: MIT
"""A shaded isometric view paints the nearest face at each point on the
reporter's drawing (mitcad#5141, cloud report #1984; never committed).

The reporter's design is in `cloud-1984/` under MITCAD_MITCAD_REPORTED, the
report's archive (content id `7e368113`, the first 8 hex digits of its
SHA-256) holding the design (content id `debcb1d9`), read from the archive
into the work folder. Its Drawing1's Sheet1 has an isometric base view
(view 5, scale 1:2, Shaded with its edges) of a bracket whose edges have
3 mm fillets in a colour of their own beside counterbored holes; painted
by its triangles' middles, the holes' surfaces showed over the fillets in
front of them.

With `mitcad-cli mcp` on a copy of the design:

- `drawing_shading_check` of view 5 finds no sample point where a face
  behind the nearest one is painted last, and none left unpainted, with
  Edges on (as saved) and off;
- the sheet paints the polygons the check counts;
- saved and written by `mitcad-cli export-drawing`, the SVG paints the same
  number of shaded polygons in the view's group and the PDF has its faces'
  mesh shading.

Skipped when the folder or the design is not there.

  python3 drawing-shaded-order-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import queue
import re
import subprocess
import sys
import threading
import zipfile

import test_time_scale

FOLDER = "cloud-1984"
ARCHIVE = "7e368113"  # the report's archive
DESIGN = "debcb1d9"  # the design in it
SKIP = "drawing shaded order reported: skipped"
DRAWING = "Drawing1"
VIEW = 5
SAMPLES = 1000
TIMEOUT = test_time_scale.limit(900)
PROTOCOL = "2025-11-25"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's text, from the folder or the report's archive; None to
    skip."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            data = f.read()
        if name.endswith(".mitcad") and content_id(data) == DESIGN:
            return data
        if name.endswith(".zip") and content_id(data) == ARCHIVE:
            # Only the design is read out of the archive: nothing is
            # unpacked by the names it gives.
            with zipfile.ZipFile(path) as archive:
                for member in archive.namelist():
                    if member.endswith(".mitcad"):
                        inner = archive.read(member)
                        if content_id(inner) == DESIGN:
                            return inner
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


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
                                    "clientInfo": {"name": "mitcad-drawing-shaded-order-test",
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
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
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
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)[:600]}: {result.get('structuredContent')}")
        return result.get("structuredContent", {})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """A design open in the session."""

    def __init__(self, session, document):
        self.session = session
        self.document = document

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def checked(self):
        """drawing_shading_check of the view, checked: nothing behind the
        nearest face painted last, nothing unpainted."""
        answer = self.query({"query": "drawing_shading_check", "drawing": DRAWING,
                             "view": VIEW, "samples": SAMPLES})
        check(not answer.get("errors"), f"view {VIEW} is not drawn: {answer}")
        views = answer.get("views", [])
        check(len(views) == 1, f"view {VIEW} is not checked as a shaded view: {answer}")
        view = views[0]
        check(view["triangles"] > 1000 and view["samples"] > 10000,
              f"view {VIEW} paints too little: {view}")
        check(view["hidden_shown"] == 0,
              f"view {VIEW} paints a face behind the nearest one at {view['hidden_shown']} "
              f"sample points, up to {view['worst']:.3f} mm behind: {view}")
        check(view["unpainted"] == 0, f"view {VIEW} leaves points unpainted: {view}")
        return view

    def view_group(self):
        """The view's group id and its items on the sheet."""
        sheet = self.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]
        entry = next((v for v in sheet["views"] if v["id"] == VIEW), None)
        check(entry is not None, f"no view {VIEW} on the sheet")
        group = entry["group"]
        items = next((g["items"] for g in sheet["groups"]
                      if g.get("class") == "view" and g.get("id") == group), None)
        check(items is not None, f"no group {group} on the sheet")
        return group, items


def svg_group(svg, ident):
    """The text of an SVG group with the given id, to its first end."""
    start = svg.find(f'id="{ident}">')
    check(start >= 0, f"no group {ident} in the SVG")
    rest = svg[start:]
    end = rest.find("</g>")
    return rest if end < 0 else rest[:end]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    data = find_design()
    if data is None:
        return 0
    with open(os.path.join(work, "design.mitcad"), "wb") as f:
        f.write(data)

    session = Session(args.cli, work)
    design = Design(session, session.tool("document_open", {"path": "design.mitcad"})["document"])
    sheet = design.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]
    entry = next((v for v in sheet["views"] if v["id"] == VIEW), None)
    check(entry is not None and entry["style"].get("shaded"),
          f"view {VIEW} is not a shaded view: {entry}")
    check(entry["style"].get("edges", True), f"view {VIEW} is saved without its edges: {entry}")

    view = design.checked()
    group, items = design.view_group()
    shades = sum(1 for item in items if "shade" in item)
    check(shades == view["polygons"],
          f"the sheet paints {shades} polygons, the check {view['polygons']}")
    print(f"ok   view {VIEW} with its edges: {view['triangles']} triangles painted as "
          f"{view['polygons']} polygons, {view['samples']} points checked, none wrong")

    style = dict(entry["style"])
    style["edges"] = False
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": VIEW,
                    "style": style})
    without = design.checked()
    check(without["polygons"] == view["polygons"],
          f"the faces change without the edges: {without} for {view}")
    style["edges"] = True
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": VIEW,
                    "style": style})
    print(f"ok   view {VIEW} without its edges: the same faces, none wrong")

    session.tool("document_save", {"document": design.document, "path": "saved.mitcad",
                                   "overwrite": True})
    session.close()

    svg = os.path.join(work, "sheet.svg")
    pdf = os.path.join(work, "sheet.pdf")
    for out in (svg, pdf):
        r = subprocess.run([args.cli, "export-drawing", os.path.join(work, "saved.mitcad"), out,
                            "--drawing", DRAWING], capture_output=True, text=True,
                           timeout=TIMEOUT)
        check(r.returncode == 0, f"export-drawing {os.path.basename(out)} failed "
                                 f"({r.returncode}):\n{r.stdout[-2000:]}{r.stderr[-2000:]}")
    with open(svg, encoding="utf-8") as f:
        # A shaded face's polygon is outlined in its own paint; an arrow's
        # filled polygon has no outline.
        painted = len(re.findall(r'<polygon [^>]*stroke-linejoin="round"', svg_group(f.read(),
                                                                                    group)))
    check(painted == view["polygons"],
          f"the SVG paints {painted} shaded polygons in view {VIEW}, the check "
          f"{view['polygons']}")
    with open(pdf, "rb") as f:
        check(b"/ShadingType 4" in f.read(), "the PDF has no mesh shading")
    print(f"ok   the SVG paints the same {painted} polygons and the PDF its mesh shading")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""A vertical dimension to where a frame's upright edge meets a pipe's rim on
the reporter's drawing (mitcad#4626, cloud report #1827; never committed).

The reporter's design is in `cloud-1827/` under MITCAD_MITCAD_REPORTED, the
report's archive (content id `d4b8466a`, the first 8 hex digits of its
SHA-256) holding the design (content id `d45f2730`), read from the archive
into the work folder. Its Drawing1's Sheet1 has a projected view (view 2)
of a frame with a pipe seen end on, and on it a vertical dimension
(annotation 15) from the pipe's end circle to a corner of the frame below
it, its value replaced by a text because a dimension could not reach the
pipe's rim.

With `mitcad-cli mcp` on a copy of the design:

- the corner of annotation 15 is found on the sheet (`drawing_corners` near
  the dimension, each asked with `drawing_pick` until one lists its pick,
  or a corner of the same body as far from the pipe's circle across and up,
  measured by two dimensions made and deleted again);
- presses held still (`drawing_pick` with `choices`, the Dimension tool's
  Auto) along the sheet's vertical through the corner list where a straight
  edge crosses the pipe's rim (`intersection`, the rim of the pipe's body);
  the one nearest the corner is taken, within 2 mm of the corner's vertical;
  a plain click there picks no crossing;
- a new vertical dimension from the corner to it, and an ordinate, are not
  broken, measure the vertical distance on the sheet at the view's scale and
  less than annotation 15's centre (the rim's crossing lies below it), with
  no Replace Value;
- saved and opened again, they keep their picks and values, and the sheet
  exported as SVG by `mitcad-cli export-drawing` writes their values.

Skipped when the folder or the design is not there.

  python3 drawing-edge-crossing-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import queue
import subprocess
import sys
import threading
import zipfile

import test_time_scale

FOLDER = "cloud-1827"
ARCHIVE = "d4b8466a"  # the report's archive
DESIGN = "d45f2730"  # the design in it
SKIP = "drawing edge crossing reported: skipped"
DRAWING = "Drawing1"
VIEW = 2
DIMENSION = 15
TIMEOUT = test_time_scale.limit(900)
PROTOCOL = "2025-11-25"
VALUE = 1e-3  # mm: a dimension's value against the sheet's places
STEP = 1.0  # sheet mm between the presses along the corner's vertical
UPRIGHT = 2.0  # sheet mm: the crossing beside the corner's vertical


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design's text, from the folder or the report's archive; None to
    skip."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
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
                                    "clientInfo": {"name": "mitcad-drawing-edge-crossing-test",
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

    def sheet(self):
        return self.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]

    def annotation(self, ident):
        found = [a for a in self.sheet()["annotations"] if a.get("id") == ident]
        check(found, f"no annotation {ident} on the sheet")
        return found[0]

    def pick(self, at, choices):
        asked = {"query": "drawing_pick", "drawing": DRAWING, "view": VIEW, "at": at}
        if choices:
            asked["choices"] = True
        return self.query(asked)


def distance(a, b):
    return ((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2) ** 0.5


def inside(p, box, margin):
    (x0, y0), (x1, y1) = box
    return (min(x0, x1) - margin <= p[0] <= max(x0, x1) + margin
            and min(y0, y1) - margin <= p[1] <= max(y0, y1) + margin)


def measures(design, pick, other):
    """How far a pick is from another along the view's x and y: two
    dimensions made and deleted again."""
    out = []
    for along in ("horizontal", "vertical"):
        added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING,
                                "view": VIEW, "type": "linear", "along": along,
                                "picks": [pick, other]})
        entry = design.annotation(added["annotation"])
        out.append(abs(entry.get("value", 0.0)) if entry.get("broken") is False else None)
        design.command({"cmd": "delete_drawing_annotation", "drawing": DRAWING,
                        "annotation": added["annotation"]})
    return out


def find_corner(design, pick, other, box):
    """Where the dimension's corner pick is on the sheet: a corner of the
    view near the dimension that a press there lists as that pick, or as a
    pick of the same body there (a held press lists the ends of edges that
    meet at one point once), as far from the dimension's other pick both
    ways."""
    corners = design.query({"query": "drawing_corners", "drawing": DRAWING})
    points = next((v["points"] for v in corners["views"] if v["view"] == VIEW), [])
    middle = [(box[0][0] + box[1][0]) / 2.0, (box[0][1] + box[1][1]) / 2.0]
    near = sorted((p for p in points if inside(p, box, 10.0)), key=lambda p: distance(p, middle))
    wanted = None
    for p in near:
        answer = design.pick(p, choices=True)
        for choice in [answer] + answer.get("choices", []):
            listed = choice.get("pick")
            if not listed or choice.get("seen") != "point":
                continue
            if listed == pick:
                return choice["at"]
            if (listed.get("body") != pick.get("body")
                    or listed.get("occurrence") != pick.get("occurrence")
                    or listed.get("point") not in ("start", "end")):
                continue
            if wanted is None:
                wanted = measures(design, pick, other)
                check(None not in wanted, f"the corner of annotation {DIMENSION} measures "
                                          f"nothing from its other pick: {wanted}")
            found = measures(design, listed, other)
            if None not in found and all(abs(a - b) <= 1e-6 for a, b in zip(found, wanted)):
                return choice["at"]
    fail(f"the corner of annotation {DIMENSION} is not among the view's corners near it: {pick}")
    return None


def rim_crossings(design, corner, reach, pipe):
    """The crossings of a straight edge and the pipe's rim a held press
    lists along the corner's vertical, within `reach` of the corner."""
    found = []
    steps = int(reach / STEP) + 1
    for k in range(-steps, steps + 1):
        at = [corner[0], corner[1] + k * STEP]
        for choice in design.pick(at, choices=True).get("choices", []):
            words = choice.get("intersection")
            if not words:
                continue
            pick = choice["pick"]
            kinds = (words.get("first"), words.get("second"))
            if kinds == ("circle", "edge"):
                rim = pick["body"]
            elif kinds == ("edge", "circle"):
                rim = pick["crossing"]["body"]
            else:
                continue
            if rim == pipe and all(choice["pick"] != f["pick"] for f in found):
                found.append(choice)
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    data = find_design(work)
    if data is None:
        return 0
    with open(os.path.join(work, "design.mitcad"), "wb") as f:
        f.write(data)

    session = Session(args.cli, work)
    design = Design(session, session.tool("document_open", {"path": "design.mitcad"})["document"])
    sheet = design.sheet()
    view = next((v for v in sheet["views"] if v["id"] == VIEW), None)
    check(view is not None and view.get("scale"), f"no view {VIEW} with a scale: {view}")
    scale = view["scale"]
    reported = design.annotation(DIMENSION)
    check(reported.get("broken") is False, f"annotation {DIMENSION} is broken: {reported}")
    check(len(reported["picks"]) == 2, f"annotation {DIMENSION}'s picks: {reported}")
    pipe = reported["picks"][0]["body"]
    corner_pick = reported["picks"][1]
    corner = find_corner(design, corner_pick, reported["picks"][0], reported["box"])
    print(f"ok   the corner of annotation {DIMENSION} at {corner[0]:.3f}, {corner[1]:.3f} "
          f"(view {VIEW} at {scale:g})")

    box = reported["box"]
    reach = abs(box[1][1] - box[0][1]) + 10.0
    listed = rim_crossings(design, corner, reach, pipe)
    check(listed, "no crossing of a straight edge and the pipe's rim is listed along the "
                  "corner's vertical")
    crossing = min(listed, key=lambda c: distance(c["at"], corner))
    at = crossing["at"]
    check(abs(at[0] - corner[0]) <= UPRIGHT,
          f"the nearest crossing of the rim is off the corner's vertical: {at} for {corner}")
    plain = design.pick(at, choices=False)
    check(plain.get("intersection") is None and "crossing" not in (plain.get("pick") or {}),
          f"a plain click picks the crossing: {plain}")
    print(f"ok   {len(listed)} crossings of the pipe's rim listed; the nearest at "
          f"{at[0]:.3f}, {at[1]:.3f}")

    expected = abs(at[1] - corner[1]) / scale
    picks = [corner_pick, crossing["pick"]]
    made = {}
    for kind in ("linear", "ordinate"):
        added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": VIEW,
                                "type": kind, "along": "vertical", "picks": picks})
        entry = design.annotation(added["annotation"])
        check(entry.get("broken") is False, f"the {kind} dimension is broken: {entry}")
        check("replace" not in (entry.get("format") or {}), f"the {kind} has a text: {entry}")
        value = abs(entry["value"])
        check(abs(value - expected) <= VALUE,
              f"the {kind} measures {value}, the sheet {expected}: {entry}")
        if isinstance(reported.get("value"), (int, float)):
            check(value < abs(reported["value"]),
                  f"the {kind} ({value}) is not below the pipe's centre ({reported['value']})")
        made[added["annotation"]] = entry
    print(f"ok   a linear and an ordinate dimension to the crossing measure {expected:.3f} mm")

    session.tool("document_save", {"document": design.document, "path": "saved.mitcad",
                                   "overwrite": True})
    session.tool("document_close", {"document": design.document})
    reopened = Design(session, session.tool("document_open", {"path": "saved.mitcad"})["document"])
    for ident, entry in made.items():
        again = reopened.annotation(ident)
        check(again.get("broken") is False, f"annotation {ident} broken when opened: {again}")
        check(again["picks"] == entry["picks"], f"annotation {ident}'s picks changed: {again}")
        check(abs(again["value"] - entry["value"]) <= VALUE,
              f"annotation {ident}'s value changed: {again}")
    session.close()
    print("ok   saved and opened again: the same picks and values")

    svg = os.path.join(work, "sheet.svg")
    r = subprocess.run([args.cli, "export-drawing", os.path.join(work, "saved.mitcad"), svg,
                        "--drawing", DRAWING], capture_output=True, text=True, timeout=TIMEOUT)
    check(r.returncode == 0, f"export-drawing failed ({r.returncode}):\n{r.stdout[-2000:]}"
                             f"{r.stderr[-2000:]}")
    with open(svg, encoding="utf-8") as f:
        text = f.read()
    for ident, entry in made.items():
        measured = entry.get("measured") or entry.get("label") or ""
        check(measured and measured in text,
              f"the exported sheet does not write annotation {ident}'s value {measured!r}")
    print("ok   the exported sheet writes their values")
    return 0


if __name__ == "__main__":
    sys.exit(main())

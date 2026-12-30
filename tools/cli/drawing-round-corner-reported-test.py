# SPDX-License-Identifier: MIT
"""The upper corners of a plate with a round top in its side view, on the
reporter's drawing (mitcad#7745, GitHub mitcad/Mitcad#2067; never committed).

The reporter's archive is in `github-2067/` under MITCAD_MITCAD_REPORTED,
found by its content id (`afbd43ab`, the first 8 hex digits of its SHA-256),
the design in it by its own (`97ebe3cf`). Two plates 4.75 thick, 50 high
under a half circle of radius 28.46, stand side by side; view 2 of the sheet
sees them from the side as two thin rectangles. No vertex lies at their
upper corners, where the half circles' edges, seen edge on, end.

- `drawing_corners` lists the four corners of each plate there.
- A click of the Dimension tool beside an upper corner, along the upright
  line and along the top line, and a drawing tool's snap there, take the
  corner; 10 mm down the upright line the click takes the arc seen edge on.
- A vertical dimension from an upper to a lower corner measures the full
  height, 78.46.

Skipped when the folder or the archive is not there.

  python3 drawing-round-corner-reported-test.py --cli <mitcad-cli> --work <folder>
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

FOLDER = "github-2067"
ARCHIVE = "afbd43ab"  # the reporter's archive
DESIGN = "97ebe3cf"  # the design in it
SKIP = "drawing round corner reported: skipped"
DRAWING = "Drawing1"
VIEW = 2
HEIGHT = 50.0 + 56.92307692309438 / 2.0  # the sides and the half circle on them
PLATES = 2
TIMEOUT = test_time_scale.limit(120)
PROTOCOL = "2025-11-25"
VALUE = 1e-3  # mm


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's bytes from the reporter's archive; None to skip."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.lower().endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        # Only the design is read out of the archive: nothing is unpacked by
        # the names it gives.
        with zipfile.ZipFile(path) as archive:
            for member in archive.namelist():
                if member.lower().endswith(".mitcad"):
                    data = archive.read(member)
                    if content_id(data) == DESIGN:
                        return data
        fail(f"the archive {ARCHIVE} holds no design {DESIGN}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """The design open in mitcad-cli mcp, a reader thread for timeouts."""

    def __init__(self, cli, workspace, path):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-drawing-round-corner-test",
                                                   "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        self.document = self.tool("document_open", {"path": path})["document"]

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
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)[:600]}: {result.get('structuredContent')}")
        return result.get("structuredContent", {})

    def query(self, request):
        return native(self.tool("model_query", {"document": self.document,
                                                "query": request})["result"])

    def command(self, command):
        return native(self.tool("model_command", {"document": self.document, "command": command,
                                                  "hints": False})["result"])

    def pick(self, at, want):
        return self.query({"query": "drawing_pick", "drawing": DRAWING, "view": VIEW, "at": at,
                           "want": want})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    data = find_design()
    if data is None:
        return 0
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    with open(os.path.join(work, "design.mitcad"), "wb") as f:
        f.write(data)
    design = Design(args.cli, work, "design.mitcad")

    sheet = design.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]
    scale = next((v["scale"] for v in sheet["views"] if v["id"] == VIEW), None)
    check(scale, f"no view {VIEW} with a scale")
    listed = design.query({"query": "drawing_corners", "drawing": DRAWING})["views"]
    points = next((v["points"] for v in listed if v["view"] == VIEW), [])
    low = min(p[1] for p in points)
    high = max(p[1] for p in points)
    near = 1e-3 * scale
    bottom = sorted(p for p in points if p[1] <= low + near)
    top = sorted(p for p in points if p[1] >= high - near)
    check(len(top) == len(bottom) == 2 * PLATES,
          f"the corners listed at the top {top} and the bottom {bottom}")
    check(abs((high - low) / scale - HEIGHT) <= VALUE,
          f"the corners span {(high - low) / scale}, not {HEIGHT}")
    print(f"ok   {len(top)} upper and {len(bottom)} lower corners listed")

    for i, corner in enumerate(top):
        inward = 0.5 if i % 2 == 0 else -0.5
        for off in ((0.0, -0.5), (inward, 0.0)):
            at = [corner[0] + off[0], corner[1] + off[1]]
            for want in ("dimension", "snap"):
                picked = design.pick(at, want)
                check(picked.get("seen") == "point" and picked.get("corner") is True
                      and abs(picked["at"][0] - corner[0]) <= near
                      and abs(picked["at"][1] - corner[1]) <= near,
                      f"{want} at {at} beside the corner {corner}: {picked}")
        line = design.pick([corner[0], corner[1] - 10.0], "dimension")
        check(line.get("edge_on") is True, f"below the corner {corner}: {line}")
    print("ok   each upper corner is picked and snapped to, the arc below it")

    added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": VIEW,
                            "type": "linear", "along": "vertical",
                            "picks": [top[0], bottom[0]],
                            "at": [top[0][0] - 10.0, (low + high) / 2.0]})
    sheet = design.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]
    entry = next((a for a in sheet["annotations"] if a.get("id") == added["annotation"]), None)
    check(entry and entry.get("broken") is False, f"the dimension is broken: {entry}")
    check(abs(entry["value"] - HEIGHT) <= VALUE, f"the dimension measures {entry['value']}")
    design.close()
    print(f"ok   from an upper to a lower corner {entry['value']:.3f} mm")
    return 0


if __name__ == "__main__":
    sys.exit(main())

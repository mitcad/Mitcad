# SPDX-License-Identifier: MIT
"""Section Analysis on the reported design of GitHub mitcad/Mitcad#764
(mitcad#2668, a follow-up of mitcad#2633; never committed).

The report's archive is in `github-764/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256), the design in it
by its own, copied into the work folder. The design: one body (Body1, F16.b0
in Component1's only placement O1, which does not move it), a bottle lofted
(Loft1) from a 76 x 63 mm rounded rectangle at Z 0 through a 95 x 76 mm one
at Z 114 and circles of 40 and 30 mm at Z 152 and 241, guided along X by two
rails that bulge to X +-48.557 at Z 82.9; its bottom edge rounded (Fillet1),
a 27 mm neck 12 mm up to Z 253 (Extrude1), shelled 2 mm inside with the
neck's end open (Shell1: its inner faces are offset surfaces of the loft's),
the shoulder's edge rounded (Fillet2) and an M27x3 thread modeled on the
neck (Thread1). Shell1 is built with one warning (mitcad#6761): the geometry
kernel's offset of Fillet1's rounding, the wall's inside there, is a face it
can make no triangles of, so the 3D view leaves it out ("faces that could not
be meshed (not drawn)" in the app's log of this design, before that warning
was there too). Body1 is a valid solid all the same, its sections and its box
as below. Body1's box failed there ("bounding box:
GeomAdaptor_Surface::EvalD0: evaluation failed"), so Section Analysis could
neither cut nor measure it (mitcad#2633 boxes faces whose surface has no
value beyond them).

- Each face of Body1 is measured on its own (the `measure` query's area,
  the face integrals Physical Properties sums): the faces whose integral
  fails are named with their surfaces, checked last so that the sections
  and the box below are seen first.
- The `properties` query (what `mitcad-cli info --properties --json` asks)
  gives Body1's box without an error (Physical Properties' box,
  analysis::bounds, boxes a face OCCT's optimal box fails on by its own
  trimmed box, mitcad#2668):
  Z 0 to 253, X at least to the rails' middle points (48.557 mm; the
  rails' splines run past them between their points: 49.876 mm), Y at
  least the 76 mm section's 38, both symmetric about the origin; and the
  box is the body's own: a plane 0.2 mm inside each of its six sides cuts
  the body (an offset face's enclosing box, its basis's poles grown by the
  wall, would reach 2 mm and more past it).
- The `section` query, as the panel measures:
  - the reporter's plane, YZ moved 48 mm along X, cuts the body's outer
    wall where the rails bulge past it: one body cut, its section an area
    and an outline; the same in design coordinates (`world`, the panel's),
    and through a kept analysis on the YZ origin plane with Distance 48 mm
    (`add_analysis`, whose `analyses` entry gives the plane at X 48);
  - YZ itself cuts the bottle lengthwise: the shell's walls, far less than
    a solid's section;
  - XY moved 114 mm (the reporter's other distance, along Z, where the
    loft's 95 x 76 mm section lies) cuts the walls in a ring at least as
    large as the 2 mm ring inside that rounded rectangle (the walls slant
    there, which widens it);
  - YZ moved 114 mm along X (the reporter's other plane, wholly beyond the
    body) cuts nothing: the body kept whole, zero area and outline; flipped,
    it is removed whole.

All in one `mitcad-cli mcp` session, which opens the design once and prints
its time and the features that took a second or more. Skipped when the
folder or the archive is not there.

  python3 section-bounds-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import queue
import subprocess
import sys
import threading
import time
import zipfile

import reported_designs
import test_time_scale

ARCHIVE = "6758c73a"  # the reporter's archive
DESIGN = "36ce2a97"  # the design in it
FOLDER = "github-764"
SKIP = "section bounds reported: skipped"
TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"

BODY = "F16.b0"  # Body1
FEATURES = ["F16", "F17", "F19", "F20", "F21", "F22"]  # Loft1 to Thread1
SHELL = "F20"  # Shell1
# Its one warning, and the one face it paints: Fillet1's rounding, whose wall
# the kernel builds as a face without triangles (above).
UNDRAWN = ("the geometry kernel built the wall of a face broken, so it cannot be drawn there; "
           "try another wall thickness")
ROUNDING = "F17:fillet(E{F16:side(c12[c3,c4])#0|F16:start("
# The rails' bulge along X (their fitted splines' middle points), the neck's
# end, the 95 x 76 mm section's half width along Y, the shell's wall.
BULGE = 48.557
TOP = 253.0
HALF_Y = 38.0
WALL = 2.0
# The 2 mm ring inside the rounded rectangle 95 x 76 mm with 7 mm corners
# at Z 114 (the inner one 91 x 72 with 5 mm corners).
RING = (95.0 * 76.0 - (4.0 - 3.141592653589793) * 49.0) - (91.0 * 72.0 - (4.0 - 3.141592653589793) * 25.0)
PLACE = 0.01  # mm, the box's sides at the design's own places
# How far inside each side of the box a plane must still cut the body: the
# box is the body's own, not an enclosing one (an offset face's, its basis's
# poles grown by the wall, would reach 2 mm and more past the body).
INSIDE = 0.2


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's bytes from the reporter's archive, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.filename.endswith(".mitcad"):
                    continue
                data = archive.read(entry)
                if content_id(data) == DESIGN:
                    return data
        sys.exit(f"FAIL: the archive {ARCHIVE} holds no design {DESIGN}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(actual, expected, tolerance):
    return abs(actual - expected) <= tolerance


def check_shell(feature):
    """Shell1 is built with the one warning of the one face that cannot be
    drawn (above), and nothing else."""
    notices = feature.get("notices") or []
    places = notices[0].get("places") or [] if notices else []
    check(feature.get("status") == "warning" and not feature.get("error") and len(notices) == 1 and
          notices[0].get("level") == "warning" and notices[0].get("message") == UNDRAWN and
          len(places) == 1 and places[0].get("kind") == "face" and places[0].get("body") == BODY and
          str(places[0].get("name")).startswith(ROUNDING),
          f"{SHELL} (Shell1): not built with the one warning of Fillet1's rounding: {feature}")
    print("ok   Shell1 built, its one warning on the wall of Fillet1's rounding, which cannot be drawn")


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace):
        self.log = os.path.join(workspace, "mcp-stderr.txt")
        self.stderr = open(self.log, "wb")
        self.started = time.monotonic()
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env=dict(os.environ, MITCAD_LOG_TIMING="1"))
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()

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
            sys.exit(f"FAIL: {name} {json.dumps(arguments)}: {content}")
        return content

    def answer(self, name, arguments):
        """The tool's content, or its error as text (not a failure)."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            return None, json.dumps(content)
        return content, None

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()
        with open(self.log, encoding="utf-8", errors="replace") as f:
            reported_designs.print_times("the session", time.monotonic() - self.started, f.read())


def check_box(answer):
    """Body1's box from the `properties` query's answer."""
    bodies = [b for b in answer["bodies"] if b["uid"] == BODY]
    check(len(bodies) == 1, f"one entry for {BODY} in the properties: {answer['bodies']}")
    box = bodies[0].get("bbox")
    check(box is not None, f"{BODY} has no box: {bodies[0]}")
    low, high = box["min"], box["max"]
    shown = f"{BODY}'s box {low} - {high}"
    check(near(low[2], 0.0, PLACE) and near(high[2], TOP, PLACE), f"{shown}: not Z 0 to {TOP}")
    check(high[0] >= BULGE - PLACE, f"{shown}: X does not reach the rails' middle points")
    check(near(low[0], -high[0], 2 * PLACE), f"{shown}: X is not symmetric")
    check(high[1] >= HALF_Y - PLACE, f"{shown}: Y does not reach {HALF_Y}")
    check(near(low[1], -high[1], 2 * PLACE), f"{shown}: Y is not symmetric")
    print(f"ok   {shown}, no error")
    return box


class Test:
    def __init__(self, cli, work, data):
        self.cli = cli
        self.work = work
        self.design = os.path.join(work, "reported.mitcad")
        with open(self.design, "wb") as f:
            f.write(data)
        self.session = None
        self.document = None

    def query(self, request):
        return self.session.tool("model_query", {"document": self.document, "query": request})["result"]

    def command(self, command):
        result = self.session.tool("model_command", {"document": self.document, "command": command})["result"]
        return json.loads(result) if isinstance(result, str) else result

    def section(self, plane, what, world=False):
        request = {"query": "section", "plane": plane}
        if world:
            request["world"] = True
        answer = self.query(request)
        bodies = [b for b in answer["bodies"] if b["uid"] == BODY]
        check(len(bodies) == 1, f"{what}: one entry for {BODY}: {answer}")
        return answer, bodies[0]

    def expect_cut(self, plane, what, world=False):
        answer, body = self.section(plane, what, world)
        shown = (f"{what}: cut {answer['cut']}, kept {answer['kept']}, removed {answer['removed']}, "
                 f"{body['faces']} faces, area {body['area']:.4f} mm2, {body['edges']} edges, "
                 f"length {body['length']:.4f} mm")
        check(answer["cut"] == 1 and answer["kept"] == 0 and answer["removed"] == 0, shown)
        check(body["clip"] == "cut", f"{shown}: the body's clip is {body['clip']}")
        check(body["faces"] >= 1 and body["edges"] >= 1, f"{shown}: no section faces or edges")
        check(body["area"] > 0.0 and body["length"] > 0.0, f"{shown}: no area or outline")
        check(near(answer["area"], body["area"], 1e-9 * max(1.0, body["area"])), f"{shown}: the total differs")
        print(f"ok   {shown}")
        return body

    def expect_miss(self, plane, what, side):
        answer, body = self.section(plane, what)
        shown = (f"{what}: cut {answer['cut']}, kept {answer['kept']}, removed {answer['removed']}, "
                 f"area {body['area']}, length {body['length']}")
        check(answer["cut"] == 0, f"{shown}: the plane cut the body")
        check(answer[side] == 1 and body["clip"] == side, f"{shown}: the body not {side} whole")
        check(body["area"] == 0 and body["length"] == 0 and answer["area"] == 0, f"{shown}: a section")
        print(f"ok   {shown}")

    def box_sides(self, box):
        """A plane INSIDE mm inside each side of the box cuts the body."""
        for axis, letter in enumerate("XYZ"):
            for side, sign in ((box["min"], 1.0), (box["max"], -1.0)):
                origin = [0.0, 0.0, 0.0]
                origin[axis] = side[axis] + sign * INSIDE
                normal = [0.0, 0.0, 0.0]
                normal[axis] = 1.0
                self.expect_cut({"origin": origin, "normal": normal},
                                f"{letter} {origin[axis]:.3f} mm, {INSIDE} mm inside the box")

    def kept_plane(self, offset):
        """A kept Section Analysis on YZ moved `offset` along X: its plane."""
        name = self.command({"cmd": "add_analysis",
                             "def": {"type": "section", "plane": "yz", "offset": offset}})["name"]
        entry = [a for a in self.query({"query": "analyses"}) if a["name"] == name]
        check(len(entry) == 1 and "section" in entry[0], f"the analysis {name}: {entry}")
        plane = entry[0]["section"]
        check(all(near(a, b, 1e-9) for a, b in zip(plane["origin"], [offset, 0.0, 0.0])) and
              all(near(a, b, 1e-12) for a, b in zip(plane["normal"], [1.0, 0.0, 0.0])),
              f"{name} on YZ at {offset} mm: its plane {plane}")
        return {"origin": plane["origin"], "normal": plane["normal"]}

    def face_areas(self):
        """Each face's area on its own (the face integrals Physical Properties
        sums, mitcad#2668): every face measured, or the faces whose integral
        fails named with their surfaces."""
        content, error = self.session.answer("model_query", {
            "document": self.document, "query": {"query": "faces", "body": BODY, "limit": 1000}})
        if error is not None:
            print(f"the faces with their areas not listed: {error}")
            return [f"the faces query: {error}"]
        listed = content["result"]
        faces = listed["faces"] if isinstance(listed, dict) else listed
        failed = []
        for face in faces:
            name = face["names"][0] if face.get("names") else None
            if name is None:
                continue
            content, error = self.session.answer("model_query", {
                "document": self.document,
                "query": {"query": "measure", "a": {"body": BODY, "face": name}}})
            if error is not None:
                failed.append(f"{name} ({face.get('surface')}): {error}")
            elif not content["result"]["a"].get("area", 0.0) > 0.0:
                failed.append(f"{name} ({face.get('surface')}): no area")
        surfaces = sorted({str(face.get("surface")) for face in faces})
        if failed:
            print(f"{len(failed)} of {len(faces)} faces not measured (surfaces: {', '.join(surfaces)}):\n  " +
                  "\n  ".join(failed))
        else:
            print(f"ok   each of the {len(faces)} faces measured on its own (surfaces: {', '.join(surfaces)})")
        return failed

    def run(self):
        self.session = Session(self.cli, self.work)
        self.session.request("initialize", {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "mitcad-section-bounds-test", "version": "1"}})
        self.session.notify("notifications/initialized")
        self.document = self.session.tool("document_open", {"path": self.design})["document"]
        for uid in FEATURES:
            feature = self.query({"query": "feature", "uid": uid})
            if uid == SHELL:
                check_shell(feature)
                continue
            check(feature.get("status") == "ok", f"{uid} ({feature.get('name')}): {feature}")
        print("ok   the reported design rebuilds, Thread1's modeled thread too")
        # Checked last, so that the sections and the box are seen first.
        unmeasured = self.face_areas()

        # The reporter's plane: YZ moved 48 mm along X, through the rails'
        # bulge (the outer wall alone: the inner one ends 2 mm short of it).
        at48 = {"origin": [48.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}
        bulge = self.expect_cut(at48, "YZ at 48 mm")
        placed = self.expect_cut(at48, "YZ at 48 mm in design coordinates", world=True)
        check(near(placed["area"], bulge["area"], 1e-6 * bulge["area"]),
              f"YZ at 48 mm: {placed['area']} mm2 in design coordinates, {bulge['area']} mm2 in the body's")
        kept = self.expect_cut(self.kept_plane(48.0), "Section1 on YZ, Distance 48 mm")
        check(near(kept["area"], bulge["area"], 1e-6 * bulge["area"]),
              f"Section1 at 48 mm: {kept['area']} mm2, the fixed plane's {bulge['area']} mm2")

        # Lengthwise through the middle: the shell's walls, a small share of
        # the box's YZ rectangle (a solid's section would fill most of it).
        middle = self.expect_cut("yz", "YZ")
        rectangle = 2.0 * HALF_Y * TOP
        check(middle["area"] < 0.25 * rectangle,
              f"YZ: {middle['area']:.1f} mm2 of the box's {rectangle:.1f} mm2: not the shell's walls")

        # Across at Z 114, the loft's 95 x 76 mm section: the walls' ring.
        across = self.expect_cut({"origin": [0.0, 0.0, 114.0], "normal": [0.0, 0.0, 1.0]}, "XY at 114 mm")
        check(RING - 1.0 <= across["area"] <= 2.0 * RING,
              f"XY at 114 mm: {across['area']:.3f} mm2, not the {WALL} mm walls' ring of {RING:.3f} mm2 or "
              "somewhat more")

        # Wholly beyond the body: YZ moved 114 mm along X.
        self.expect_miss({"origin": [114.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}, "YZ at 114 mm", "kept")
        self.expect_miss({"origin": [114.0, 0.0, 0.0], "normal": [-1.0, 0.0, 0.0]}, "YZ at 114 mm flipped",
                         "removed")
        self.expect_miss(self.kept_plane(114.0), "Section2 on YZ, Distance 114 mm", "kept")
        box = check_box(self.query({"query": "properties"}))
        self.box_sides(box)
        self.session.close()
        check(not unmeasured, f"{len(unmeasured)} faces not measured on their own (above)")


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
    Test(args.cli, work, data).run()
    print("PASS: section bounds on the reported design")
    return 0


if __name__ == "__main__":
    sys.exit(main())

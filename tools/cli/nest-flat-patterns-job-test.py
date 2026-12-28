# SPDX-License-Identifier: MIT
"""A whole sheet-cutting job through OCCT (mitcad#7222):

- three bent parts whose Sheet Rules have a kerf of 0.2 mm, one with a
  round hole, nested on a new cut sheet as Nest Flat Patterns nests them
  and written as DXF: each blank's outline 0.1 mm out, the hole 0.1 mm in,
  the bend lines where they were; the cuts at least the spacing apart and
  from the edges;
- a small plate in the window of a frame, where it fits;
- the files of a cut sheet as designs saved before mitcad#7222 have it, with
  a kerf of its own and with none, byte for byte what MitCad wrote then
  (tests/cut_sheet_saved/, written by the version before it; the kerf note
  in plates.nc.saved has the words of mitcad#7381).

  python3 nest-flat-patterns-job-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
HERE = os.path.dirname(os.path.abspath(__file__))
SAVED = os.path.join(HERE, "tests", "cut_sheet_saved")
EPS = 1e-6
RECT = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
# The blank of a 35 x 20 Face with a 15 mm Flange (tests/cut_sheet_cutting.json).
BLANK = 50.654866776461628


def fail(message):
    sys.exit(f"FAIL {message}")


def check(ok, message):
    if not ok:
        fail(message)


def near(got, want, what, eps=EPS):
    check(abs(got - want) <= eps, f"{what}: {got}, not {want}")


class Job:
    """One `mitcad-cli run` of a script, in a folder of its own."""

    def __init__(self, cli, work, name):
        self.cli = cli
        self.name = name
        self.folder = os.path.join(work, name)
        os.makedirs(self.folder, exist_ok=True)
        self.steps = []

    def add(self, *steps):
        self.steps.extend(steps)

    def path(self, name):
        return os.path.join(self.folder, name)

    def run(self):
        script = self.path("script.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(self.steps, f, indent=1)
        r = subprocess.run([self.cli, "run", script], cwd=self.folder, capture_output=True, text=True,
                           encoding="utf-8", errors="replace", timeout=TIMEOUT)
        if r.returncode != 0:
            fail(f"{self.name}: {r.stdout[-3000:]}\n{r.stderr[-3000:]}")

    def expect(self, query, result, tolerance=EPS):
        self.add({"expect": {"query": query, "tolerance": tolerance, "result": result}})


def rules(kerf=None):
    d = {"type": "sheet_rules", "thickness": 2, "bend_radius": 3, "allowance": {"type": "k_factor", "k": 0.3},
         "reference_side": "back", "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
         "corner_relief": {"type": "round", "width": 2, "depth": 3}}
    if kerf is not None:
        d["kerf"] = kerf
    return {"cmd": "add_feature", "def": d}


def face(sketch, region=RECT):
    return {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
                                          "profiles": [{"sketch": sketch, "region": region}]}}


def flange(face_uid, sketch):
    return {"cmd": "add_feature", "def": {
        "type": "sheet_flange", "body": f"{face_uid}.b0",
        "boundary": {"panel": {"feature": face_uid, "slot": 0},
                     "curve": {"type": "sketch", "sketch": sketch, "segment": "c2[c1,c3]"}},
        "angle": math.pi / 2, "length": {"mode": "tangent", "value": 15}, "position": "inside",
        "offsets": {"start": 0, "end": 0}}}


def entities(path):
    """The ENTITIES of a DXF file: each its type, layer and codes."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    pairs = [(lines[i].strip(), lines[i + 1].strip()) for i in range(0, len(lines) - 1, 2)]
    out, inside, entity = [], False, None
    for i, (code, value) in enumerate(pairs):
        if code == "0":
            if entity is not None:
                out.append(entity)
            entity = None
            if value == "SECTION":
                inside = pairs[i + 1] == ("2", "ENTITIES")
            elif value == "ENDSEC":
                inside = False
            elif inside:
                entity = {"type": value}
        elif entity is not None:
            entity.setdefault("layer" if code == "8" else code, value)
    return out


def loops(lines):
    """The closed loops of LINE entities as boxes (x0, y0, x1, y1)."""
    ends = [((float(e["10"]), float(e["20"])), (float(e["11"]), float(e["21"]))) for e in lines]
    boxes = []
    while ends:
        loop = [ends.pop()]
        points = list(loop[0])
        while True:
            last = points[-1]
            found = next((k for k, (a, b) in enumerate(ends)
                          if math.dist(a, last) < 1e-5 or math.dist(b, last) < 1e-5), None)
            if found is None:
                break
            a, b = ends.pop(found)
            points.append(b if math.dist(a, last) < 1e-5 else a)
        check(math.dist(points[0], points[-1]) < 1e-5, f"an outline is not closed: {points}")
        xs, ys = [p[0] for p in points], [p[1] for p in points]
        boxes.append((min(xs), min(ys), max(xs), max(ys)))
    return sorted(boxes)


def bent_parts(cli, work):
    job = Job(cli, work, "bent")
    job.add(rules(0.2),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0], "width": 35, "height": 20},
            {"cmd": "sketch.add_circle", "sketch": "F2", "center": [-15, 10], "diameter": 4},
            face("F2"), flange("F3", "F2"))
    # The other two without the hole, one 30 wide.
    for k, (sketch, body, height) in enumerate((("F5", "F6", 20), ("F8", "F9", 30))):
        job.add({"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [-30, 60 * (k + 1)], "width": 35,
                 "height": height},
                face(sketch), flange(body, sketch))
    job.add({"expect": {"feature": "F10", "status": "ok", "bodies": 3}})
    job.add({"cmd": "add_cut_sheet", "flat": True, "nest": True, "width": 300, "height": 100, "gap": 4,
             "bodies": [{"body": body, "count": 1} for body in ("F3.b0", "F6.b0", "F9.b0")]})
    sheet = {"query": "cut_sheet", "drawing": "CutSheet1", "geometry": False}
    job.expect(sheet, {"kerf": 0.2, "kerf_from_rules": True, "kerf_notes": [], "warnings": [], "out_of_date": [],
                       "parts": [{"size": [BLANK, 20], "bends": 1, "kerf": 0.2},
                                 {"size": [BLANK, 20], "bends": 1, "kerf": 0.2},
                                 {"size": [BLANK, 30], "bends": 1, "kerf": 0.2}]})
    job.add({"cmd": "export_cut_sheet", "drawing": "CutSheet1", "path": job.path("job.dxf")})
    # A kerf of the sheet's own in place of the rules'.
    job.add({"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "kerf": 1},
            {"cmd": "export_cut_sheet", "drawing": "CutSheet1", "path": job.path("own.dxf")})
    job.run()
    for name, kerf in (("job.dxf", 0.2), ("own.dxf", 1.0)):
        drawn = entities(job.path(name))
        outer = loops([e for e in drawn if e["layer"] == "CUT_OUTER"])
        check(len(outer) == 3, f"{name}: {len(outer)} outer outlines, not 3")
        sizes = sorted(sorted((x1 - x0, y1 - y0)) for x0, y0, x1, y1 in outer)
        for got, want in zip(sizes, ([20, BLANK], [20, BLANK], [30, BLANK])):
            near(got[0], want[0] + kerf, f"{name}: a blank's width")
            near(got[1], want[1] + kerf, f"{name}: a blank's length")
        inner = [e for e in drawn if e["layer"] == "CUT_INNER"]
        check([e["type"] for e in inner] == ["CIRCLE"], f"{name}: the hole: {inner}")
        near(float(inner[0]["40"]), 2 - kerf / 2, f"{name}: the hole's radius")
        bends = [e for e in drawn if e["layer"] not in ("CUT_OUTER", "CUT_INNER")]
        check(len(bends) == 3, f"{name}: {len(bends)} bend lines, not 3")
        for bend in bends:
            length = math.dist((float(bend["10"]), float(bend["20"])), (float(bend["11"]), float(bend["21"])))
            check(min(abs(length - 20), abs(length - 30)) <= EPS, f"{name}: a bend line {length} long")
    # The spacing between two cuts: a path is the middle of its cut, 0.1 mm
    # from its edge.
    outer = loops([e for e in entities(job.path("job.dxf")) if e["layer"] == "CUT_OUTER"])
    for i, a in enumerate(outer):
        check(a[0] >= 4.1 - EPS and a[1] >= 4.1 - EPS and a[2] <= 295.9 + EPS and a[3] <= 95.9 + EPS,
              f"a cut nearer to the edge than the spacing: {a}")
        for b in outer[i + 1:]:
            gap = max(b[0] - a[2], a[0] - b[2], b[1] - a[3], a[1] - b[3])
            check(gap >= 4.2 - EPS, f"two cuts nearer than the spacing: {a} {b}")
    print("ok   three bent parts nested and written with their rules' kerf")


def rectangle(sketch, corner, width, height):
    return {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": width, "height": height}


def in_the_window(cli, work):
    job = Job(cli, work, "window")
    # A frame 100 x 100 with a window of 60 x 60 and a plate of 50 x 40; the
    # sheet has no room for the plate beside the frame.
    job.add(rules(0.2), {"cmd": "sketch.create"}, rectangle("F2", [0, 0], 100, 100), rectangle("F2", [20, 20], 60, 60),
            face("F2"), {"cmd": "sketch.create"}, rectangle("F4", [200, 0], 50, 40), face("F4"))
    job.add({"cmd": "add_cut_sheet", "flat": True, "nest": True, "width": 110, "height": 110, "gap": 3, "sheets": 1,
             "bodies": ["F3.b0", "F5.b0"]})
    # The frame 3.2 from the edges; the plate at the window's lower left
    # corner, two cuts and the spacing from it.
    job.expect({"query": "cut_sheet", "drawing": "CutSheet1", "geometry": False},
               {"warnings": [], "parts": [
                   {"inner": 1, "box": [[3.2, 3.2], [103.2, 103.2]], "overlaps": []},
                   {"inner": 0, "box": [[26.6, 26.6], [76.6, 66.6]], "overlaps": []}]})
    job.expect({"query": "cut_sheet_cutting", "drawing": "CutSheet1", "geometry": False},
               {"ready": True, "problems": []})
    job.run()
    print("ok   a small plate in the window of a frame")


def saved_sheets(cli, work):
    # The design of tests/cut_sheet_cutting.json with its cut sheet as it was
    # nested then: a number for its kerf and nothing new.
    job = Job(cli, work, "saved")
    job.add(rules(), {"cmd": "sketch.create"}, rectangle("F2", [-30, 0], 35, 20),
            {"cmd": "sketch.add_circle", "sketch": "F2", "center": [-15, 10], "diameter": 4}, face("F2"),
            flange("F3", "F2"), {"cmd": "sketch.create"}, rectangle("F5", [0, 40], 30, 15),
            {"cmd": "sketch.add_circle", "sketch": "F5", "center": [15, 47.5], "diameter": 6}, face("F5"))
    job.add({"cmd": "add_cut_sheet", "width": 300, "height": 200, "kerf": 1.5})
    for body, x, y in (("F3.b0", 6 + BLANK / 2, 16), ("F3.b0", 12 + 1.5 * BLANK, 16),
                       ("F6.b0", 18 + 2 * BLANK + 15, 13.5)):
        job.add({"cmd": "add_cut_sheet_parts", "drawing": "CutSheet1", "flat": True, "bodies": [body], "at": [x, y]})
    job.add({"cmd": "post_cut_sheet", "drawing": "CutSheet1", "path": job.path("plates.nc")})
    job.run()
    # A cut sheet without a kerf: a disc of 5 at the top left of 600 x 300.
    disc = Job(cli, work, "disc")
    disc.add({"cmd": "sketch.create", "plane": "xy"},
             {"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [30, 55], "radius": 2.5},
             {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
                                            "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
             {"cmd": "add_cut_sheet", "name": "MultiDisc", "kerf": 0, "bodies": ["F2.b0"]},
             {"cmd": "export_cut_sheet", "drawing": "MultiDisc", "path": disc.path("disc.dxf")},
             {"cmd": "export_cut_sheet", "drawing": "MultiDisc", "path": disc.path("disc.svg")})
    disc.run()
    for made, name in ((job, "plates.nc"), (disc, "disc.dxf"), (disc, "disc.svg")):
        with open(made.path(name), "rb") as f:
            got = f.read().replace(b"\r\n", b"\n")
        with open(os.path.join(SAVED, name + ".saved"), "rb") as f:
            want = f.read().replace(b"\r\n", b"\n")
        if got != want:
            pairs = zip(got.splitlines(), want.splitlines())
            line = next((n for n, (a, b) in enumerate(pairs, 1) if a != b), "the end")
            fail(f"{name} is not as it was written before: first at line {line}")
        print(f"ok   {name} byte for byte as before")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, work = os.path.abspath(args.cli), os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    bent_parts(cli, work)
    in_the_window(cli, work)
    saved_sheets(cli, work)


if __name__ == "__main__":
    main()

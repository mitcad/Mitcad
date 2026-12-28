# SPDX-License-Identifier: MIT
"""Print Appearance (mitcad#6169) with the real kernel: the relief of an
appearance's height image in the 3D print, and what stays smooth.

A plate 120 x 80 x 10 (F1) with a Hole (F2) and its mirrored copy (F3), a
hole cut with a circle (F4), a bore with a modelled thread (F5, F6), one
with a cosmetic thread (F7, F8), a round boss with a cosmetic thread
outside (F9, F10), a gear on top (F11), a pocket with rounded corners (F12,
F13), a snap fit (F14), an emboss (F15, F16) and two patterned copies of the
Hole (F17, mitcad#6519). Its appearance has a height image; the print
appearance's depth is 0.6, its detail 1.

A second plate has five plain holes in a row, a pattern of one, and a
cosmetic Thread feature on the first, a pattern of which alone puts the
thread on the first four; its body is copied after that (mitcad#6744).

- With each Exclude box alone exactly its faces lose the relief: the
  `print_appearance` query's triangles, told apart by where they are.
- The STL file with the relief (the export's print_textures; the 3MF file by
  mitcad-cli's --print-textures) has every point of the smooth faces,
  their edges too, where the file without it has it, to the last bit; the
  other faces have relief. Without a depth, or without the option, the STL
  and 3MF files are the same byte for byte; the volume is as it was.
- On the second plate and its copy Threads leaves out the four threaded
  walls and nothing else: the fifth hole keeps its relief.
- A hole made after the depth was set stays smooth, and so does the bore
  of a body imported from a STEP file.
- The query's `check` finds that the print can have the relief exported.
- A white image with a dark spot lifts a face by the depth, a half white one
  its half.

  python3 print-appearance-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import base64
import json
import math
import os
import struct
import subprocess
import sys
import zlib

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
BODY = "F1.b0"
DEPTH = 0.6
NOTHING = [{"comment": "the design as it is"}]
DEFAULTS = ["holes", "threads", "machine_elements", "fits_and_joints", "print_bed_face"]


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def png(width, height, pixels):
    """A grey PNG of rows of bytes."""
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    rows = b"".join(b"\0" + bytes(row) for row in pixels)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def appearance(name, image, size):
    data = base64.b64encode(image).decode("ascii")
    return {"cmd": "create_appearance", "id": name, "name": name,
            "texture": {"size": size, "projection": "box",
                        "displacement": {"path": "height.png", "data": data, "amount": DEPTH}}}


def plane(z):
    return {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def cylinder(at, diameter, z, height, operation):
    return add({"type": "cylinder", "plane": plane(z), "center": at, "diameter": diameter,
                "height": height, "operation": operation})


def ok(feature):
    return {"expect": {"feature": feature, "status": "ok", "bodies": 1}}


def hole(x, y, z=10):
    return add({"type": "hole", "placement": {"type": "face", "body": BODY, "face": "F1:top",
                                              "points": [[x, y, z]]},
                "diameter": 6, "extent": {"type": "through_all"}})


def plate():
    corners = [f"E{{F12:side{i}|F12:side{(i + 1) % 4}}}" for i in range(4)]
    return [
        add({"type": "box", "plane": "xy", "corner": [0, -40], "length": 120, "width": 80, "height": 10,
             "operation": "new_body"}),
        hole(15, -25),
        add({"type": "mirror", "objects": {"type": "features", "features": ["F2"]},
             "plane": {"type": "origin", "plane": "xz"}}),
        ok("F3"),
        cylinder([35, -25], 8, 0, 10, "cut"),
        cylinder([55, -25], 8.376, 0, 10, "cut"),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F5:side0"}],
             "thread": {"designation": "M10x1.5", "class": "6H"}, "modeled": True}),
        ok("F6"),
        cylinder([75, -25], 8.376, 0, 10, "cut"),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F7:side0"}],
             "thread": {"designation": "M10x1.5", "class": "6H"}, "modeled": False}),
        cylinder([105, -25], 10, 10, 10, "join"),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F9:side0"}],
             "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": False}),
        ok("F10"),
        add({"type": "gear", "kind": "spur", "plane": plane(10), "center": [32, 5], "module": 1.5,
             "teeth": 16, "face_width": 6, "operation": "join"}),
        ok("F11"),
        add({"type": "box", "plane": plane(5), "corner": [60, 0], "length": 30, "width": 25, "height": 5,
             "operation": "cut"}),
        add({"type": "fillet", "body": BODY, "edges": corners, "radius": 5}),
        ok("F13"),
        add({"type": "snap_fit", "body": BODY, "face": "F1:top", "point": [105, 20, 10], "hook": [1, 0, 0],
             "length": 10, "thickness": 2, "width": 6, "catch_depth": 1, "catch_length": 3}),
        ok("F14"),
        {"cmd": "sketch.create", "plane": "xy",
         "frame": {"origin": [0, 0, 10], "x_axis": [1, 0, 0], "y_axis": [0, 1, 0]}},
        {"cmd": "sketch.add_circle", "sketch": "F15", "center": [105, 0], "diameter": 8},
        add({"type": "emboss", "profiles": [{"sketch": "F15", "region": "r{c1}"}],
             "face": {"body": BODY, "face": "F1:top"}, "depth": 1, "mode": "raise"}),
        ok("F16"),
        # The Hole twice more towards its mirrored copy, 20 apart.
        add({"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F2"]},
             "direction1": {"axis": "y", "quantity": 3, "distance": 20}, "distance_type": "spacing"}),
        ok("F17"),
    ]


ROUND = {"hole": (15, -25, 3.0), "mirrored": (15, 25, 3.0), "patterned": (15, -5, 3.0),
         "patterned twice": (15, 15, 3.0), "circle": (35, -25, 4.0),
         "modelled": (55, -25, 5.2), "cosmetic": (75, -25, 4.188), "outside": (105, -25, 5.0)}
Z_SAME = 1e-3


def region(points):
    """The feature a triangle of the plate is of, by where it is (of a mesh
    without relief, or one too low to see)."""
    x, y, z = (sum(p[i] for p in points) / 3.0 for i in range(3))
    if all(p[2] < Z_SAME for p in points):
        return "bed"
    flat = max(p[2] for p in points) - min(p[2] for p in points) < Z_SAME
    above = z > 10 + 2 * Z_SAME
    if not flat:
        for name, (cx, cy, r) in ROUND.items():
            if math.hypot(x - cx, y - cy) < r + 0.3:
                return name
    if above and math.hypot(x - 32, y - 5) < 14.5:
        return "gear"
    if above and 101 < x < 108 and 15 < y < 25:
        return "snap"
    if above and math.hypot(x - 105, y) < 4.3:
        return "emboss"
    if not flat and 60 < x < 90 and 0 < y < 25 and not 65 <= x <= 85 and not 5 <= y <= 20:
        return "corner"
    return "plate"


def stl(path):
    """The triangles of a binary STL file: their corners' bytes."""
    with open(path, "rb") as f:
        data = f.read()
    count = struct.unpack_from("<I", data, 80)[0]
    check(len(data) == 84 + 50 * count, f"{path} is no binary STL file of {count} triangles")
    return [[data[84 + 50 * t + 12 * k:84 + 50 * t + 12 * k + 12] for k in range(1, 4)] for t in range(count)]


def numbers(corners):
    return [struct.unpack("<3f", c) for c in corners]


def volume(triangles):
    total = 0.0
    for a, b, c in map(numbers, triangles):
        total += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                  + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    return total


class Folder:
    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def call(self, *args):
        done = subprocess.run([self.cli, *args], cwd=self.folder, capture_output=True, text=True,
                              timeout=TIMEOUT, check=False)
        check(done.returncode == 0, f"{args} ({done.returncode}):\n{done.stdout}{done.stderr}")
        return done.stdout

    def run(self, name, steps, queries=(), opened=None, save=None):
        def write(file, value):
            with open(self.path(file), "w", encoding="utf-8") as f:
                json.dump(value, f, indent=1)
        write(f"{name}.json", steps)
        args = ["run", f"{name}.json"]
        for i, query in enumerate(queries):
            write(f"{name}-query{i}.json", query)
            args += ["--query", f"{name}-query{i}.json", f"{name}-answer{i}.json"]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        self.call(*args)
        answers = []
        for i in range(len(queries)):
            with open(self.path(f"{name}-answer{i}.json"), encoding="utf-8") as f:
                answers.append(json.load(f))
        return answers

    def ask(self, name, steps, opened, save=None):
        """One run of the design: the answers of the query steps, in turn."""
        with open(self.path(f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        self.call("run", f"{name}.json", "--open", opened, "--answers", f"{name}-answers.json",
                  *(["--save", save] if save else []))
        with open(self.path(f"{name}-answers.json"), encoding="utf-8") as f:
            answers = json.load(f)
        return [answer for step, answer in zip(steps, answers) if "query" in step]

    def read(self, name):
        with open(self.path(name), "rb") as f:
            return f.read()


def relief_regions(answer):
    """Where the faces with relief are, and where the others."""
    states = {"relief": set(), "smooth": set()}
    for group in answer["mesh"]["groups"]:
        at = group["positions"]
        for t in range(0, len(at), 9):
            states[group["state"]].add(region([at[t:t + 3], at[t + 3:t + 6], at[t + 6:t + 9]]))
    return states["relief"], states["smooth"]


# The faces each Exclude box leaves out.
GONE = {"holes": {"hole", "mirrored", "patterned", "patterned twice", "circle", "cosmetic"},
        "threads": {"cosmetic", "outside"},
        "machine_elements": {"gear"},
        "fits_and_joints": {"snap"},
        "print_bed_face": {"bed"},
        "fillets_and_chamfers": {"corner"},
        "emboss": {"emboss"}}


def exclude_cases():
    """The choices of Exclude (none, each box alone, the defaults) and the
    query of each."""
    cases = [[]] + [[kind] for kind in GONE] + [DEFAULTS]
    # The mesh is asked with a depth too small to see: each point is where
    # the face has it.
    return cases, [{"query": "print_appearance", "body": BODY, "mesh": 200000,
                    "setting": {"depth": 0.0001, "detail": 1, "exclude": case}} for case in cases]


def excluded(cases, answers):
    """Each Exclude box alone: exactly its faces have no relief."""
    # A thread's flanks and a gear's are neither planes nor cylinders: some
    # of theirs are smooth whatever is checked.
    all_regions = {"plate", "bed", "hole", "mirrored", "patterned", "patterned twice", "circle", "cosmetic",
                   "outside", "gear", "corner", "snap", "emboss"}
    for case, answer in zip(cases, answers):
        away = set().union(*(GONE[kind] for kind in case)) if case else set()
        relief, smooth = relief_regions(answer)
        relief.discard("modelled")
        smooth.discard("modelled")
        check(relief == all_regions - away,
              f"{case}: relief on {sorted(relief)}, not on {sorted(all_regions - away)}")
        check(smooth - {"gear"} == away - {"gear"}, f"{case}: smooth {sorted(smooth)}, not {sorted(away)}")
        for kind in GONE:
            check(answer["kinds"].get(kind, 0) > 0, f"no face of {kind}: {answer['kinds']}")
        check(answer["relief"] + answer["left_out"] + answer["curved"] == answer["faces"], f"{answer}")
        check((answer["left_out"] > 0) == bool(case), f"{case}: {answer['left_out']} faces left out")
    print(f"ok   {len(cases)} choices of Exclude leave out exactly their faces")


def patterned_thread(here, image):
    """A cosmetic Thread feature patterned alone (mitcad#6744): Threads takes
    the holes it is put on, on the plate and on a copy of its body."""
    apart, away = 20, 200
    along = {"type": "rectangular_pattern", "distance_type": "spacing"}

    def pattern(objects, quantity, distance):
        return add({**along, "objects": objects,
                    "direction1": {"axis": "x", "quantity": quantity, "distance": distance}})

    steps = [
        add({"type": "box", "plane": "xy", "corner": [0, 0], "length": 110, "width": 30, "height": 10,
             "operation": "new_body"}),
        add({"type": "hole", "placement": {"type": "face", "body": BODY, "face": "F1:top",
                                           "points": [[15, 15, 10]]},
             "diameter": 8.5, "extent": {"type": "through_all"}}),
        pattern({"type": "features", "features": ["F2"]}, 5, apart),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F2:hole0.wall"}],
             "thread": {"designation": "M10x1.5", "class": "6H"}, "modeled": False}),
        pattern({"type": "features", "features": ["F4"]}, 4, apart),
        ok("F5"),
        pattern({"type": "bodies", "bodies": [BODY]}, 2, away),
        {"expect": {"feature": "F6", "status": "ok", "bodies": 2}},
        appearance("waves", image, [16, 16])]
    bodies = {BODY: 0, "F6.b0": away}
    # (A depth too small to see, as in `excluded`.)
    answers = here.run("patterned-thread", steps, [
        {"query": "print_appearance", "body": body, "appearance": "waves", "mesh": 100000,
         "setting": {"depth": 0.0001, "detail": 1, "exclude": ["threads"]}} for body in bodies])
    for (body, left), answer in zip(bodies.items(), answers):
        check(answer["kinds"].get("threads") == 4 and answer["left_out"] == 4,
              f"{body}: not the four threaded walls: {answer['kinds']}, {answer['left_out']} left out")
        walls = {"relief": set(), "smooth": set()}
        for group in answer["mesh"]["groups"]:
            at = group["positions"]
            for t in range(0, len(at), 9):
                x, y, z = (sum(at[t + i:t + 9:3]) / 3.0 for i in range(3))
                near = [k for k in range(5)
                        if math.hypot(x - left - 15 - k * apart, y - 15) < 4.25 + 0.01]
                flat = max(at[t + 2:t + 9:3]) - min(at[t + 2:t + 9:3]) < Z_SAME
                walls[group["state"]].add(near[0] if near and not flat else "plate")
        check(walls == {"relief": {4, "plate"}, "smooth": {0, 1, 2, 3}},
              f"{body}: the holes with relief and without: {walls}")
    print("ok   a cosmetic thread patterned alone: its four holes smooth, the plain one not")


def exported(here):
    """The file with the relief: smooth faces to the last bit."""
    plain, textured = stl(here.path("a/plate.stl")), stl(here.path("relief.stl"))
    points = {corner for triangle in textured for corner in triangle}
    smooth = {"bed", "hole", "mirrored", "patterned", "patterned twice", "circle", "modelled", "cosmetic",
              "outside", "gear", "snap"}
    seen = set()
    for triangle in plain:
        where = region(numbers(triangle))
        if where in smooth:
            seen.add(where)
            for corner in triangle:
                check(corner in points, f"a point of the {where} moved: {struct.unpack('<3f', corner)}")
    check(seen == smooth, f"no smooth triangles of {sorted(smooth - seen)}")
    # A bore's wall has only the points it had, and more on its rims.
    known = {corner for triangle in plain for corner in triangle}
    for name in ("hole", "mirrored", "patterned", "patterned twice", "circle", "cosmetic"):
        cx, cy, r = ROUND[name]
        near = [c for c in points if math.hypot(struct.unpack("<3f", c)[0] - cx, struct.unpack("<3f", c)[1] - cy)
                < r + 1e-3]
        check(near and all(c in known or struct.unpack("<3f", c)[2] in (0.0, 10.0) for c in near),
              f"the {name} has points off its rims")
    before, after = volume(plain), volume(textured)
    check(after > before + 0.1 * DEPTH * 9000, f"no relief: {after} mm3, smooth {before}")
    check(len(textured) > len(plain) + 10000, f"{len(textured)} triangles with relief, {len(plain)} smooth")
    print(f"ok   {len(textured)} triangles, smooth faces to the last bit, {after - before:.0f} mm3 of relief")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    here = Folder(os.path.abspath(options.cli), os.path.abspath(options.work))

    waves = png(64, 64, [[int(127.5 + 127.5 * math.sin(math.tau * x / 64) * math.sin(math.tau * y / 64))
                          for x in range(64)] for y in range(64)])
    setting = {"depth": DEPTH, "detail": 1}
    bodies = {"query": "bodies"}
    properties = {"query": "properties", "bodies": [BODY]}
    here.run("plate", plate() + [
        appearance("waves", waves, [16, 16]),
        {"cmd": "set_body_appearance", "uid": BODY, "appearance": "waves"}], save="smooth.mitcad")
    # Without a depth the option changes nothing (files a and b), without the
    # option the depth changes nothing (c, of the design opened with it).
    # (The files' names are in them.) The properties are measured on the
    # saved design: only the setting differs.
    def written(folder, **option):
        os.makedirs(here.path(folder), exist_ok=True)
        return [{"cmd": "export", "path": f"{folder}/plate.{kind}", **option} for kind in ("stl", "3mf")]

    before, listed, after, listed_set = here.ask("smooth", [
        {"query": properties}, {"query": bodies}, *written("a"), *written("b", print_textures=True),
        {"cmd": "set_print_appearance", "uid": BODY, "setting": setting},
        {"query": properties}, {"query": bodies}], opened="smooth.mitcad", save="plate.mitcad")
    check(all("print_appearance" not in b or b["print_appearance"] is None for b in listed),
          f"a print appearance nobody set: {listed}")
    check(before == after, f"the body's properties changed: {before} {after}")
    own = listed_set[0]["print_appearance"]
    check(own["depth"] == DEPTH and own["exclude"] == DEFAULTS and own["own"], f"{own}")

    # The plate with the depth, opened once: its files, each choice of
    # Exclude, whether the print can have the relief exported, and a hole
    # made after the depth was set.
    query = {"query": "print_appearance", "body": BODY}
    cases, exclude = exclude_cases()
    *answers, old, checked, new = here.ask("plate-set", [
        *written("c"), {"cmd": "export", "path": "relief.stl", "print_textures": True},
        *[{"query": q} for q in exclude],
        {"query": query}, {"query": dict(query, check=True)},
        hole(90, -12), {"query": query}], opened="plate.mitcad")
    for name in ("b", "c"):
        for kind in ("stl", "3mf"):
            check(here.read(f"{name}/plate.{kind}") == here.read(f"a/plate.{kind}"),
                  f"plate.{kind} of case {name} is not the one of a")
    print("ok   the files are the same without a depth and without the option")
    here.call("export", "plate.mitcad", "relief.3mf", "--print-textures")
    check(len(here.read("relief.3mf")) > len(here.read("a/plate.3mf")), "no relief in the 3MF file")
    exported(here)
    excluded(cases, answers)
    patterned_thread(here, waves)
    check(checked == old, f"the check changed the answer: {old} {checked}")
    check(new["left_out"] == old["left_out"] + 1 and new["kinds"]["holes"] == old["kinds"]["holes"] + 1,
          f"the later hole has relief: {old} {new}")
    print("ok   a hole made later stays smooth")

    # A body imported from a STEP file: its bore by its shape alone.
    here.run("bore", [
        add({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30, "height": 10,
             "operation": "new_body"}),
        cylinder([20, 15], 8, 0, 10, "cut"),
        {"cmd": "export", "path": "bore.step"}])
    here.run("import", [
        {"cmd": "import_file", "path": "bore.step", "structure": "base", "wrap": False},
        {"expect": {"bodies": 1}},
        appearance("white", png(8, 8, [[0] + [255] * 7] + [[255] * 8] * 7), [10, 10])], [bodies], save="imported.mitcad")
    listed, = here.run("imported", NOTHING, [bodies], opened="imported.mitcad")
    uid = listed[0]["uid"]
    answer, = here.run("textured", [
        {"cmd": "set_body_appearance", "uid": uid, "appearance": "white"},
        {"cmd": "set_print_appearance", "uid": uid, "setting": {"depth": 0.5, "detail": 1}},
        {"cmd": "export", "path": "imported.stl", "print_textures": True}],
        [{"query": "print_appearance", "body": uid}], opened="imported.mitcad")
    check(answer["faces"] == 7 or answer["faces"] == 8, f"{answer}")
    check(answer["relief"] == 5 and answer["kinds"].get("holes", 0) == answer["faces"] - 6, f"{answer}")
    points = [struct.unpack("<3f", c) for t in stl(here.path("imported.stl")) for c in t]
    check(abs(max(p[2] for p in points) - 10.5) < 1e-5, "the white image does not lift the top by the depth")
    check(min(p[2] for p in points) == 0.0, "the print bed face moved")
    bore = [p for p in points if math.hypot(p[0] - 20, p[1] - 15) < 4.001]
    check(bore and all(p[2] in (0.0, 10.0) for p in bore), "the imported bore has relief")
    print("ok   an imported body: its bore smooth, its other faces lifted by the depth")

    # Half black, half white: the white half of a plane by the depth.
    half = png(64, 2, [[0] * 32 + [255] * 32] * 2)
    here.run("half", [
        add({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30, "height": 10,
             "operation": "new_body"}),
        appearance("half", half, [40, 30]),
        {"cmd": "set_body_appearance", "uid": BODY, "appearance": "half"},
        {"cmd": "set_print_appearance", "uid": BODY,
         "setting": {"depth": 0.8, "detail": 1, "scope": "only", "faces": ["F1:top"]}},
        {"cmd": "export", "path": "half.stl", "print_textures": True}])
    points = {struct.unpack("<3f", c) for t in stl(here.path("half.stl")) for c in t}
    inside = [p for p in points if p[2] > 9.9 and 1.5 < p[1] < 28.5]
    white = [p[2] for p in inside if 21 < p[0] < 38.5]
    black = [p[2] for p in inside if 1.5 < p[0] < 19]
    check(white and all(abs(z - 10.8) < 1e-5 for z in white), f"the white half is {min(white)} to {max(white)} high")
    check(black and all(z == 10.0 for z in black), f"the black half is {min(black)} to {max(black)} high")
    print("ok   the white half of a plane rises by the depth, the black half stays")


if __name__ == "__main__":
    main()

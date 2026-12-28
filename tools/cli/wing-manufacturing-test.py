# SPDX-License-Identifier: MIT
"""What is made of a Wing Structure (mitcad#7196) with the real kernel: the
structure of tests/wing_structure.json (cli.wing_structure), its ribs and
spars written, nested, listed and weighed as any body, its wing nowhere
among them, and later features on a rib and a spar.

- Export Face as DXF of a flat rib: one outer loop with the area of the
  wing's section and two holes with the sizes and places of the spars'
  openings, as the body's outline and as the face alone.
- Nest Parts: the balsa ribs, all 2 mm, on one sheet; the plywood root rib,
  3 mm, is told as of another thickness.
- STEP and 3MF of the whole design have the ribs and the spars, with their
  volumes, and name the wing as left out; the wing named itself is written.
- The Bill of Materials (the `parts_list` query) has a row for each rib and
  spar, and its totals are theirs.
- The mass is the structure's alone, also when the wing has a material; with
  the wing as a physical body it is the two together.
- A hole in a rib and a rounded edge of a spar stay through a longer root
  chord and closer ribs, and the hole is in the rib's DXF.

The expected numbers are tools/wing-structure-reference.py's.

  python3 wing-manufacturing-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import bisect
import importlib.util
import json
import math
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
HERE = os.path.dirname(os.path.abspath(__file__))
DENSITY = {"wood_balsa": 0.16, "plywood_birch": 0.68, "carbon_fiber": 1.6, "wood_spruce": 0.45}
WING = "F1.b0"
# The third even rib of the first panel, and the spars' members in it.
RIB, FACE = "F2.b1001003", "F2:inner(1001003)"
BAR = "F2.b2001"
HOLE, ROUND = 6.0, 0.5


def reference():
    """tools/wing-structure-reference.py as a module."""
    path = os.path.join(os.path.dirname(HERE), "wing-structure-reference.py")
    spec = importlib.util.spec_from_file_location("wing_structure_reference", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, expected, relative, what, absolute=0.0):
    """A number within its share, or its distance, of the expected one."""
    good = isinstance(value, (int, float)) and (
        abs(value - expected) <= max(relative * abs(expected), absolute))
    check(good, f"{what}: {value}, expected {expected}")


def run(cli, folder, name, steps):
    """mitcad-cli run of `steps` in `folder`: each step's answer."""
    script, answers = f"{name}.json", f"{name}-answers.json"
    with open(os.path.join(folder, script), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    r = subprocess.run([cli, "run", script, "--answers", answers], cwd=folder,
                       capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(r.returncode == 0, f"{name} ({r.returncode}):\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    with open(os.path.join(folder, answers), encoding="utf-8") as f:
        return json.load(f)


class Steps:
    """A script whose answers are looked up by name."""

    def __init__(self):
        self.steps, self.names = [], {}

    def cmd(self, name, /, **fields):
        self.steps.append({"cmd": name, **fields})
        return self

    def ask(self, key, step):
        self.names[key] = len(self.steps)
        self.steps.append(step)

    def query(self, key, name, **fields):
        self.ask(key, {"query": {"query": name, **fields}})

    def told(self, key, name, **fields):
        self.ask(key, {"cmd": name, **fields})

    def expect(self, **fields):
        self.steps.append({"expect": fields})

    def run(self, cli, folder, name):
        answers = run(cli, folder, name, self.steps)
        check(len(answers) == len(self.steps), f"{name}: {len(answers)} answers of {len(self.steps)} steps")
        return {key: answers[i] for key, i in self.names.items()}


# ---- DXF ----

def entities(path):
    """The ENTITIES section's entities: type, layer and every number by its
    group code; a polyline has its vertices' in its own."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f.read().splitlines()]
    out, inside, previous = [], False, None
    for code, value in zip(lines[::2], lines[1::2]):
        if code == "0":
            if value == "ENDSEC":
                inside = False
            elif inside and value == "POLYLINE":
                out.append({"type": value})
            elif inside and value == "VERTEX":
                out[-1].setdefault("vertices", []).append({})
            elif inside and value != "SEQEND":
                out.append({"type": value})
            previous = value
            continue
        if code == "2" and previous == "SECTION":
            inside, previous = value == "ENTITIES", None
        elif inside and out:
            into = out[-1]["vertices"][-1] if out[-1].get("vertices") else out[-1]
            if code == "8":
                into["layer"] = value
            elif code.isdigit() and 10 <= int(code) <= 79:
                into.setdefault(int(code), []).append(float(value))
    return out


def spline_point(degree, knots, poles, weights, t):
    """A point of a (rational) B-spline, by de Boor's steps."""
    k = min(max(bisect.bisect_right(knots, t) - 1, degree), len(poles) - 1)
    d = [(poles[j][0] * weights[j], poles[j][1] * weights[j], weights[j])
         for j in range(k - degree, k + 1)]
    for r in range(1, degree + 1):
        for j in range(degree, r - 1, -1):
            low, high = knots[j + k - degree], knots[j + 1 + k - r]
            a = (t - low) / (high - low) if high > low else 0.0
            d[j] = tuple((1 - a) * u + a * v for u, v in zip(d[j - 1], d[j]))
    x, y, w = d[degree]
    return (x / w, y / w)


def sampled(e):
    """Points along an entity, close enough for its area."""
    kind = e["type"]
    if kind == "LINE":
        return [(e[10][0], e[20][0]), (e[11][0], e[21][0])]
    if kind in ("CIRCLE", "ARC"):
        first, last = (0.0, 360.0) if kind == "CIRCLE" else (e[50][0], e[51][0])
        last += 360.0 if last <= first else 0.0
        turns = [math.radians(first + (last - first) * i / 2000) for i in range(2001)]
        return [(e[10][0] + e[40][0] * math.cos(a), e[20][0] + e[40][0] * math.sin(a)) for a in turns]
    if kind == "ELLIPSE":
        (cx, cy), (mx, my), ratio = (e[10][0], e[20][0]), (e[11][0], e[21][0]), e[40][0]
        first, last = e[41][0], e[42][0]
        turns = [first + (last - first) * i / 2000 for i in range(2001)]
        return [(cx + math.cos(a) * mx - ratio * math.sin(a) * my,
                 cy + math.cos(a) * my + ratio * math.sin(a) * mx) for a in turns]
    if kind == "SPLINE":
        degree, knots, poles = int(e[71][0]), e[40], list(zip(e[10], e[20]))
        weights = e.get(41) or [1.0] * len(poles)
        first, last = knots[degree], knots[len(poles)]
        return [spline_point(degree, knots, poles, weights, first + (last - first) * i / 4000)
                for i in range(4001)]
    check(kind == "POLYLINE", f"an entity {kind} on a cutting layer")
    points = [(v[10][0], v[20][0]) for v in e["vertices"]]
    return points + points[:1] if int(e.get(70, [0])[0]) & 1 else points


def loops(path, layer):
    """The closed loops on a layer, each a polygon."""
    pieces = [sampled(e) for e in entities(path) if e.get("layer") == layer]
    out = []
    while pieces:
        loop = pieces.pop()
        while math.dist(loop[0], loop[-1]) > 1e-3:
            for i, piece in enumerate(pieces):
                if math.dist(piece[0], loop[-1]) <= 1e-3:
                    loop += pieces.pop(i)[1:]
                    break
                if math.dist(piece[-1], loop[-1]) <= 1e-3:
                    loop += pieces.pop(i)[-2::-1]
                    break
            else:
                check(False, f"{os.path.basename(path)}: a loop on {layer} is open at {loop[-1]}")
        out.append(loop[:-1])
    return out


def check_rib_dxf(ref, path, answer, sheet, holes, what):
    """A rib's DXF seen from the root: the wing's section and its holes,
    from the lower left corner of its box."""
    check((answer["outer"], answer["inner"], answer["laid_flat"]) == (1, len(holes), False),
          f"{what}: loops {answer}")
    outer, inner = loops(path, "CUT_OUTER"), loops(path, "CUT_INNER")
    check((len(outer), len(inner)) == (1, len(holes)),
          f"{what}: {len(outer)} loops on CUT_OUTER and {len(inner)} on CUT_INNER")
    xs, ys = [p[0] for p in sheet], [p[1] for p in sheet]
    near(answer["width"], max(xs) - min(xs), 1e-5, f"{what}: the width")
    near(answer["height"], max(ys) - min(ys), 1e-4, f"{what}: the height")
    near(min(p[0] for p in outer[0]), 0.0, 0, f"{what}: the box's left", 2e-3)
    near(min(p[1] for p in outer[0]), 0.0, 0, f"{what}: the box's bottom", 2e-3)
    near(abs(ref.moments(outer[0])[0]), ref.moments(sheet)[0], 2e-4, f"{what}: the outline's area")
    # From outside, along +z: x aft as in the wing, y down.
    wanted = sorted((c[0] - min(xs), max(ys) - c[1], area) for area, c in holes)
    found = sorted((*ref.moments(p)[1], abs(ref.moments(p)[0])) for p in inner)
    for i, (a, b) in enumerate(zip(found, wanted)):
        near(a[2], b[2], 1e-3, f"{what}: hole {i + 1}'s area")
        near(math.dist(a[:2], b[:2]), 0.0, 0, f"{what}: hole {i + 1}'s distance from its place", 0.01)


# ---- the tests ----

def body_of(key):
    """The number of the first rib group's body."""
    if key in ("root", "tip"):
        return 1000000 + (key == "tip")
    panel, _, n = key[1:].partition(".")
    return 1000000 + int(panel) * 1000 + int(n or 0)


class Expected:
    """Each made body's volume and material, by uid."""

    def __init__(self, ref, **changes):
        self.wing, self.ribs, tube, bar = ref.example(**changes)
        self.volume, self.material = {}, {}
        for key, rib in self.ribs.items():
            uid = f"F2.b{body_of(key)}"
            self.volume[uid] = rib["volume"]
            self.material[uid] = "plywood_birch" if key == "root" else "wood_balsa"
        for spar, members, bore, material in ((1, tube, 5.0, "carbon_fiber"), (2, bar, 0.0, "wood_spruce")):
            for panel, member in enumerate(members, 1):
                uid = f"F2.b{spar * 1000 + panel}"
                self.volume[uid] = ref.member_volume(member, bore)
                self.material[uid] = material
        self.bar = bar[0]
        self.whole = sum(self.volume.values())
        self.masses = {u: v * DENSITY[self.material[u]] * 1e-6 for u, v in self.volume.items()}
        self.mass = sum(self.masses.values())

    def section(self, ref, key):
        """A rib's outline and its holes' areas and centers."""
        rib = self.ribs[key]
        return (ref.outline(self.wing, ref.Plane(self.wing, rib["z"])),
                [(h["area"], h["center"]) for h in rib["holes"]])


def wing_volume(ref, wing):
    """Of a wing whose sides are straight between its stations: a section's
    area is of the second degree in z there, and Simpson's rule exact."""
    def area(z):
        return ref.moments(ref.outline(wing, ref.Plane(wing, z)))[0]

    return sum((b - a) / 6 * (area(a) + 4 * area((a + b) / 2) + area(b))
               for a, b in zip(wing.z, wing.z[1:]))


def left_out(answer, what):
    """The answer names the wing, and it alone, as left out."""
    rows = answer.get("left_out") or []
    check([r["body"] for r in rows] == [WING] and rows[0].get("reason") and rows[0].get("name"),
          f"{what}: left_out {rows}")


def files_and_nest(ref, cli, work, definitions):
    """DXF, nesting, STEP and 3MF of the structure as it is."""
    made = Expected(ref)
    s = Steps()
    for step in definitions:
        s.cmd("add_feature", **{"def": step["def"]})
    s.told("body", "export_face_dxf", body=RIB, face=FACE, path="rib.dxf", units="mm")
    s.told("face", "export_face_dxf", body=RIB, face=FACE, path="rib-face.dxf", units="mm", outline="face")
    s.told("step", "export", path="structure.step")
    s.told("3mf", "export", path="structure.3mf")
    s.told("wing", "export", path="wing.step", bodies=[WING])
    s.query("info", "wing_structure_info", uid="F2")
    balsa = [u for u in made.volume if made.material[u] == "wood_balsa"]
    sheet = [{"kind": "rectangle", "width": 600, "height": 600, "count": 1}]
    s.told("nest", "nest_parts", parts=[{"body": u} for u in balsa], stocks=sheet)
    s.query("nests", "cam_nests")
    s.told("mixed", "nest_parts", parts=[{"body": u} for u in ["F2.b1000000", *balsa]], stocks=sheet)
    a = s.run(cli, work, "files")

    sheet_of_rib, holes = made.section(ref, "p1.3")
    check_rib_dxf(ref, os.path.join(work, "rib.dxf"), a["body"], sheet_of_rib, holes, "a rib's outline")
    check_rib_dxf(ref, os.path.join(work, "rib-face.dxf"), a["face"], sheet_of_rib, holes, "a rib's face")

    for key in ("step", "3mf"):
        check(sorted(a[key]["bodies"]) == sorted(made.volume), f"{key}: bodies {a[key]['bodies']}")
        left_out(a[key], key)
    check(a["wing"]["bodies"] == [WING] and not a["wing"].get("left_out"), f"the wing named: {a['wing']}")
    check(not a["3mf"].get("skipped"), f"3mf: skipped {a['3mf'].get('skipped')}")
    meshes = {m["body"]: m for m in a["3mf"]["meshes"]}
    check(len(meshes) == len(made.volume), f"3mf: {len(meshes)} meshes")
    for uid, mesh in meshes.items():
        near(mesh["volume"], made.volume[uid], 0.03, f"3mf: {mesh['name']}'s volume")

    # Material and thickness of the parts as the structure tells them.
    told = {f"F2.b{r['body']}" if isinstance(r["body"], int) else r["body"]: r for r in a["info"]["ribs"]}
    for uid in ["F2.b1000000", *balsa]:
        check(told[uid]["material"] == made.material[uid], f"{uid} is of {told[uid]['material']}")
        near(told[uid]["thickness"], 3.0 if uid == "F2.b1000000" else 2.0, 1e-9, f"{uid}'s thickness")
    nest = a["nest"]
    near(nest["thickness"], 2.0, 1e-6, "the nest's thickness")
    check((nest["copies"], len(nest["sheets"]), nest["issues"]) == (len(balsa), 1, []), f"the nest: {nest}")
    copies = a["nests"]["nests"][0]["layout"]["copies"]
    check(sorted(c["body"] for c in copies) == sorted(balsa), f"the nest's copies: {copies}")
    for c in copies:
        key = next(k for k in made.ribs if f"F2.b{body_of(k)}" == c["body"])
        xs, ys = zip(*made.section(ref, key)[0])
        for value, wanted, what in zip(c["size"], (max(xs) - min(xs), max(ys) - min(ys), 2.0),
                                       ("length", "width", "thickness")):
            near(value, wanted, 0, f"the nested {c['name']}'s {what}", 0.02)
    issues = a["mixed"]["issues"]
    check(a["mixed"]["copies"] == len(balsa) and [(i["kind"], i["copies"]) for i in issues] == [("thickness", 1)],
          f"the nest with the root rib: {a['mixed']}")

    # The STEP file read into an empty design.
    s = Steps()
    s.cmd("import_file", path="structure.step", structure="base", wrap=False)
    s.query("read", "properties")
    read = s.run(cli, work, "read")["read"]
    check(len(read["bodies"]) == len(made.volume), f"the STEP file has {len(read['bodies'])} bodies")
    for value, wanted in zip(sorted(b["volume"] for b in read["bodies"]), sorted(made.volume.values())):
        near(value, wanted, 2e-5, "a volume in the STEP file")


def parts_and_mass(ref, cli, work, definitions):
    """The Bill of Materials and the mass, the wing a reference and a body."""
    made = Expected(ref)
    # The names the definitions gave their values stand for them in an edit.
    physical = json.loads(re.sub(r'"(\w+) = [^"]*"', r'"\1"', json.dumps(definitions[1]["def"])))
    physical["source_use"] = "physical"
    s = Steps()
    for step in definitions:
        s.cmd("add_feature", **{"def": step["def"]})
    s.query("list", "parts_list")
    s.query("parts", "parts_list", view="parts")
    s.query("mass", "properties")
    s.cmd("set_body_material", uid=WING, material="wood_balsa")
    s.query("reference", "properties")
    s.query("wing", "properties", bodies=[WING])
    s.query("both", "properties", bodies=[WING, RIB])
    s.cmd("edit_feature", uid="F2", **{"def": physical})
    s.query("physical", "properties")
    s.query("physical_parts", "parts_list", view="parts")
    s.told("physical_step", "export", path="physical.step")
    s.cmd("undo")
    s.query("again", "properties")
    a = s.run(cli, work, "parts")

    rows = a["list"]["rows"]
    check(sorted(r["body"] for r in rows) == sorted(made.volume) and all(r["quantity"] == 1 for r in rows),
          f"the parts list: {rows}")
    rows = {r["body"]: r for r in a["parts"]["rows"]}
    check(sorted(rows) == sorted(made.volume), f"the Bill of Materials: {sorted(rows)}")
    for uid, row in rows.items():
        near(row["volume"], made.volume[uid], 2e-5, f"{row['name']}'s volume in the Bill of Materials")
        near(row["mass"], made.masses[uid], 2e-5, f"{row['name']}'s mass in the Bill of Materials")
    totals = a["parts"]["totals"]
    check(totals["quantity"] == len(made.volume), f"the totals: {totals}")
    near(totals["volume"], made.whole, 2e-5, "the Bill of Materials' volume")
    near(totals["mass"], made.mass, 2e-5, "the Bill of Materials' mass")

    for key in ("mass", "reference", "again"):
        left_out(a[key], f"the properties ({key})")
        check(len(a[key]["bodies"]) == len(made.volume), f"the properties ({key}): {len(a[key]['bodies'])} bodies")
        near(a[key]["total"]["volume"], made.whole, 2e-5, f"the structure's volume ({key})")
        near(a[key]["total"]["mass"], made.mass, 2e-5, f"the structure's mass ({key})")
    # A wing asked for by itself is measured, alone and beside a rib.
    solid = wing_volume(ref, made.wing)
    near(a["wing"]["total"]["volume"], solid, 1e-4, "the wing's volume")
    near(a["wing"]["total"]["mass"], solid * 0.16e-6, 1e-4, "the wing's mass")
    near(a["both"]["total"]["volume"], solid + made.volume[RIB], 1e-4, "the wing's and a rib's volume")
    # As a physical body it counts beside the structure, in every list.
    physical = a["physical"]
    check(not physical.get("left_out"), f"a physical wing: left_out {physical.get('left_out')}")
    near(physical["total"]["mass"], made.mass + solid * 0.16e-6, 1e-4, "the mass with a physical wing")
    check(WING in [r.get("body") for r in a["physical_parts"]["rows"]], "a physical wing has no row")
    near(a["physical_parts"]["totals"]["mass"], physical["total"]["mass"], 1e-9,
         "the Bill of Materials' mass with a physical wing")
    check(sorted(a["physical_step"]["bodies"]) == sorted([WING, *made.volume])
          and not a["physical_step"].get("left_out"), f"a physical wing's STEP file: {a['physical_step']}")


def later_features(ref, cli, work, definitions):
    """A hole in a rib and a rounded edge of a bar through an edit."""
    changes = {"root": 350.0, "spacing": 75.0}
    made, edited = Expected(ref), Expected(ref, **changes)
    # Between the two spars' openings before and after the edit, on the
    # line through the quarter chords.
    at = [59.0, 0.0]
    s = Steps()
    for step in definitions:
        s.cmd("add_feature", **{"def": step["def"]})
    s.cmd("add_feature", **{"def": {"type": "cylinder", "plane": {"body": RIB, "face": FACE}, "center": at,
                                    "diameter": HOLE, "height": -20, "operation": "cut", "participants": [RIB]}})
    s.cmd("add_feature", **{"def": {"type": "fillet", "body": BAR,
                                    "edges": ["E{F2:front(2001)|F2:upper(2001)}"], "radius": ROUND}})

    def now(expected):
        """The two bodies less what the features take; the rest untouched."""
        s.expect(feature="Cylinder1", status="ok")
        s.expect(feature="Fillet1", status="ok")
        less = {RIB: math.pi * HOLE ** 2 / 4 * 2.0,
                BAR: (1 - math.pi / 4) * ROUND ** 2 * expected.bar.length}
        for uid in (RIB, BAR, "F2.b1001002", "F2.b2002"):
            s.expect(body=uid, volume=round(expected.volume[uid] - less.get(uid, 0.0), 4), tolerance=2e-5)

    now(made)
    s.told("before", "export_face_dxf", body=RIB, face=FACE, path="hole-before.dxf", units="mm")
    s.cmd("set_parameter", name="RootChord", value=changes["root"])
    s.cmd("set_parameter", name="RibSpacing", value=changes["spacing"])
    now(edited)
    s.told("after", "export_face_dxf", body=RIB, face=FACE, path="hole-after.dxf", units="mm")
    s.query("mass", "properties")
    a = s.run(cli, work, "later")
    for key, expected in (("before", made), ("after", edited)):
        sheet, holes = expected.section(ref, "p1.3")
        holes.append((math.pi * HOLE ** 2 / 4, tuple(at)))
        check_rib_dxf(ref, os.path.join(work, f"hole-{key}.dxf"), a[key], sheet, holes, f"a drilled rib {key} the edit")
    check(len(a["mass"]["bodies"]) == len(edited.volume), f"{len(a['mass']['bodies'])} bodies after the edit")
    left_out(a["mass"], "the properties after the edit")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    with open(os.path.join(HERE, "tests", "wing_structure.json"), encoding="utf-8") as f:
        definitions = [step for step in json.load(f) if step.get("cmd") == "add_feature"]
    check([d["def"]["type"] for d in definitions] == ["wing", "wing_structure"],
          "tests/wing_structure.json is not a wing and its structure")
    ref = reference()
    for test in (files_and_nest, parts_and_mass, later_features):
        test(ref, args.cli, args.work, definitions)
        print(f"{test.__name__}: ok", flush=True)


if __name__ == "__main__":
    main()

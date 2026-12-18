# SPDX-License-Identifier: MIT
"""Fold of the reported flat blank along its bend lines (mitcad#4595, GitHub
mitcad/Mitcad#1562; the reporter's file, never committed).

The report's blank archive is in `github-1562/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), its DXF copied
into the work folder: a chute's flat blank, its outline on layer 0, nine
holes on IV_OUTER_PROFILE and four bend lines on IV_BEND_DOWN. Inserted into
one sketch on the outline's and the holes' layers and into another on the
bend lines' layer, a Face of its one profile (t 4, r 4, K 0.44, as the
report's rules) folds:

- along each bend line alone, its left side fixed, 90 degrees, the bend
  centred on the line (the reporter's Fold);
- along all four, the middle wall fixed (each line's side towards it): the
  short bend at the slot first, then the long straight one, the slanted one
  and the one beside the corner notch, the first and the third towards the
  front so that no two walls meet.

Before mitcad#4595 a fold whose line ends on a relief notch carried its
strip on across the whole blank where other walls lay within the bend's
reach past the notch. Each fold must give one valid sheet whose Flat
Pattern is the blank: its area (within 0.01 mm2, the torn ends' slits are
1e-5 mm wide), its bounds, one region of ten loops, the nine holes where the
DXF has them and each bend's centre line on its DXF bend line, end to end,
the DXF seen as the Flat Pattern lays the Face: from its front, from outside
the sheet, mirrored (mitcad#4967).

A failure names the fold and what went wrong. Skipped when the folder or the
archive is not there.

  python3 sheet-fold-1562-blank-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

import test_time_scale

FOLDER = "github-1562"
BLANK_ARCHIVE = "7f29c94f"  # the flat blank's archive
SKIP = "sheet fold 1562 blank reported: skipped"
TIMEOUT = test_time_scale.limit(1800)
OUTLINE_LAYERS = ["0", "IV_OUTER_PROFILE"]
BEND_LAYER = "IV_BEND_DOWN"
# The blank: its outline less its nine holes (mm2), as the Insert DXF test
# (sheet-convert-formed-1562-reported-test.py) has it.
BLANK_AREA = 106368.692265
HOLES = 9
AREA = 0.01
LENGTH = 1e-3
RIGHT_ANGLE = math.pi / 2
# A point of the middle wall, the one all four bend lines bound.
MIDDLE = (80.0, 100.0)
# The four folds' order and directions, by the bend lines' places: the
# short one at the slot (x about -1), the long straight one (y about -4.7),
# the slanted one and the one beside the corner notch (x about 160).
ORDER = [("slot", -1.0), ("long", 1.0), ("slanted", -1.0), ("corner", 1.0)]

RULES = {"type": "sheet_rules", "thickness": 4, "bend_radius": 4,
         "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
         "bend_relief": {"type": "rectangular", "width": 4, "depth": 4},
         "corner_relief": {"type": "round", "width": 16, "depth": 16}}


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


def find_dxf(work):
    """The blank's DXF copied into `work`, or None (skipped)."""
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
            if content_id(f.read()) != BLANK_ARCHIVE:
                continue
        os.makedirs(work, exist_ok=True)
        with zipfile.ZipFile(path) as z:
            for entry in z.infolist():
                if entry.filename.lower().endswith(".dxf"):
                    dxf = os.path.join(work, "blank.dxf")
                    with open(dxf, "wb") as out:
                        out.write(z.read(entry))
                    return dxf
        fail(f"the archive {BLANK_ARCHIVE} holds no DXF")
    print(f"{SKIP} (no archive {BLANK_ARCHIVE} in {folder})")
    return None


def dxf_entities(path):
    """The DXF's lines and circles: (layer, kind, values)."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f]
    pairs = list(zip(lines[0::2], lines[1::2]))
    out, current, in_entities = [], None, False
    for i, (code, value) in enumerate(pairs):
        if code == "2" and i > 0 and pairs[i - 1] == ("0", "SECTION"):
            in_entities = value == "ENTITIES"
        if not in_entities:
            continue
        if code == "0":
            if current:
                out.append(current)
            current = {"type": value} if value in ("LINE", "CIRCLE") else None
        elif current is not None:
            current.setdefault(code, value)
    if current:
        out.append(current)
    return out


def blank_geometry(path):
    """The DXF's bend lines ((x0, y0), (x1, y1)) and holes ((x, y), r)."""
    bends, holes = [], []
    for e in dxf_entities(path):
        if e["type"] == "LINE" and e.get("8") == BEND_LAYER:
            bends.append(((float(e["10"]), float(e["20"])), (float(e["11"]), float(e["21"]))))
        elif e["type"] == "CIRCLE":
            holes.append(((float(e["10"]), float(e["20"])), float(e["40"])))
    if len(bends) != 4 or len(holes) != HOLES:
        fail(f"the DXF has {len(bends)} bend lines and {len(holes)} holes, not 4 and {HOLES}")
    return bends, holes


def cli(options, args, what):
    result = subprocess.run([options.cli] + args, capture_output=True, text=True,
                            timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    return result.stdout


def write(options, name, value):
    path = os.path.join(options.work, name)
    with open(path, "w", encoding="utf-8") as out:
        json.dump(value, out, indent=1)
    return path


def run(options, name, steps, query, what, open_path=None, save=None):
    """Runs `steps` (on `open_path`), then answers `query`."""
    args = ["run", write(options, f"{name}.json", steps)]
    if open_path:
        args += ["--open", open_path]
    if save:
        args += ["--save", save]
    answer = os.path.join(options.work, f"{name}-answer.json")
    args += ["--query", write(options, f"{name}-query.json", query), answer]
    cli(options, args, what)
    with open(answer, encoding="utf-8") as f:
        return json.load(f)


def setup(options, dxf):
    """The design of the two sketches, the outline's region and the bend
    lines' curves: ((x0, y0), (x1, y1), curve id) each."""
    design = os.path.join(options.work, "blank-sketches.mitcad")
    steps = [{"cmd": "sketch.create"},
             {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf, "layers": OUTLINE_LAYERS},
             {"cmd": "sketch.create"},
             {"cmd": "sketch.import_dxf", "sketch": "F2", "path": dxf, "layers": [BEND_LAYER]}]
    outline = run(options, "setup", steps, {"query": "sketch", "uid": "F1"},
                  "Insert DXF of the blank", save=design)
    # The sketch's regions: the blank (its outline less its holes) and each
    # hole's disc, a region of its own.
    regions = outline.get("regions", [])
    blanks = [r for r in regions if len(r.get("loops", [])) == HOLES + 1]
    discs = [r for r in regions if len(r.get("loops", [])) == 1]
    if len(blanks) != 1 or len(discs) + 1 != len(regions) or len(discs) > HOLES:
        fail(f"the blank's outline and holes make {len(regions)} profiles, "
             f"{[len(r.get('loops', [])) for r in regions]} loops, not one of {HOLES + 1} "
             f"and the holes' discs: {json.dumps(regions)[:600]}")
    if abs(blanks[0].get("area", 0.0) - BLANK_AREA) > 1e-3 * BLANK_AREA:
        fail(f"the blank's profile is {blanks[0].get('area')} mm2, not {BLANK_AREA}")
    regions = blanks
    sketch = run(options, "bend-lines", [{"comment": "The bend lines as inserted."}],
                 {"query": "sketch", "uid": "F2"},
                 "the bend lines' sketch", open_path=design)
    lines = []
    for entity in sketch.get("entities", []):
        geometry = entity.get("geometry") or {}
        if entity.get("type") == "line" and "start" in geometry and "end" in geometry:
            lines.append((tuple(geometry["start"]), tuple(geometry["end"]), entity["id"]))
    if len(lines) != 4:
        fail(f"the bend lines' sketch has {len(lines)} lines: {json.dumps(sketch)[:600]}")
    return design, regions[0]["key"], lines


def distance(p, q):
    return math.hypot(p[0] - q[0], p[1] - q[1])


def same_line(a, b):
    """Whether two segments have the same ends, either way round."""
    return ((distance(a[0], b[0]) <= LENGTH and distance(a[1], b[1]) <= LENGTH)
            or (distance(a[0], b[1]) <= LENGTH and distance(a[1], b[0]) <= LENGTH))


def place(line):
    """A bend line's place in ORDER, by where it lies."""
    (x0, y0), (x1, y1) = line[0], line[1]
    if abs(x0 - x1) <= LENGTH:
        return "slot" if max(x0, x1) < 50.0 else "corner"
    return "long" if abs(y0 - y1) <= LENGTH else "slanted"


def left_of(line, point):
    (x0, y0), (x1, y1) = line[0], line[1]
    return (x1 - x0) * (point[1] - y0) - (y1 - y0) * (point[0] - x0) > 0.0


def circles(value):
    """The circles and arcs in a `flat_pattern` answer's regions."""
    if isinstance(value, dict):
        geometry = value.get("geometry")
        if isinstance(geometry, dict) and geometry.get("type") in ("circle", "arc"):
            yield geometry
            return
        if value.get("type") in ("circle", "arc") and "center" in value and "radius" in value:
            yield value
            return
        for child in value.values():
            yield from circles(child)
    elif isinstance(value, list):
        for child in value:
            yield from circles(child)


def covers(pieces, line):
    """Whether the centre line pieces lie on `line` and cover it end to end."""
    (a, b) = line[0], line[1]
    length = distance(a, b)
    d = ((b[0] - a[0]) / length, (b[1] - a[1]) / length)
    spans = []
    for piece in pieces:
        s, e = piece["start"], piece["end"]
        for p in (s, e):
            if abs((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]) > LENGTH:
                return False
        t = sorted(((s[0] - a[0]) * d[0] + (s[1] - a[1]) * d[1],
                    (e[0] - a[0]) * d[0] + (e[1] - a[1]) * d[1]))
        spans.append(t)
    spans.sort()
    reached = 0.0
    for t0, t1 in spans:
        if t0 > reached + LENGTH:
            return False
        reached = max(reached, t1)
    return bool(spans) and spans[0][0] <= LENGTH and reached >= length - LENGTH


def seen(p):
    """A point of the sketch as the Flat Pattern lays it: seen from the front,
    from outside the sheet, a Face's blank is its sketch mirrored, x reversed
    (mitcad#4967)."""
    return [-p[0], p[1]]


def check_flat(flat, folded, holes, bounds, what):
    """The Flat Pattern answer `flat` is the blank, with a bend along each
    line of `folded` (all in the sketch's coordinates, compared as seen())."""
    bounds = {"min": [-bounds["max"][0], bounds["min"][1]],
              "max": [-bounds["min"][0], bounds["max"][1]]}
    holes = [(seen(center), radius) for center, radius in holes]
    folded = [[seen(line[0]), seen(line[1])] + list(line[2:]) for line in folded]
    if flat.get("status") != "valid":
        fail(f"{what}: the Flat Pattern is not valid: {json.dumps(flat)[:1500]}")
    if abs(flat.get("area", 0.0) - BLANK_AREA) > AREA:
        fail(f"{what}: the Flat Pattern's area is {flat.get('area')} mm2, not {BLANK_AREA}")
    got = flat.get("bounds", {})
    for key in ("min", "max"):
        if distance(got.get(key, [math.inf, math.inf]), bounds[key]) > LENGTH:
            fail(f"{what}: the Flat Pattern's bounds are {got}, not {bounds}")
    regions = flat.get("regions", [])
    if len(regions) != 1 or len(regions[0].get("loops", [])) != HOLES + 1:
        fail(f"{what}: the Flat Pattern has {len(regions)} regions, "
             f"{[len(r.get('loops', [])) for r in regions]} loops, not one of {HOLES + 1}")
    found = list(circles(regions))
    for center, radius in holes:
        if not any(distance(c["center"], center) <= LENGTH and abs(c["radius"] - radius) <= LENGTH
                   for c in found):
            fail(f"{what}: the Flat Pattern has no hole of radius {radius} at {center}")
    bends = flat.get("bends", [])
    if len(bends) != len(folded):
        fail(f"{what}: the Flat Pattern has {len(bends)} bends, not {len(folded)}")
    for line in folded:
        if not any(covers(b.get("centerlines", []), line) for b in bends):
            fail(f"{what}: no bend's centre line runs along the bend line {line[0]} - {line[1]}: "
                 f"{json.dumps([b.get('centerlines') for b in bends])[:1500]}")


def fold(options, design, region, folds, what, name, checks):
    """Folds a Face of `region` along `folds` ((curve, side, angle) each)."""
    steps = [{"cmd": "add_feature", "uid": "F3", "name": "BlankRules", "def": RULES},
             {"cmd": "add_feature", "uid": "F4", "name": "Blank",
              "def": {"type": "sheet_face", "rules": "F3",
                      "profiles": [{"sketch": "F1", "region": region}]}},
             {"expect": {"feature": "Blank", "status": "ok"}}]
    for k, (curve, side, angle) in enumerate(folds):
        uid = f"F{5 + k}"
        steps += [{"cmd": "add_feature", "uid": uid, "name": f"BlankFold{k + 1}",
                   "def": {"type": "sheet_fold", "body": "F4.b0",
                           "panel": {"feature": "F4", "slot": 0},
                           "line": {"sketch": "F2", "curve": curve},
                           "stationary_side": side, "angle": angle,
                           "position": "bend_line"}},
                  {"expect": {"feature": f"BlankFold{k + 1}", "status": "ok"}},
                  {"expect": {"bodies": 1}},
                  {"expect": {"query": {"query": "sheet_state", "body": "F4.b0"},
                              "result": {"status": "valid"}}}]
    steps.append({"cmd": "set_flat_pattern", "body": "F4.b0"})
    flat = run(options, name, steps, {"query": "flat_pattern", "body": "F4.b0"}, what,
               open_path=design)
    check_flat(flat, *checks, what)
    print(f"ok   {what}: the Flat Pattern is the blank")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    dxf = find_dxf(options.work)
    if dxf is None:
        return 0
    bends, holes = blank_geometry(dxf)
    design, region, lines = setup(options, dxf)
    # Each sketch line by its DXF bend line.
    matched = []
    for bend in bends:
        line = [line for line in lines if same_line(line, bend)]
        if len(line) != 1:
            fail(f"the bend line {bend} is not one line of the sketch: {lines}")
        matched.append(line[0])
    # The blank's outline: its arcs and lines' extremes in the DXF.
    bounds = {"min": [-399.999161, -101.712452], "max": [249.000431, 308.305697]}
    # The reporter's Fold: each line alone, its left side fixed.
    for line in matched:
        fold(options, design, region, [(line[2], "left", RIGHT_ANGLE)],
             f"the fold along the {place(line)} bend line, its left side fixed",
             f"fold-{place(line)}", ([line], holes, bounds))
    # All four, the middle wall fixed.
    by_place = {place(line): line for line in matched}
    if sorted(by_place) != sorted(p for p, _ in ORDER):
        fail(f"the bend lines are not one each of {[p for p, _ in ORDER]}: {matched}")
    folds = [(by_place[p][2], "left" if left_of(by_place[p], MIDDLE) else "right",
              sign * RIGHT_ANGLE) for p, sign in ORDER]
    fold(options, design, region, folds, "the four folds, the middle wall fixed", "fold-all",
         ([by_place[p] for p, _ in ORDER], holes, bounds))
    return 0


if __name__ == "__main__":
    sys.exit(main())

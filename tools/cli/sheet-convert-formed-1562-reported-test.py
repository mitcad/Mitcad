# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal on the reported `.ipt` sheet-metal samples and Insert
DXF of the reported flat blank (mitcad#4514, GitHub mitcad/Mitcad#1562; never
committed).

The report's archives are in `github-1562/` under MITCAD_MITCAD_REPORTED, each
found by its content id (the first 8 hex digits of its SHA-256), each file in
it by its own, copied into the work folder:

- the samples' archive: four parts made by bending sheet (a tray with a lip
  on its walls, mitred at the corners; a bolted leg with angled flanges; a
  chute; a wrap whose bends a hole and a window cross). Each one's stored
  body is imported (`mitcad-cli import-ipt --bodies-only`), its largest flat
  face picked and converted with no Bend Edges, Development Exact, with the
  rules the report shows (thickness, inside radius, K-factor; the wrap's
  those of its body, see PARTS). The tray and the chute must convert to
  one sheet whose state and Flat Pattern are valid. Before mitcad#4514 the
  tray's walls passed through each other and the chute was refused as a
  bend that is not the strip between its flat faces' edges (its ends not
  straight between the tangent lines' ends). Before mitcad#4602 the wrap
  was refused as a closed loop of bends: a window 140 mm wide crosses a
  whole run of its bends and the panels between them, which meet again in
  the panels on both sides, so each panel of the run is two faces in one
  plane, pieces of one panel. With those pieces its sheet develops, and
  the wrap is still no sheet a conversion can make: its hole of radius
  12.75 mm that crosses the bend between its 15-degree and its 45-degree
  panel is cut straight along the 15-degree panel's normal through the
  bend and on into the 45-degree panel (walls there 30 degrees off square,
  8.7 mm long through the whole thickness), with slivers of a cylinder
  along the wrap's long axis (45 degrees off square, 0.11 mm wide) where
  those walls meet the hole's walls cut square to the 45-degree panel. It
  is refused, naming such a face cut off square beside a flat face. The
  leg is no sheet a
  conversion can make: its end is cut on one plane across both flanges and
  the bend between them, leaning 12.5 degrees off square to the flanges
  (more than the 5 degrees a conversion cuts square), with slivers of faces
  a hundredth of a millimetre to a tenth wide beside it. It is refused,
  naming a face cut off square beside a flat face (before mitcad#4602 the
  refusal named the bend's cylinder, which is not the strip for that
  reason). The refusal stays (mitcad#4668): a sheet's edges are square to
  its faces, and its Flat Pattern cannot develop an end bevelled through
  the thickness;
- the chute's flat blank (a DXF): its outline on layer 0 left open at one
  corner by 1.04e-5 mm, nine holes on IV_OUTER_PROFILE, four bend lines on
  IV_BEND_DOWN. Inserted on the outline's and the holes' layers, it is one
  profile of the blank with its nine holes (before mitcad#4514 none); each
  hole's circle also bounds a profile of its own, its disc (a sketch's
  regions are all the faces of its curves' arrangement, islands too), so
  the sketch has ten profiles: the blank and nine discs. With all layers,
  the bend lines split the blank into profiles of the same total area,
  beside the same nine discs.

Every part and check runs; a failure names the part and what went wrong,
all failures together at the end. Skipped when the folder or an archive is
not there.

  python3 sheet-convert-formed-1562-reported-test.py --cli <mitcad-cli> --work <folder>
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
SAMPLES = "0da57012"  # the samples' archive
BLANK_ARCHIVE = "7f29c94f"  # the flat blank's archive
SKIP = "sheet convert formed 1562 reported: skipped"
TIMEOUT = test_time_scale.limit(1800)

# Each part by its content id: its tag, thickness, inside radius, K-factor
# (the rules the report's screenshots show; the leg's radius the thickness,
# as the other parts have it). The wrap's body is 3 mm thick, its bends'
# inside radius 3 mm (its flat faces 3 apart, its bends' cylinders 3 and 6
# about one axis); the 1 mm rules of the report were never checked, as it
# was refused before the bends' walls were read (and it is refused for its
# hole cut at a slant with any rules).
PARTS = {
    "b98ea3bc": ("tray", 2.5, 2.5, 0.47),
    "52e332b8": ("leg", 4.0, 4.0, 0.44),
    "c22f815a": ("chute", 4.0, 4.0, 0.44),
    "cdd6b914": ("wrap", 3.0, 3.0, 0.44),
}
# The parts refused, each with what its refusal must say.
REFUSED = {
    "leg": "degrees off square to it",
    "wrap": "degrees off square to it",
}
# The blank: its outline less its nine holes (mm2), from the DXF's lines,
# arcs and circles.
BLANK_AREA = 106368.692265
HOLES = 9
# A hole's disc: the circles' radius is 4.5 mm (within 7e-5 mm).
HOLE_AREA = math.pi * 4.5 * 4.5


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


class Failure(Exception):
    """One check that failed; the test goes on with the next part."""


def fail(message):
    raise Failure(message)


def archive(folder, wanted):
    """The archive of content id `wanted` in `folder`, or None."""
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if name.lower().endswith(".zip") and os.path.isfile(path):
            with open(path, "rb") as f:
                if content_id(f.read()) == wanted:
                    return path
    return None


def find_files(work):
    """The parts ({tag: (path, rules)}) and the blank's path, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    samples, blank = archive(folder, SAMPLES), archive(folder, BLANK_ARCHIVE)
    if samples is None or blank is None:
        print(f"{SKIP} (no archive {SAMPLES} or {BLANK_ARCHIVE} in {folder})")
        return None
    os.makedirs(work, exist_ok=True)
    parts = {}
    with zipfile.ZipFile(samples) as z:
        for entry in z.infolist():
            if not entry.filename.lower().endswith(".ipt"):
                continue
            data = z.read(entry)
            found = PARTS.get(content_id(data))
            if found:
                path = os.path.join(work, f"{found[0]}.ipt")
                with open(path, "wb") as out:
                    out.write(data)
                parts[found[0]] = (path, found[1:])
    missing = sorted({p[0] for p in PARTS.values()} - set(parts))
    if missing:
        fail(f"the archive {SAMPLES} holds no {missing}")
    dxf = None
    with zipfile.ZipFile(blank) as z:
        for entry in z.infolist():
            if entry.filename.lower().endswith(".dxf"):
                dxf = os.path.join(work, "blank.dxf")
                with open(dxf, "wb") as out:
                    out.write(z.read(entry))
    if dxf is None:
        fail(f"the archive {BLANK_ARCHIVE} holds no DXF")
    return parts, dxf


def cli(args, what):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    return result.stdout


def convert(options, tag, part, rules):
    thickness, radius, k = rules
    stored = os.path.join(options.work, f"{tag}.mitcad")
    cli([options.cli, "import-ipt", part, "--bodies-only", "--save", stored],
        f"the import of the {tag}'s stored body")
    faces_of = {}
    for line in cli([options.cli, "info", stored, "--names"], f"info {tag}").splitlines():
        if line.startswith("Faces of ") and ": " in line:
            uid, answer = line[len("Faces of "):].split(": ", 1)
            faces_of[uid] = json.loads(answer)
    if len(faces_of) != 1:
        fail(f"{tag}: the import gave {len(faces_of)} bodies: {sorted(faces_of)}")
    body, faces = next(iter(faces_of.items()))
    flat = sorted((f for f in faces if f.get("surface") == "plane"), key=lambda f: -f["area"])
    if not flat:
        fail(f"{tag}: the stored body has no flat face")
    face = flat[0]["names"][0]
    rules_def = {"type": "sheet_rules", "thickness": thickness, "bend_radius": radius,
                 "allowance": {"type": "k_factor", "k": k}, "reference_side": "front",
                 "bend_relief": {"type": "rectangular", "width": thickness, "depth": thickness},
                 "corner_relief": {"type": "round", "width": 4 * thickness,
                                   "depth": 4 * thickness}}
    steps = [
        {"cmd": "add_feature", "uid": "F901", "name": "ReportedRules", "def": rules_def},
        {"cmd": "add_feature", "uid": "F902", "name": "ReportedSheet",
         "def": {"type": "sheet_convert", "rules": "F901", "body": body, "face": face}},
    ]
    refusal = REFUSED.get(tag)
    if refusal:
        steps.append({"expect": {"feature": "ReportedSheet", "status": "error",
                                 "error_contains": refusal}})
        script = os.path.join(options.work, f"{tag}-convert.json")
        with open(script, "w", encoding="utf-8") as out:
            json.dump(steps, out, indent=1)
        cli([options.cli, "run", script, "--open", stored],
            f"the {tag}'s refusal picked on {face}")
        print(f"ok   {tag}: refused from {face}, saying \"{refusal}\"")
        return
    steps += [
        {"expect": {"feature": "ReportedSheet", "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"query": {"query": "sheet_state", "body": body},
                    "result": {"status": "valid"}}},
        {"cmd": "set_flat_pattern", "body": body},
        {"expect": {"query": {"query": "flat_pattern", "body": body},
                    "result": {"status": "valid"}}},
    ]
    script = os.path.join(options.work, f"{tag}-convert.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump(steps, out, indent=1)
    query = os.path.join(options.work, f"{tag}-state-query.json")
    with open(query, "w", encoding="utf-8") as out:
        json.dump({"query": "sheet_state", "body": body}, out)
    answer = os.path.join(options.work, f"{tag}-state.json")
    cli([options.cli, "run", script, "--open", stored,
         "--save", os.path.join(options.work, f"{tag}-converted.mitcad"),
         "--query", query, answer],
        f"the {tag}'s conversion picked on {face}")
    print(f"ok   {tag}: converted from {face} (t {thickness}, r {radius}, K {k}), Flat Pattern valid")
    # The part's own bends' inside radii, beside the rules' (mitcad#4595: the
    # leg's rules take the thickness, as the other parts have it; a
    # converted bend keeps the body's own radius, so this only informs).
    with open(answer, encoding="utf-8") as f:
        state = json.load(f)
    own = sorted({round(b["radius"], 4) for b in state.get("bends", []) if "radius" in b})
    agree = all(abs(r - radius) <= 1e-3 for r in own)
    print(f"     {tag}: its own bends' inside radii {own} mm, the rules' {radius} mm"
          f"{'' if agree else ' (they differ)'}")


def regions(options, dxf, layers, what):
    """The sketch's regions after Insert DXF of `dxf` on `layers` (all: None)."""
    command = {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf}
    if layers:
        command["layers"] = layers
    script = os.path.join(options.work, f"blank-{what}.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump([{"cmd": "sketch.create"}, command], out, indent=1)
    query = os.path.join(options.work, "sketch-query.json")
    with open(query, "w", encoding="utf-8") as out:
        json.dump({"query": "sketch", "uid": "F1"}, out)
    answer = os.path.join(options.work, f"blank-{what}-answer.json")
    cli([options.cli, "run", script, "--query", query, answer], f"Insert DXF of the blank, {what}")
    with open(answer, encoding="utf-8") as f:
        return json.load(f).get("regions", [])


def near(a, b, relative=1e-3):
    return abs(a - b) <= relative * max(1.0, abs(b))


def is_disc(region):
    """A profile bounded by one closed curve alone with nothing inside it: a
    hole's circle."""
    loops = region.get("loops", [])
    return len(loops) == 1 and len(loops[0]) == 1


def discs_checked(found, what):
    """The profiles of `found` that are not the holes' discs, after checking
    that the nine discs are there, each of a hole's area."""
    discs = [r for r in found if is_disc(r)]
    wrong = [r["area"] for r in discs if not near(r["area"], HOLE_AREA)]
    if len(discs) != HOLES or wrong:
        fail(f"{what}: {len(discs)} profiles inside single closed curves, not {HOLES} "
             f"discs of {HOLE_AREA:.3f} mm2 (other areas: {wrong})")
    return [r for r in found if not is_disc(r)]


def blank(options, dxf):
    found = regions(options, dxf, ["0", "IV_OUTER_PROFILE"], "outline")
    sheet = discs_checked(found, "the blank's outline and holes")
    if len(sheet) != 1:
        fail(f"the blank's outline and holes make {len(sheet)} profiles beside the "
             f"{HOLES} holes' discs, not one ({len(found)} in all)")
    loops = len(sheet[0].get("loops", []))
    if loops != HOLES + 1 or not near(sheet[0]["area"], BLANK_AREA):
        fail(f"the blank's profile has {loops} loops and {sheet[0]['area']} mm2, "
             f"not {HOLES + 1} and {BLANK_AREA}")
    print(f"ok   the blank's outline: one profile of {BLANK_AREA} mm2 with {HOLES} holes, "
          f"beside the holes' {HOLES} discs")
    found = regions(options, dxf, None, "all")
    pieces = discs_checked(found, "the blank with its bend lines")
    total = sum(r["area"] for r in pieces)
    if len(pieces) < 2 or not near(total, BLANK_AREA):
        fail(f"with the bend lines the blank makes {len(pieces)} profiles of {total} mm2 "
             f"beside the holes' discs")
    print(f"ok   the blank with its bend lines: {len(pieces)} profiles of {total:.3f} mm2, "
          f"beside the holes' {HOLES} discs")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    try:
        found = find_files(options.work)
    except Failure as failure:
        sys.exit(f"FAIL: {failure}")
    if found is None:
        return 0
    parts, dxf = found
    failures = []
    checks = [("the blank", lambda: blank(options, dxf))]
    for tag in sorted(parts):
        path, rules = parts[tag]
        checks.append((tag, lambda tag=tag, path=path, rules=rules:
                       convert(options, tag, path, rules)))
    for what, check in checks:
        try:
            check()
        except Failure as failure:
            print(f"FAIL: {failure}")
            failures.append(what)
    if failures:
        sys.exit(f"FAIL: {len(failures)} of {len(checks)} failed: {', '.join(failures)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

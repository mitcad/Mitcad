# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal on the reported `.ipt` sheet-metal samples and Insert
DXF of the reported flat blank (mitcad#4514, GitHub mitcad/Mitcad#1562; never
committed).

The report's archives are in `github-1562/` under MITCAD_MITCAD_REPORTED, each
found by its content id (the first 8 hex digits of its SHA-256), each file in
it by its own, copied into the work folder:

- the samples' archive: four parts made by bending sheet (a tray with a lip
  on its walls, mitred at the corners; a bolted leg with angled flanges; a
  chute; a wrap whose bend a hole crosses). Each one's stored body is
  imported (`mitcad-cli import-ipt --bodies-only`), its largest flat face
  picked and converted with no Bend Edges, Development Exact, with the rules
  the report shows (thickness, inside radius, K-factor). Each must convert to
  one sheet whose state and Flat Pattern are valid. Before mitcad#4514 the
  tray's walls passed through each other, the leg and the chute were refused
  as bends that are not the strip between their flat faces' edges (their
  ends not straight between the tangent lines' ends) and the wrap as a
  closed loop of bends (a bend split by the hole);
- the chute's flat blank (a DXF): its outline on layer 0 left open at one
  corner by 1.04e-5 mm, nine holes on IV_OUTER_PROFILE, four bend lines on
  IV_BEND_DOWN. Inserted on the outline's and the holes' layers, it is one
  profile of the blank with its nine holes (before mitcad#4514 none),
  beside the nine discs inside the holes, which are regions of their own
  (mitcad#4601); with all layers, the bend lines split it into profiles of
  the same total area, the discs as before.

A failure names the part and what went wrong. Skipped when the folder or an
archive is not there.

  python3 sheet-convert-formed-1562-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

FOLDER = "github-1562"
SAMPLES = "0da57012"  # the samples' archive
BLANK_ARCHIVE = "7f29c94f"  # the flat blank's archive
SKIP = "sheet convert formed 1562 reported: skipped"
TIMEOUT = 1800

# Each part by its content id: its tag, thickness, inside radius, K-factor
# (the rules the report's screenshots show; the leg's radius the thickness,
# as the other parts have it).
PARTS = {
    "b98ea3bc": ("tray", 2.5, 2.5, 0.47),
    "52e332b8": ("leg", 4.0, 4.0, 0.44),
    "c22f815a": ("chute", 4.0, 4.0, 0.44),
    "cdd6b914": ("wrap", 1.0, 1.0, 0.44),
}
# The blank: its outline less its nine holes (mm2), from the DXF's lines,
# arcs and circles.
BLANK_AREA = 106368.692265
HOLES = 9


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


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
    cli([options.cli, "run", script, "--open", stored,
         "--save", os.path.join(options.work, f"{tag}-converted.mitcad")],
        f"the {tag}'s conversion picked on {face}")
    print(f"ok   {tag}: converted from {face} (t {thickness}, r {radius}, K {k}), Flat Pattern valid")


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


def discs_apart(found):
    """The sketch's regions split into the blank's profiles and the holes'
    discs. A sketch's regions are the faces of its curves' arrangement, so
    the inside of each hole is a region of its own (a circle in an outline
    can be extruded by itself): a disc is a region of one loop that is a
    hole of another region (loops are lists of segment keys, which carry no
    direction, so a disc's loop and the hole it fills have the same keys)."""
    def keys(loop):
        return tuple(sorted(loop))
    holes = {keys(loop) for r in found for loop in r.get("loops", [])[1:]}
    discs, profiles = [], []
    for r in found:
        loops = r.get("loops", [])
        (discs if len(loops) == 1 and keys(loops[0]) in holes else profiles).append(r)
    return profiles, discs


def blank(options, dxf):
    found = regions(options, dxf, ["0", "IV_OUTER_PROFILE"], "outline")
    profiles, discs = discs_apart(found)
    if len(profiles) != 1 or len(discs) != HOLES:
        fail(f"the blank's outline and holes make {len(profiles)} profiles and "
             f"{len(discs)} holes' discs, not one and {HOLES}")
    loops = len(profiles[0].get("loops", []))
    if loops != HOLES + 1 or not near(profiles[0]["area"], BLANK_AREA):
        fail(f"the blank's profile has {loops} loops and {profiles[0]['area']} mm2, "
             f"not {HOLES + 1} and {BLANK_AREA}")
    print(f"ok   the blank's outline: one profile of {BLANK_AREA} mm2 with {HOLES} holes "
          f"(and the {HOLES} holes' discs)")
    found = regions(options, dxf, None, "all")
    profiles, discs = discs_apart(found)
    total = sum(r["area"] for r in profiles)
    if len(profiles) < 2 or len(discs) != HOLES or not near(total, BLANK_AREA):
        fail(f"with the bend lines the blank makes {len(profiles)} profiles of {total} mm2 "
             f"and {len(discs)} holes' discs")
    print(f"ok   the blank with its bend lines: {len(profiles)} profiles of {total:.3f} mm2")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    found = find_files(options.work)
    if found is None:
        return 0
    parts, dxf = found
    blank(options, dxf)
    for tag in sorted(parts):
        path, rules = parts[tag]
        convert(options, tag, path, rules)
    return 0


if __name__ == "__main__":
    sys.exit(main())

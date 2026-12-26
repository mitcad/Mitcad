# SPDX-License-Identifier: MIT
"""Insert Mesh with Convert to solid on the reported STL files of GitHub
mitcad/Mitcad#1119 (mitcad#3339; never committed).

The report's archive is in `github-1119/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), its five
binary STL files by their own. Every edge of each file is on exactly two
triangles at the file's exact coordinates (checked here first), yet
Faceted solid's nearest-vertex weld at 0.01 mm left two of them open and
not manifold: close corners that no edge joins were welded together. A mesh
that is closed as read keeps its topology while welding since mitcad#3339
(`core/model-leaves/src/features/mesh_convert/faceted.rs`, `weld_mesh`).

Each file is run as the application's Insert Mesh with Convert to solid
runs it (`MainWindow::convertInsertedMeshes`; Convert Mesh's panel submits
the same feature): `import_file` in millimetres (`unit_mm` 1, the mesh
body `F1.b0`), `add_feature` `mesh_convert` in Faceted solid mode with the
weld tolerance and a merge angle of 0.5 degrees, and `merge_undo` from the
depth before the import (the insertion one undo step). A conversion must
then show:

- the feature ok (its kernel build, validity and volume checks passed,
  `features/mesh_convert.rs`, `faceted_output`) and its body `F2.b0` a
  solid, shown;
- the solid's volume the file's own (the signed volume of its triangles)
  within twice the weld tolerance times the file's area (the weld moves no
  corner further than the tolerance, and a face's corners lie within it of
  its plane), its box the file's within twice the tolerance;
- the mesh body `F1.b0` kept, hidden, still a mesh;
- one undo taking the whole insertion out.

All five files must convert at the panel's defaults (0.01 mm, 0.5
degrees): the two of the report's weld failure, and since mitcad#3476 the
three that the weld kept closed but the geometry kernel then found
invalid (`faceted.rs`: straight edges that crossed their faces, slivers
left in by a sliver step stuck on one pair, faces' planes that left
corners several times the tolerance off them). Every file is run at 0.01 and
0.1 mm; where one is refused, at 0.001 mm too (a weld failure and a failure
to build the faces apart). A refusal must be the conversion's (never the
import's), say why in words (no ids, numbered faces or points), and never
come from the weld: each file is closed and manifold as read, so the weld
must keep it so. One line per run says what happened and at which stage
(weld, orientation, faces, boundary build, validity, volume), also written
to `results.tsv` in the work folder; a refusal's agents' detail follows
it (for an invalid solid the geometry kernel's findings by face and those
faces' measures, mitcad#3476).

The weld's own refusals stay: the first of them with one triangle left out is
refused as open, and one with a small closed tent of four extra triangles on
one of its edges (that edge then on four triangles) as not manifold, both at
the weld stage, in words.

Skipped when the folder or the archive is not there.

  python3 mesh-weld-closed-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import struct
import subprocess
import sys
import time
import zipfile

import test_time_scale

ARCHIVE = "6f4ebae2"  # the reporter's archive
# The five STL files by content id, all of which must convert at the
# defaults: the first two the report's weld failure, the other three once
# refused at the validity stage at 0.01 and 0.1 mm (mitcad#3476).
REQUIRED = ["ad6da925", "f515a0ff", "6628dc84", "795cc1ac", "c8c52f7d"]
OTHERS = []
FOLDER = "github-1119"
SKIP = "mesh weld closed reported: skipped"
TIMEOUT = test_time_scale.limit(1800)  # seconds per run

DEFAULT_WELD = 0.01
WELDS = [0.01, 0.1]
FINER_WELD = 0.001
ANGLE = "0.5 deg"

# The agents' detail that follows the message of a closed-solid refusal.
DETAIL = " (the geometry kernel's first note: "

# What a person's message must not name (docs/ui-conventions.md, "What a
# message says"; as mesh-convert-corpus-test.py checks them).
LEAKS = [
    re.compile(r"\b[EVr]\{"),  # a topological name
    re.compile(r"\bF\d+(\.b\d+)?\b"),  # a feature's or a body's uid
    re.compile(r"\b[kpcr]\d+\b"),  # a sketch's entity, constraint or region
    re.compile(r"\b\w+:\w+\("),  # a face name such as F2:import(
    re.compile(r"#\d+"),  # a numbered item
    re.compile(r"\b(face|edge|vertex|triangle|shell|wire|solid)\s+(no\.?\s*)?\d+\b", re.I),
    re.compile(r"\(\s*-?\d+(\.\d+)?\s*,\s*-?\d+(\.\d+)?\s*,\s*-?\d+(\.\d+)?\s*\)"),  # a point
]
SAYS_WHY = re.compile(r"no geometry was converted|Faceted solid (needs|takes)|encloses? no volume|"
                      r"cannot be oriented|shells of the mesh")

# The stage of Faceted solid that refused, by its message
# (core/model-leaves/src/features/mesh_convert/faceted.rs and mesh_convert.rs).
STAGES = [
    ("weld", re.compile(r"after welding")),
    ("size", re.compile(r"Faceted solid takes at most|a closed mesh has at least")),
    ("orientation", re.compile(r"cannot be oriented|encloses? no volume|shells of the mesh")),
    ("boundary build", re.compile(r"do not build a closed solid|the faceted solid: ")),
    ("validity", re.compile(r"is not valid")),
    ("volume", re.compile(r"volume .* is not the mesh's")),
    ("faces", re.compile(r"a face|an edge of a face")),
]


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def check(condition, message):
    if not condition:
        print(f"mesh weld closed reported: FAILED: {message}")
        sys.exit(1)


def find_files():
    """The STL files' bytes by content id from the reporter's archive, or None."""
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
        files = {}
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if entry.filename.lower().endswith(".stl"):
                    data = archive.read(entry)
                    files[content_id(data)] = data
        missing = [i for i in REQUIRED + OTHERS if i not in files]
        check(not missing, f"the archive {ARCHIVE} holds no STL files {missing}")
        return files
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def read_stl(data, what):
    """A binary STL's triangles, each three (x, y, z) tuples of its floats."""
    check(len(data) >= 84, f"{what}: {len(data)} bytes, not a binary STL")
    count = struct.unpack_from("<I", data, 80)[0]
    check(len(data) == 84 + 50 * count, f"{what}: {count} triangles do not fit its {len(data)} bytes")
    triangles = []
    for t in range(count):
        values = struct.unpack_from("<12f", data, 84 + 50 * t)
        triangles.append((values[3:6], values[6:9], values[9:12]))
    return triangles


def write_stl(path, triangles):
    """Triangles as a binary STL (normals left zero: readers compute them)."""
    out = bytearray(b"mitcad test".ljust(80, b"\0"))
    out += struct.pack("<I", len(triangles))
    for a, b, c in triangles:
        out += struct.pack("<12fH", 0.0, 0.0, 0.0, *a, *b, *c, 0)
    with open(path, "wb") as f:
        f.write(out)


def measure(triangles, what):
    """The file's own shape: closed and manifold at exact coordinates (every
    edge on two triangles), its volume, area and box."""
    index = {}
    uses = {}
    volume = 0.0
    area = 0.0
    for a, b, c in triangles:
        ids = [index.setdefault(p, len(index)) for p in (a, b, c)]
        check(len(set(ids)) == 3, f"{what}: a triangle with two corners at one point")
        for i in range(3):
            edge = tuple(sorted((ids[i], ids[(i + 1) % 3])))
            uses[edge] = uses.get(edge, 0) + 1
        u = [b[k] - a[k] for k in range(3)]
        v = [c[k] - a[k] for k in range(3)]
        cross = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        area += math.sqrt(sum(x * x for x in cross)) / 2.0
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
                   a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    single = sum(1 for n in uses.values() if n == 1)
    over = sum(1 for n in uses.values() if n > 2)
    check(single == 0 and over == 0, f"{what}: not closed as read ({single} edges of one triangle, "
          f"{over} of more than two): not the file this test was written for")
    points = list(index)
    low = [min(p[k] for p in points) for k in range(3)]
    high = [max(p[k] for p in points) for k in range(3)]
    return {"volume": abs(volume), "area": area, "min": low, "max": high, "triangles": len(triangles),
            "vertices": len(points), "edges": len(uses)}


def stage_of(text):
    for stage, pattern in STAGES:
        if pattern.search(text):
            return stage
    return "other"


def refusal(output):
    """The add_feature step's refusal (steps[1]) from mitcad-cli's error
    line, the feature's name before it taken off; None when another step
    failed."""
    for line in output.splitlines():
        m = re.search(r"steps\[(\d+)\]: (.*)$", line)
        if not m:
            continue
        if m.group(1) != "1":
            return None
        text = re.sub(r"^\S+?: ", "", m.group(2), count=1)  # ConvertMesh1:
        return text.split(DETAIL, 1)[0]
    return None


def agents_detail(output):
    """What the refusal tells agents beyond the person's message (the
    geometry kernel's note, or for an invalid solid the checker's findings
    by face and those faces' measures, mitcad#3476), or an empty text."""
    for line in output.splitlines():
        m = re.search(r"steps\[1\]: (.*)$", line)
        if m and DETAIL in m.group(1):
            return m.group(1).split(DETAIL, 1)[1].rstrip(")")
    return ""


def insert_steps(path, weld, shape):
    """Insert Mesh with Convert to solid, then what a conversion must show."""
    volume_tolerance = (2.0 * weld * shape["area"]) / shape["volume"] + 1e-5
    box_tolerance = 2.0 * weld + 1e-3
    return [
        {"cmd": "import_file", "path": path, "unit_mm": 1},
        {"cmd": "add_feature",
         "def": {"type": "mesh_convert", "body": "F1.b0", "tolerance": f"{weld} mm", "mode": "faceted",
                 "angle": ANGLE}},
        {"cmd": "merge_undo", "depth": 0, "label": "Insert file"},
        {"expect": {"feature": "ConvertMesh1", "status": "ok"}},
        {"expect": {"bodies": 2}},
        # The bodies query writes `visible` only for a hidden body (false):
        # the solid is shown when its entry has no `"visible": false`.
        {"expect": {"query": {"query": "bodies", "properties": True},
                    "some": {"uid": "F2.b0", "kind": "solid"}, "none": {"uid": "F2.b0", "visible": False}}},
        {"expect": {"query": {"query": "bodies"}, "some": {"uid": "F1.b0", "mesh": True, "visible": False}}},
        {"expect": {"body": "F2.b0", "volume": shape["volume"], "tolerance": volume_tolerance}},
        {"expect": {"body": "F2.b0", "bbox": {"min": shape["min"], "max": shape["max"]},
                    "tolerance": box_tolerance}},
        {"expect": {"body": "F1.b0", "faces": 1, "edges": 0}},
        {"cmd": "undo"},
        {"expect": {"bodies": 0}},
    ]


def run(cli, work, name, steps):
    """mitcad-cli run on the steps: (exit code, output, seconds) or None on a time-out."""
    script = os.path.join(work, f"{name}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    start = time.monotonic()
    try:
        done = subprocess.run([cli, "run", script], capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=TIMEOUT, cwd=work, check=False)
    except subprocess.TimeoutExpired:
        return None
    output = done.stdout + done.stderr
    with open(os.path.join(work, f"{name}.out"), "w", encoding="utf-8") as f:
        f.write(output)
    return done.returncode, output, time.monotonic() - start


def convert(cli, work, file_id, weld, shape, results, problems):
    """One file at one weld; True when it converted."""
    name = f"{file_id}-{weld:g}"
    path = os.path.join(work, f"{file_id}.stl")
    done = run(cli, work, name, insert_steps(path, weld, shape))
    if done is None:
        results.append((file_id, f"{weld:g}", "timed out", "", f"after {TIMEOUT} s"))
        problems.append(f"{file_id} at {weld:g} mm: no result in {TIMEOUT} s")
        return False
    code, output, seconds = done
    if code == 0:
        results.append((file_id, f"{weld:g}", "converted", "",
                        f"{shape['triangles']} triangles, volume {shape['volume']:.3f} mm3 kept, {seconds:.0f} s"))
        return True
    text = refusal(output)
    if text is None:
        tail = " | ".join(output.strip().splitlines()[-3:])[:600]
        results.append((file_id, f"{weld:g}", "failed", "", tail))
        problems.append(f"{file_id} at {weld:g} mm: not a refusal of the conversion: {tail}")
        return False
    stage = stage_of(text)
    results.append((file_id, f"{weld:g}", "refused", stage, f"{text} ({seconds:.0f} s)"))
    detail = agents_detail(output)
    if detail:
        # For the log: where the boundary goes wrong (mitcad#3476).
        print(f"mesh weld closed reported: {file_id} at {weld:g} mm: agents' detail: {detail[:4000]}")
    leaks = [m.group(0) for p in LEAKS for m in [p.search(text)] if m]
    if leaks:
        problems.append(f"{file_id} at {weld:g} mm: the refusal names {leaks}: {text}")
    elif not SAYS_WHY.search(text):
        problems.append(f"{file_id} at {weld:g} mm: the refusal does not say why in words: {text}")
    if stage == "weld":
        problems.append(f"{file_id} at {weld:g} mm: closed and manifold as read, refused by the weld: {text}")
    return False


def refused_by_weld(cli, work, name, triangles, wanted, results, problems):
    """A changed copy of a reported file that the weld must refuse with `wanted` in words."""
    path = os.path.join(work, f"{name}.stl")
    write_stl(path, triangles)
    steps = [
        {"cmd": "import_file", "path": path, "unit_mm": 1},
        {"cmd": "add_feature",
         "def": {"type": "mesh_convert", "body": "F1.b0", "tolerance": f"{DEFAULT_WELD} mm", "mode": "faceted",
                 "angle": ANGLE}},
    ]
    done = run(cli, work, name, steps)
    if done is None:
        results.append((name, f"{DEFAULT_WELD:g}", "timed out", "", f"after {TIMEOUT} s"))
        problems.append(f"{name}: no result in {TIMEOUT} s")
        return
    code, output, seconds = done
    text = refusal(output) if code != 0 else None
    if text is None:
        tail = " | ".join(output.strip().splitlines()[-3:])[:600]
        results.append((name, f"{DEFAULT_WELD:g}", "converted" if code == 0 else "failed", "", tail))
        problems.append(f"{name}: not refused by the conversion (exit {code}): {tail}")
        return
    stage = stage_of(text)
    results.append((name, f"{DEFAULT_WELD:g}", "refused", stage, f"{text} ({seconds:.0f} s)"))
    if stage != "weld" or wanted not in text:
        problems.append(f"{name}: wanted the weld's refusal saying '{wanted}', got: {text}")
    leaks = [m.group(0) for p in LEAKS for m in [p.search(text)] if m]
    if leaks:
        problems.append(f"{name}: the refusal names {leaks}: {text}")


def with_tent(triangles):
    """The triangles and a small closed tent on the first triangle's edge
    a-b: triangles a-b-d and b-a-e whose apexes stand 2 and 3 mm off the
    surface, closed by d-b-e and a-d-e, so that edge is on four triangles
    and every other on two."""
    a, b, c = triangles[0]
    u = [b[k] - a[k] for k in range(3)]
    v = [c[k] - a[k] for k in range(3)]
    n = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
    size = math.sqrt(sum(x * x for x in n))
    n = [x / size for x in n]
    # w across the edge in the triangle's plane: e stands beside d, not in
    # the plane of a, b and d.
    w = (n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0])
    size = math.sqrt(sum(x * x for x in w))
    w = [x / size for x in w]
    middle = [(a[k] + b[k]) / 2.0 for k in range(3)]
    d = tuple(middle[k] + 2.0 * n[k] for k in range(3))
    e = tuple(middle[k] + 3.0 * n[k] + 1.0 * w[k] for k in range(3))
    # a-b-d, b-a-e and the two triangles that close them: d-b-e and a-d-e.
    # Edges d-e, a-d, b-d, a-e, b-e are then on two triangles each, a-b on four.
    return triangles + [(a, b, d), (b, a, e), (d, b, e), (a, d, e)]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    files = find_files()
    if files is None:
        return 0
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    shapes = {}
    triangles_of = {}
    for file_id in REQUIRED + OTHERS:
        triangles = read_stl(files[file_id], file_id)
        shapes[file_id] = measure(triangles, file_id)
        triangles_of[file_id] = triangles
        with open(os.path.join(work, f"{file_id}.stl"), "wb") as f:
            f.write(files[file_id])
        shape = shapes[file_id]
        print(f"mesh weld closed reported: {file_id}: {shape['triangles']} triangles, {shape['vertices']} "
              f"corners, every edge on two triangles, volume {shape['volume']:.3f} mm3, "
              f"area {shape['area']:.3f} mm2")

    results = []
    problems = []
    for file_id in REQUIRED + OTHERS:
        refused = False
        for weld in WELDS:
            converted = convert(args.cli, work, file_id, weld, shapes[file_id], results, problems)
            refused = refused or not converted
            if file_id in REQUIRED and weld == DEFAULT_WELD and not converted:
                problems.append(f"{file_id}: does not convert at the defaults ({DEFAULT_WELD} mm, {ANGLE})")
        if refused:
            convert(args.cli, work, file_id, FINER_WELD, shapes[file_id], results, problems)

    # Neither is closed as read, so both keep the nearest-vertex weld, which
    # may add the other fault's count to the message ("open (it has holes)
    # and not manifold after welding ...").
    clip = triangles_of[REQUIRED[0]]
    refused_by_weld(args.cli, work, "open", clip[1:], "the mesh is open (it has holes)", results, problems)
    refused_by_weld(args.cli, work, "not-manifold", with_tent(clip), "not manifold after welding", results,
                    problems)

    with open(os.path.join(work, "results.tsv"), "w", encoding="utf-8") as f:
        for row in results:
            f.write("\t".join(row) + "\n")
    for file_id, weld, outcome, stage, what in results:
        at = f" at the {stage} stage" if stage else ""
        print(f"mesh weld closed reported: {file_id} at {weld} mm: {outcome}{at}: {what}")
    check(not problems, "\n  " + "\n  ".join(problems))
    print("mesh weld closed reported: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

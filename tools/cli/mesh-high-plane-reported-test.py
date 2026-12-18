# SPDX-License-Identifier: MIT
"""Save as Mesh at High on the reported design of GitHub mitcad/Mitcad#977
(mitcad#2954; never committed).

The report's archive is in `github-977/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256), the design in it
by its own, copied into the work folder. The body (F371.b0: the upper piece
of a split, then a sweep joined to it, a chamfer and a face offset) failed
Save as Mesh with STL (binary), mm and High: "a face could not be
triangulated (its surface: plane)", while File > Export to 3MF at Medium
wrote it.

- `mitcad-cli info --properties --json` gives the body's box, volume and
  area (its box along the design's axes; the exports below are made in
  design coordinates, as the report's 3MF was).
- Save as Mesh's export (the model's `export` with the body, STL binary in
  mm, refinement High) writes a binary STL: the triangles' count fits the
  file's size, the mesh is closed and each edge is met once each way (two
  triangles, turned alike: no face left out and none turned), its box is
  the body's within the deviation, and its volume the body's within the
  deviation over the body's area.
- At Medium the same STL is closed too, with fewer triangles than at High
  (High keeps its own refinement).
- File > Export's 3MF at Medium, the report's working export, still writes
  the same body: closed, the same box and volume.

Skipped when the folder or the archive is not there.

  python3 mesh-high-plane-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import struct
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
import zipfile

import test_time_scale

ARCHIVE = "04166658"  # the reporter's archive
DESIGN = "07b79776"  # the design in it
FOLDER = "github-977"
SKIP = "mesh high plane reported: skipped"
TIMEOUT = test_time_scale.limit(900)

BODY = "F371.b0"
# The presets' deviations (core/model-base exchange.rs, RefinementPreset).
HIGH = 0.01
MEDIUM = 0.03
# The box's sides: the mesh's points lie on the faces, at most the deviation
# inside the body's own box where a curved face makes the side, and a 32-bit
# float's rounding off in the file.
BOX = 0.05
# The volume: off by at most the deviation over the body's area, and a
# thousandth for the floats.
VOLUME_FLOATS = 1e-3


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


def run_cli(cli, arguments, what):
    try:
        run = subprocess.run([cli] + arguments, capture_output=True, timeout=TIMEOUT, check=False)
    except subprocess.TimeoutExpired:
        sys.exit(f"FAIL: {what} timed out")
    check(run.returncode == 0, f"{what} failed ({run.returncode}): "
          f"{run.stdout.decode(errors='replace')[-2000:]}{run.stderr.decode(errors='replace')[-2000:]}")
    return run.stdout


def body_properties(cli, design):
    """The body's entry of `mitcad-cli info --properties --json`: its kind
    from the report's bodies (the `report` query's `bodies` carry `kind`;
    the `properties` entries do not), its box, volume and area from the
    properties (the box where its occurrence places it)."""
    answer = json.loads(run_cli(cli, ["info", design, "--properties", "--json"], "mitcad-cli info"))
    listed = [b for b in answer["report"]["bodies"] if b["uid"] == BODY]
    check(len(listed) == 1, f"one entry for {BODY} in the report's bodies")
    check(listed[0].get("kind") == "solid", f"{BODY} is not a solid: {listed[0].get('kind')}")
    bodies = [b for b in answer["properties"]["bodies"] if b["uid"] == BODY]
    check(len(bodies) == 1, f"one entry for {BODY} in the properties")
    body = bodies[0]
    for key in ("bbox", "volume", "area"):
        check(key in body, f"{BODY}'s properties have no {key}: {body}")
    print(f"ok   {BODY}: volume {body['volume']:.3f} mm3, area {body['area']:.3f} mm2, "
          f"box {body['bbox']['min']} - {body['bbox']['max']}")
    return body


def read_stl(path):
    """A binary STL's triangles, each three (x, y, z) tuples of its floats."""
    with open(path, "rb") as f:
        data = f.read()
    check(len(data) >= 84, f"{path}: {len(data)} bytes, not a binary STL")
    count = struct.unpack_from("<I", data, 80)[0]
    check(len(data) == 84 + 50 * count, f"{path}: {count} triangles do not fit its {len(data)} bytes")
    triangles = []
    for t in range(count):
        values = struct.unpack_from("<12f", data, 84 + 50 * t)
        triangles.append((values[3:6], values[6:9], values[9:12]))
    return triangles


def local_name(element):
    return element.tag.rsplit("}", 1)[-1]


def transform_of(element):
    """A 3MF transform (m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32:
    a point is the row (x, y, z, 1) times it); identity when left out."""
    text = element.get("transform")
    if not text:
        return (1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0)
    values = tuple(float(v) for v in text.split())
    check(len(values) == 12, f"a 3MF transform of {len(values)} numbers")
    return values


def moved(point, m):
    x, y, z = point
    return (x * m[0] + y * m[3] + z * m[6] + m[9], x * m[1] + y * m[4] + z * m[7] + m[10],
            x * m[2] + y * m[5] + z * m[8] + m[11])


def read_3mf(path):
    """A 3MF's triangles in millimetres, as read_stl gives them: each build
    item's object, its components' objects moved by their transforms and
    the item's."""
    with zipfile.ZipFile(path) as archive:
        model = archive.read("3D/3dmodel.model")
    root = ElementTree.fromstring(model)
    check(root.get("unit", "millimeter") == "millimeter", f"{path}: the unit {root.get('unit')}, not millimetres")
    objects = {}
    for element in root.iter():
        if local_name(element) == "object":
            objects[element.get("id")] = element

    def triangles_of(object_id, transforms, depth=0):
        check(depth < 16 and object_id in objects, f"{path}: no object {object_id}")
        found = []
        for child in objects[object_id]:
            if local_name(child) == "mesh":
                vertices = []
                listed = []
                for element in child.iter():
                    if local_name(element) == "vertex":
                        vertices.append((float(element.get("x")), float(element.get("y")), float(element.get("z"))))
                    elif local_name(element) == "triangle":
                        listed.append(tuple(int(element.get(k)) for k in ("v1", "v2", "v3")))
                for t in transforms:
                    vertices = [moved(p, t) for p in vertices]
                found.extend(tuple(vertices[i] for i in triangle) for triangle in listed)
            elif local_name(child) == "components":
                for component in child:
                    if local_name(component) == "component":
                        found.extend(triangles_of(component.get("objectid"), [transform_of(component)] + transforms,
                                                  depth + 1))
        return found

    triangles = []
    for element in root.iter():
        if local_name(element) == "item":
            triangles.extend(triangles_of(element.get("objectid"), [transform_of(element)]))
    return triangles


def check_mesh(triangles, body, deviation, what):
    """Closed and turned alike, the body's box and volume; its triangles."""
    check(triangles, f"{what}: no triangles")
    index = {}
    edges = {}
    for triangle in triangles:
        ids = [index.setdefault(p, len(index)) for p in triangle]
        if len(set(ids)) < 3:
            continue  # collapsed in the file's floats
        for i in range(3):
            edge = (ids[i], ids[(i + 1) % 3])
            edges[edge] = edges.get(edge, 0) + 1
    unpaired = [e for e, n in edges.items() if n != 1 or edges.get((e[1], e[0]), 0) != 1]
    check(not unpaired, f"{what}: {len(unpaired)} of {len(edges)} edges not met once each way "
          "(a face left out, a face turned or a gap)")
    points = list(index)
    low = [min(p[k] for p in points) for k in range(3)]
    high = [max(p[k] for p in points) for k in range(3)]
    box_low, box_high = body["bbox"]["min"], body["bbox"]["max"]
    for k in range(3):
        check(abs(low[k] - box_low[k]) <= BOX + deviation and abs(high[k] - box_high[k]) <= BOX + deviation,
              f"{what}: its box {low} - {high} is not the body's {box_low} - {box_high}")
    volume = 0.0
    for a, b, c in triangles:
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
                   a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    allowed = deviation * body["area"] + VOLUME_FLOATS * abs(body["volume"])
    check(abs(volume - body["volume"]) <= allowed,
          f"{what}: its volume {volume:.3f} mm3 is not the body's {body['volume']:.3f} mm3 within {allowed:.3f}")
    print(f"ok   {what}: {len(triangles)} triangles, closed, box {low} - {high}, volume {volume:.3f} mm3")
    return len(triangles)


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
    design = os.path.join(work, "reported.mitcad")
    with open(design, "wb") as f:
        f.write(data)
    body = body_properties(args.cli, design)
    common = ["--bodies", BODY, "--unit", "mm", "--coordinates", "design"]

    high = os.path.join(work, "high.stl")
    run_cli(args.cli, ["export", design, high, "--refinement", "high"] + common, "the STL export at High")
    high_triangles = check_mesh(read_stl(high), body, HIGH, "STL at High")

    medium = os.path.join(work, "medium.stl")
    run_cli(args.cli, ["export", design, medium, "--refinement", "medium"] + common, "the STL export at Medium")
    medium_triangles = check_mesh(read_stl(medium), body, MEDIUM, "STL at Medium")
    check(high_triangles > medium_triangles,
          f"High gives {high_triangles} triangles, Medium {medium_triangles}: High is not finer")

    printed = os.path.join(work, "medium.3mf")
    run_cli(args.cli, ["export", design, printed, "--refinement", "medium"] + common, "the 3MF export at Medium")
    check_mesh(read_3mf(printed), body, MEDIUM, "3MF at Medium")

    print("PASS: the reported body as STL at High and Medium and as 3MF at Medium")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""STL and 3MF of the visible bodies on the reported design of GitHub
mitcad/Mitcad#886 (mitcad#3191, mitcad#3371), with the real kernel.

The design (saved with MitCad 0.77.0): a rail clip in one component placed
once, kept as three overlapping bodies in one place: an imported solid
(F1.b0) and Body1 (F3.b0), both hidden, and Body2 (F4.b0), shown, whose end
an Extrude cut (F6) bevels. File > Export wrote All bodies when nothing
was selected, so the print file held the hidden square-ended shell over the
bevel. File > Export's Visible bodies, its start for STL and for 3MF
without plates, sends the model's `export` with `"visible": true`.

The report's archive is in `github-886/` under MITCAD_MITCAD_REPORTED
(the test files' `mitcad-reported/github-886/DIN.Rail.Bracket.zip`,
SHA-256 4d3d0f8f…71, its journal beside it), found by its content id (the
first 8 hex digits of its SHA-256), the design in it by its own (SHA-256
140756b2…30), copied into the work folder.

- `mitcad-cli info --properties --json` gives the three bodies' volumes and
  areas.
- The bevel: the clip's solid features (Extrude1, Extrude2, the cut
  Extrude3 and the joins Extrude4 and Extrude5) compute, and Body2 with the
  cut is smaller than Body2 with the cut suppressed (exact volumes), so the
  body written is the bevelled one.
- STL of the visible bodies: one closed shell (each edge met once each
  way), the volume of Body2 alone within the deviation, its triangles and
  box those of Body2 exported alone (Selected bodies).
- 3MF of the visible bodies, without plates: one part, closed, Body2's
  volume.
- All bodies, chosen explicitly (no `visible`): the hidden bodies too, the
  triangles of the three bodies each exported alone (each closed in its own
  file), their box and their volumes added up. The three overlap in one
  place, so their coincident faces share the file's vertices and the whole
  file is not checked as one closed shell.
- Body2 hidden too: the export of the visible bodies is refused in words
  (`there are no visible bodies to export`) and writes no file.

Skipped when the folder or the archive is not there.

  python3 visible-export-reported-test.py --cli <mitcad-cli> --work <folder>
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

ARCHIVE = "4d3d0f8f"  # the reporter's archive
DESIGN = "140756b2"  # the design in it
FOLDER = "github-886"
SKIP = "visible export reported: skipped"
TIMEOUT = test_time_scale.limit(900)

SHOWN = "F4.b0"  # Body2, bevelled by the cut F6
HIDDEN = ["F1.b0", "F3.b0"]
CUT = "F6"  # Extrude3, the cut that bevels Body2's end
# The clip's solid features: Body1, Body2, the cut and the two joins.
SOLIDS = ["F3", "F4", CUT, "F7", "F8"]
# The least volume the cut takes off Body2 (mm3): far above the kernel's
# volume noise, far below any bevel.
BEVEL = 1.0
# The Medium preset's deviation (core/model-base exchange.rs,
# RefinementPreset), the refinement the exports use.
MEDIUM = 0.03
# The volume: off by at most the deviation over the body's area, and a
# thousandth for the floats.
VOLUME_FLOATS = 1e-3
# The box of the same body's mesh written twice: the file's floats.
BOX = 1e-4


def alone(uid):
    """The file of one body exported alone (Selected bodies)."""
    return f"alone-{uid}.stl"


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
        if not (name.lower().endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.filename.lower().endswith(".mitcad"):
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


def run_cli(cli, arguments, what, succeed=True):
    try:
        run = subprocess.run([cli] + arguments, capture_output=True, timeout=TIMEOUT, check=False)
    except subprocess.TimeoutExpired:
        sys.exit(f"FAIL: {what} timed out")
    out = run.stdout.decode(errors="replace") + run.stderr.decode(errors="replace")
    if succeed:
        check(run.returncode == 0, f"{what} failed ({run.returncode}): {out[-3000:]}")
    else:
        check(run.returncode != 0, f"{what} succeeded: {out[-3000:]}")
    return run.stdout, out


def export(cli, work, design, case, steps, succeed=True):
    """`mitcad-cli run` of `steps` (commands) on the design."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    return run_cli(cli, ["run", script, "--open", design], case, succeed)[1]


def body_properties(cli, design):
    """Each body's entry of `mitcad-cli info --properties --json`, by uid."""
    answer = json.loads(run_cli(cli, ["info", design, "--properties", "--json"], "mitcad-cli info")[0])
    bodies = {b["uid"]: b for b in answer["properties"]["bodies"]}
    for uid in [SHOWN] + HIDDEN:
        check(uid in bodies, f"no properties of {uid}")
        for key in ("volume", "area"):
            check(key in bodies[uid], f"{uid}'s properties have no {key}: {bodies[uid]}")
        print(f"ok   {uid}: volume {bodies[uid]['volume']:.3f} mm3, area {bodies[uid]['area']:.3f} mm2")
    return bodies


def uncut_volume(cli, work, design):
    """Body2's exact volume with the cut suppressed (`mitcad-cli run
    --properties --json` after the script)."""
    script = os.path.join(work, "uncut.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "suppress_feature", "uid": CUT}], f, indent=1)
    answer = json.loads(run_cli(cli, ["run", script, "--open", design, "--properties", "--json"],
                                "Body2 without the cut")[0])
    found = [b for b in answer["properties"]["bodies"] if b["uid"] == SHOWN]
    check(len(found) == 1 and "volume" in found[0], f"no volume of {SHOWN} without the cut: {found}")
    return found[0]["volume"]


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
    """A 3MF transform (a point is the row (x, y, z, 1) times it); identity
    when left out."""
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
    """A 3MF's triangles in millimetres and the number of meshes in it."""
    with zipfile.ZipFile(path) as archive:
        model = archive.read("3D/3dmodel.model")
    root = ElementTree.fromstring(model)
    check(root.get("unit", "millimeter") == "millimeter", f"{path}: the unit {root.get('unit')}, not millimetres")
    objects = {}
    for element in root.iter():
        if local_name(element) == "object":
            objects[element.get("id")] = element
    meshes = [o for o in objects.values() if any(local_name(c) == "mesh" for c in o)]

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
    return triangles, len(meshes)


def closed_volume(triangles, what):
    """The volume of closed shells turned alike (each edge met once each
    way); the mesh's box."""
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
    check(not unpaired, f"{what}: {len(unpaired)} of {len(edges)} edges not met once each way")
    return signed_volume(triangles, what)


def signed_volume(triangles, what):
    """The volume the triangles enclose, added up over the shells (each
    closed shell checked on its own: overlapping bodies' shells share the
    file's vertices); the mesh's box."""
    check(triangles, f"{what}: no triangles")
    volume = 0.0
    for a, b, c in triangles:
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
                   a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    points = [p for triangle in triangles for p in triangle]
    box = ([min(p[k] for p in points) for k in range(3)], [max(p[k] for p in points) for k in range(3)])
    return volume, box


def check_volume(volume, bodies, uids, what):
    expected = sum(bodies[uid]["volume"] for uid in uids)
    allowed = sum(MEDIUM * bodies[uid]["area"] + VOLUME_FLOATS * abs(bodies[uid]["volume"]) for uid in uids)
    check(abs(volume - expected) <= allowed,
          f"{what}: its volume {volume:.3f} mm3 is not that of {', '.join(uids)} "
          f"({expected:.3f} mm3) within {allowed:.3f}")
    print(f"ok   {what}: volume {volume:.3f} mm3, that of {', '.join(uids)}")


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
    bodies = body_properties(args.cli, design)

    # The bevel: the cut takes material off Body2.
    uncut = uncut_volume(args.cli, work, design)
    taken = uncut - bodies[SHOWN]["volume"]
    check(taken >= BEVEL, f"the cut {CUT} takes {taken:.3f} mm3 off {SHOWN} ({uncut:.3f} mm3 without it), "
          f"not a bevel")
    print(f"ok   the cut {CUT} takes {taken:.3f} mm3 off {SHOWN}: the bevel")

    files = {name: os.path.join(work, name) for name in ["visible.stl", "selected.stl", "all.stl", "visible.3mf",
                                                         "none.stl", "none.3mf"] + [alone(uid) for uid in HIDDEN]}
    for path in files.values():
        if os.path.exists(path):
            os.replace(path, path + ".old")
    common = {"refinement": "medium", "coordinates": "design"}
    export(args.cli, work, design, "exports", [{"expect": {"feature": uid, "status": "ok"}} for uid in SOLIDS] + [
        dict({"cmd": "export", "path": files["visible.stl"], "visible": True}, **common),
        dict({"cmd": "export", "path": files["selected.stl"], "bodies": [SHOWN]}, **common),
        dict({"cmd": "export", "path": files["all.stl"]}, **common),
        dict({"cmd": "export", "path": files["visible.3mf"], "visible": True}, **common),
    ] + [dict({"cmd": "export", "path": files[alone(uid)], "bodies": [uid]}, **common) for uid in HIDDEN])
    print(f"ok   the clip's solid features compute: {', '.join(SOLIDS)}")

    visible = read_stl(files["visible.stl"])
    volume, box = closed_volume(visible, "STL of the visible bodies")
    check_volume(volume, bodies, [SHOWN], "STL of the visible bodies")
    selected = read_stl(files["selected.stl"])
    _, selected_box = closed_volume(selected, "STL of Body2 alone")
    check(len(visible) == len(selected),
          f"the visible bodies' STL has {len(visible)} triangles, Body2's alone {len(selected)}")
    for k in range(3):
        check(abs(box[0][k] - selected_box[0][k]) <= BOX and abs(box[1][k] - selected_box[1][k]) <= BOX,
              f"the visible bodies' box {box} is not Body2's {selected_box}")
    print(f"ok   STL of the visible bodies: Body2 alone, {len(visible)} triangles")

    printed, meshes = read_3mf(files["visible.3mf"])
    check(meshes == 1, f"the visible bodies' 3MF holds {meshes} meshes, not Body2's alone")
    volume, _ = closed_volume(printed, "3MF of the visible bodies")
    check_volume(volume, bodies, [SHOWN], "3MF of the visible bodies")

    # All bodies: the three overlap in one place, so their coincident faces
    # share the file's vertices and an edge of one shell meets those of the
    # others; each is closed in its own file, the whole file holds their
    # triangles, their box and their volumes added up.
    shells = {SHOWN: (selected, selected_box)}
    for uid in HIDDEN:
        triangles = read_stl(files[alone(uid)])
        volume, box = closed_volume(triangles, f"STL of {uid} alone")
        check_volume(volume, bodies, [uid], f"STL of {uid} alone")
        shells[uid] = (triangles, box)
    everything = read_stl(files["all.stl"])
    expected = sum(len(t) for t, _ in shells.values())
    check(len(everything) == expected,
          f"the STL of all bodies has {len(everything)} triangles, the three bodies alone {expected}")
    volume, box = signed_volume(everything, "STL of all bodies")
    check_volume(volume, bodies, [SHOWN] + HIDDEN, "STL of all bodies")
    for k in range(3):
        low = min(b[0][k] for _, b in shells.values())
        high = max(b[1][k] for _, b in shells.values())
        check(abs(box[0][k] - low) <= BOX and abs(box[1][k] - high) <= BOX,
              f"the box of all bodies {box} is not that of the three alone")
    print(f"ok   STL of all bodies: the hidden bodies too, {len(everything)} triangles")

    # Body2 hidden too: nothing visible, refused in words, nothing written.
    for name in ("none.stl", "none.3mf"):
        out = export(args.cli, work, design, f"hidden-{name}", [
            {"cmd": "set_body_visible", "uid": SHOWN, "visible": False},
            dict({"cmd": "export", "path": files[name], "visible": True}, **common),
        ], succeed=False)
        check("there are no visible bodies to export" in out, f"{name}: not refused in words: {out[-2000:]}")
        check(not os.path.exists(files[name]), f"{name} was written")
        print(f"ok   {name}: nothing visible is refused, no file")

    print("PASS: STL and 3MF of the visible bodies hold the bevelled clip alone; All bodies the hidden ones too")
    return 0


if __name__ == "__main__":
    sys.exit(main())

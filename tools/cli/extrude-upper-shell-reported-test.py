# SPDX-License-Identifier: MIT
"""Extrude by distance, Join, on the reporter's design of MitCad Cloud
report 2004 (mitcad#5207; never committed).

The design is in `cloud-2004/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) and copied into the work
folder. Upper shell (F7) extrudes four profiles of Upper outline (F6), a
sketch on Middle band's end face at z = 34 whose projected edges miss its own
curves by a little (a projected arc trimmed 0.0103 mm short of the sketch x
axis, its radius 0.69 nm more than the band's), 72 mm up and joins them to
the body. The report showed its outer wall dented across its chord.
Checked, at the end of the timeline (the stored design has no marker):

- Upper shell computes; the body gains the profiles' area (2937.1931 mm2: a
  half ring from radius 39 to 54.5 with two 28 mm legs, less the slot
  between radius 39 and 42.25 under the sketch's line at y = 31) times
  72 mm over the body after the chamfer (F5), and its box keeps that
  body's outline in x and y and runs from z = 0 to z = 106: a straight
  extrusion with vertical walls;
- the body is valid (check_geometry) and every face is a plane, a cylinder
  or a cone;
- no thin face: none whose area over its largest extent is under 1e-4 mm
  (what the join left of the shell's start cap where its outer arc runs
  0.69 nm outside the band's rim: a half ring of 1.2e-4 mm2 along 109 mm);
- the outer wall: the faces on the cylinder of radius 54.5 about the z axis
  reach from z = 0 to z = 106;
- the 3D view's meshing (mitcad-cli mesh-compare: its final tier and its
  preview tier) of every face: a triangulation, no folded triangles, the
  triangles' area within 2 % of the face's own (faces of more than
  0.01 mm2) and their distance from the surface at most 5 % of the face's
  largest extent (its box in the faces query, by index; else the root of
  its area), 4 times the face's deviation or 0.1 mm, whichever is largest:
  the view meshes curved faces by angle, the chamfer's cone of radius 42
  0.13 mm off and the outer wall 0.08 mm, while a wall dented across its
  chord is tens of millimetres off.

On a failure the faces are printed: index, surface, radius and axis, area,
box and names, each with its meshing in both tiers (mesh-compare's face
index, the kernel's order as the faces query's), the vertical edges on the
outer cylinder (where a seam or a piece's side runs) and the geometry
check's findings. Then mitcad-cli run with extrude_upper_shell_reported.json
checks the same with the script's expectations. Skipped when the folder or
the design is not there.

  python3 extrude-upper-shell-reported-test.py --cli <mitcad-cli> --scripts <tools/cli/tests> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import shutil
import subprocess
import sys

DESIGN = "990bf406"
FOLDER = "cloud-2004"
SKIP = "extrude upper shell reported: skipped"
BODY = "F2.b0"
ADDED = 2937.1931180022066 * 72.0
OUTER = 54.5
TOP = 106.0
THIN = 1.0e-4


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design():
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if name.endswith(".mitcad") and os.path.isfile(path) and content_id(path) == DESIGN:
            return path
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


def write(path, data):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=1)


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def run(cli, work, case, design, steps, queries):
    """mitcad-cli run of `steps` on a copy of the design, with `queries`
    ({name: query}) asked afterwards: the copy and the answers by name."""
    folder = os.path.join(work, case)
    os.makedirs(folder, exist_ok=True)
    copy = os.path.join(folder, "reported.mitcad")
    shutil.copyfile(design, copy)
    script = os.path.join(folder, "script.json")
    write(script, steps)
    command = [cli, "run", script, "--open", copy]
    answers = {}
    for name, query in queries.items():
        question = os.path.join(folder, f"q-{name}.json")
        write(question, query)
        answers[name] = os.path.join(folder, f"a-{name}.json")
        command += ["--query", question, answers[name]]
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        sys.exit(f"FAIL: {case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return copy, {name: load(path) for name, path in answers.items()}


def body_of(report):
    for body in report.get("bodies", []):
        if body.get("uid") == BODY:
            return body
    sys.exit(f"FAIL: no body {BODY} in the report: {json.dumps(report)[:2000]}")


def feature_of(report, uid):
    timeline = report.get("timeline") or {}
    features = timeline.get("features", []) if isinstance(timeline, dict) else timeline
    for item in features:
        if isinstance(item, dict) and item.get("uid") == uid:
            return item
    sys.exit(f"FAIL: no feature {uid} in the timeline: {json.dumps(timeline)[:2000]}")


def items(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def geometry_of(face, key):
    """A face's geometry field, at its top or under `geometry`."""
    if key in face:
        return face[key]
    inner = face.get("geometry")
    return inner.get(key) if isinstance(inner, dict) else None


def extent(face):
    box = face.get("bbox") or {}
    low, high = box.get("min"), box.get("max")
    if not low or not high:
        return 0.0
    return max(h - l for l, h in zip(low, high))


def on_outer_cylinder(face):
    radius = geometry_of(face, "radius")
    axis = geometry_of(face, "axis") or [0, 0, 0]
    origin = geometry_of(face, "origin") or [1e9, 1e9, 0]
    return (face.get("surface") == "cylinder" and radius is not None and abs(radius - OUTER) < 1e-3
            and abs(abs(axis[2]) - 1.0) < 1e-6 and math.hypot(origin[0], origin[1]) < 1e-3)


def meshes(cli, folder, design):
    """mesh-compare of `design`: each face's row by its index (columns as
    named), and the totals of tiers a and b."""
    report = os.path.join(folder, "meshes.json")
    done = subprocess.run([cli, "mesh-compare", design, "--report", report], capture_output=True, text=True,
                          encoding="utf-8", errors="replace")
    if done.returncode != 0 or not os.path.isfile(report):
        return None, f"mesh-compare failed ({done.returncode}):\n{done.stdout}{done.stderr}"
    answer = load(report)
    if answer.get("status") != "ok":
        return None, f"mesh-compare's status is {answer.get('status')}: {json.dumps(answer)[:1000]}"
    columns = answer.get("columns", [])
    rows = {}
    for row in answer.get("faces", []):
        face = dict(zip(columns, row))
        if face.get("body") == 0:
            rows[face.get("face")] = face
    return {"rows": rows, "a": answer.get("a", {}), "b": answer.get("b", {})}, None


def mesh_faults(row, size):
    """What is wrong with a face's meshing in either tier (`size` the face's
    largest extent); empty when nothing."""
    faults = []
    area = row.get("area", 0.0)
    allowed = max(0.1, 4.0 * row.get("tolerance", 0.0), 0.05 * size)
    for tier, label in (("a", "final"), ("b", "preview")):
        if not row.get(f"triangulated_{tier}"):
            faults.append(f"no triangulation in the {label} tier")
            continue
        if row.get(f"folded_{tier}", 0) > 0:
            faults.append(f"{row[f'folded_{tier}']} folded triangles in the {label} tier")
        meshed = row.get(f"area_{tier}", 0.0)
        if area > 0.01 and abs(meshed - area) > 0.02 * area:
            faults.append(f"triangles of {meshed:.4f} mm2 in the {label} tier")
        deviation = row.get(f"deviation_{tier}", 0.0)
        if deviation > allowed:
            faults.append(f"triangles {deviation:.4f} mm off the surface in the {label} tier (at most {allowed:.4f})")
    return faults


def mesh_text(row):
    if row is None:
        return "mesh: none"
    return (f"mesh tol={row.get('tolerance', 0.0):.4f} "
            f"a: tri={row.get('triangulated_a')} n={row.get('triangles_a')} area={row.get('area_a', 0.0):.6f} "
            f"dev={row.get('deviation_a', 0.0):.5f} folded={row.get('folded_a')} "
            f"b: tri={row.get('triangulated_b')} n={row.get('triangles_b')} area={row.get('area_b', 0.0):.6f} "
            f"dev={row.get('deviation_b', 0.0):.5f} folded={row.get('folded_b')}")


def diagnosis(faces, meshed, edges, check):
    rows = meshed["rows"] if meshed else {}
    lines = ["faces of the body (index, surface, radius/axis, area, box, names; meshing in both tiers):"]
    for face in faces:
        names = face.get("names") or []
        box = face.get("bbox") or {}
        lines.append(
            f"  [{face.get('index')}] {face.get('surface')} r={geometry_of(face, 'radius')} "
            f"axis={geometry_of(face, 'axis')} area={face.get('area', 0.0):.9f} "
            f"box={box.get('min')}..{box.get('max')} {' | '.join(names)}")
        lines.append(f"      {mesh_text(rows.get(face.get('index')))}")
    if meshed:
        lines.append(f"meshing totals: a {json.dumps(meshed['a'])} b {json.dumps(meshed['b'])}")
    lines.append(f"vertical edges on the outer cylinder (radius {OUTER}):")
    for edge in edges:
        start, end = edge.get("start"), edge.get("end")
        if not start or not end:
            continue
        if (abs(start[0] - end[0]) < 1e-6 and abs(start[1] - end[1]) < 1e-6
                and abs(math.hypot(start[0], start[1]) - OUTER) < 0.02):
            lines.append(f"  {start} -> {end} {edge.get('name')}")
    lines.append("geometry check: " + json.dumps(check)[:4000])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--scripts", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design()
    if design is None:
        return 0
    os.makedirs(args.work, exist_ok=True)

    _, chamfered = run(args.cli, args.work, "chamfered", design, [{"cmd": "set_marker", "position": 5}],
                       {"report": {"query": "report"}})
    before_body = body_of(chamfered["report"])
    before = before_body["volume"]
    outline = before_body.get("bbox") or {}

    copy, answers = run(args.cli, args.work, "upper-shell", design, [{"cmd": "set_marker", "position": 7}], {
        "report": {"query": "report"},
        "faces": {"query": "faces", "body": BODY, "geometry": True, "limit": 1000},
        "edges": {"query": "edges", "body": BODY, "geometry": True, "curve": "line", "limit": 2000},
        "check": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
    })
    faces = items(answers["faces"], "faces")
    edges = items(answers["edges"], "edges")
    check = answers["check"]
    meshed, mesh_error = meshes(args.cli, os.path.join(args.work, "upper-shell"), copy)

    failures = []
    shell = feature_of(answers["report"], "F7")
    if shell.get("status") != "ok":
        failures.append(f"Upper shell's status is {shell.get('status')}: {shell.get('error')}")
    body = body_of(answers["report"])
    volume = body.get("volume", 0.0)
    if abs(volume - (before + ADDED)) > 1e-5 * (before + ADDED):
        failures.append(f"volume {volume:.4f} mm3, not {before:.4f} + {ADDED:.4f} = {before + ADDED:.4f}")
    box = body.get("bbox") or {}
    want_min = list((outline.get("min") or [math.nan] * 3)[:2]) + [0.0]
    want_max = list((outline.get("max") or [math.nan] * 3)[:2]) + [TOP]
    for corner, want in (("min", want_min), ("max", want_max)):
        got = box.get(corner) or [math.nan] * 3
        if any(not abs(g - w) <= 1e-3 for g, w in zip(got, want)):
            failures.append(f"box {corner} {got}, not {want} (the chamfered body's outline, z from 0 to {TOP})")
    if not check.get("bodies") or not all(b.get("valid") for b in check.get("bodies", [])):
        failures.append("the body is not valid")
    for face in faces:
        names = face.get("names") or []
        label = f"face {face.get('index')} ({names[0] if names else 'without a name'})"
        if face.get("surface") not in ("plane", "cylinder", "cone"):
            failures.append(f"{label} lies on a {face.get('surface')} surface")
        size = extent(face)
        if size > 0.0 and face.get("area", 0.0) < THIN * size:
            failures.append(f"{label} is thin: {face.get('area', 0.0):.3g} mm2 over {size:.3f} mm")
    outer = [f for f in faces if on_outer_cylinder(f)]
    if not outer:
        failures.append(f"no face on the outer cylinder of radius {OUTER}")
    else:
        low = min((f.get("bbox") or {}).get("min", [0, 0, math.inf])[2] for f in outer)
        high = max((f.get("bbox") or {}).get("max", [0, 0, -math.inf])[2] for f in outer)
        if abs(low) > 1e-3 or abs(high - TOP) > 1e-3:
            failures.append(f"the outer cylinder's faces reach from z = {low} to z = {high}, not 0 to {TOP}")
    if mesh_error:
        failures.append(mesh_error)
    else:
        for tier in ("a", "b"):
            if meshed[tier].get("failed", 0):
                failures.append(f"the meshing failed on {meshed[tier]['failed']} faces in tier {tier}")
        if len(meshed["rows"]) != len(faces):
            failures.append(f"mesh-compare meshed {len(meshed['rows'])} faces of the body's {len(faces)}")
        by_index = {face.get("index"): face for face in faces}
        for index, row in sorted(meshed["rows"].items()):
            face = by_index.get(index)
            size = extent(face) if face is not None else 0.0
            if face is None or abs(face.get("area", 0.0) - row.get("area", 0.0)) > 1e-3 * max(1.0, row.get("area", 0.0)):
                size = math.sqrt(max(row.get("area", 0.0), 0.0))
            faults = mesh_faults(row, size)
            if faults:
                failures.append(f"face {index} ({row.get('surface')}, {row.get('area', 0.0):.4f} mm2): "
                                + ", ".join(faults))
    if failures:
        print(diagnosis(faces, meshed, edges, check))
        sys.exit("FAIL: " + "; ".join(failures))
    print(f"ok   Upper shell: a straight 72 mm extrusion of the picked profiles; {len(faces)} faces valid, none "
          f"thin, each meshed in both tiers, the outer wall in {len(outer)} cylinder face(s) from z = 0 to {TOP}")

    # The same with the script's expectations.
    folder = os.path.join(args.work, "expectations")
    os.makedirs(folder, exist_ok=True)
    copy = os.path.join(folder, "reported.mitcad")
    shutil.copyfile(design, copy)
    done = subprocess.run([args.cli, "run", os.path.join(args.scripts, "extrude_upper_shell_reported.json"),
                           "--open", copy], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        sys.exit(f"FAIL: extrude_upper_shell_reported.json ({done.returncode}):\n{done.stdout}{done.stderr}")
    print("ok   extrude_upper_shell_reported.json's expectations hold")
    return 0


if __name__ == "__main__":
    sys.exit(main())

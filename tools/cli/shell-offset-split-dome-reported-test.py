# SPDX-License-Identifier: MIT
"""Shell and Offset Face on a reporter's split dome slab (mitcad#4498,
GitHub mitcad/Mitcad#1574; the design is never committed), with the real
kernel.

The design is the reporter's `.mitcad` inside the report's archive in
`github-1574/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's, copied into the work folder. Body4 (F13.b0) is the upper
piece of a revolve about z (Revolve1: a cylinder of radius 21.2 from z = 0
to 24.8 with a hemisphere of the same radius on it, the arc tangent to the
cylinder's line in the sketch), cut to a slab 20 thick (|y| <= 10,
Extrude2), cut off at x = 12.8 (Extrude4) and split at z = 5 (SplitBody1).
Its faces: the planes y = +-10, the cut at x = 12.8, the split at z = 5,
the cylinder and the dome, which holds the sphere's pole and a piece of its
seam.

The report's cases, each previewed (the panel's command) and committed:

- Shell with the cut at x = 12.8 and the split at z = 5 removed (the
  report's picture), Tangent Chain on, Inside 3 mm, Sharp: one valid solid,
  its volume the body's less the cavity 3 mm inside every kept face (the
  planes y = +-7, the cylinder and the dome of radius 18.2, open at x = 12.8
  and z = 5), and at x = 12.8 and z = 5 the wall's ends only (the face there
  has the area of the body's section less the cavity's: the openings
  clear). In 0.87.0 it failed ("the wall comes out closed over the opening
  of a removed face").
- Offset Face of the dome +1 and -1 mm with Tangent Chain on (the panel's
  default: the cylinder tangent to it moves too) and off (the dome alone,
  the cylinder kept: the tangent edge becomes a step): one valid solid each,
  its volume the exact one; Press Pull with Continue set to Offset gives
  the same feature (its definition with `tangent_chain`), committed the
  same way.

Volumes are exact: the slab's sections are integrated in closed form along
the axis' cross sections (Simpson's rule over the dome, between the radii
where a section's shape changes). The body's own volume as opened is checked
against them first (the file stores 24528.6757 mm3).

`--probe` previews each case and more distances and prints the answers,
with the shell's and the offset's traces, without failing.

Skipped when the folder or the design is not there.

  python3 shell-offset-split-dome-reported-test.py --cli <mitcad-cli> --work <folder> [--probe]
"""

import argparse
import json
import math
import os
import subprocess

from reported_designs import check, find_design, run

FOLDER = "github-1574"
DESIGN = "196cf349"  # the design in the archive
ARCHIVE = "8ea66f23"  # the report's archive
SKIP = "shell offset split dome reported: skipped"

BODY = "F13.b0"
RADIUS = 21.2
HALF = 10.0  # the slab: |y| <= HALF
CUT = 12.8  # x <= CUT
FLOOR = 5.0  # z >= FLOOR
EQUATOR = 24.8  # the cylinder up to it, the dome above
WALL = 3.0
TOLERANCE = 1e-6
LEVEL = 1e-6


def segment(rho, y):
    """The integral of sqrt(rho^2 - t^2) from 0 to y (0 <= y <= rho)."""
    return 0.5 * (y * math.sqrt(max(0.0, rho * rho - y * y)) + rho * rho * math.asin(min(1.0, y / rho)))


def section(rho, half, cut=CUT):
    """The area of {|y| <= half, x <= cut, x^2 + y^2 <= rho^2}, cut >= 0."""
    if rho <= 0.0:
        return 0.0
    c = min(half, rho)
    left = 2.0 * segment(rho, c)
    if rho <= cut:
        return 2.0 * left
    yb = math.sqrt(rho * rho - cut * cut)
    right = 2.0 * cut * c if yb >= c else 2.0 * cut * yb + 2.0 * (segment(rho, c) - segment(rho, yb))
    return left + right


def simpson(f, a, b, n=4000):
    h = (b - a) / n
    total = f(a) + f(b)
    for i in range(1, n):
        total += (4 if i % 2 else 2) * f(a + i * h)
    return total * h / 3.0


def slab_volume(cylinder, dome, half):
    """The slab |y| <= half, x <= CUT, z >= FLOOR of a cylinder of radius
    `cylinder` up to EQUATOR with a hemisphere of radius `dome` on it."""
    kinks = sorted({0.0, dome} | {math.sqrt(dome * dome - r * r)
                                  for r in (half, CUT, math.hypot(half, CUT)) if r < dome})
    above = sum(simpson(lambda t: section(math.sqrt(max(0.0, dome * dome - t * t)), half), a, b)
                for a, b in zip(kinks, kinks[1:]))
    return (EQUATOR - FLOOR) * section(cylinder, half) + above


def end_at_cut(radius, half):
    """The area of the slab's section at x = CUT."""
    rest = radius * radius - CUT * CUT
    return 2.0 * half * (EQUATOR - FLOOR) + 2.0 * segment(math.sqrt(rest), half)


def faces_of(cli, work, design, case, steps=()):
    _, faces = run(cli, work, case, design, list(steps), query={"query": "faces", "body": BODY, "geometry": True})
    check(isinstance(faces, list) and faces, f"{case}: the faces query answered {str(faces)[:400]}")
    return faces


def plane_at(faces, axis, level, case):
    """The planar faces whose outward normal is +-axis at that level."""
    found = []
    for f in faces:
        if f.get("surface") != "plane" or not f.get("normal") or not f.get("bbox"):
            continue
        if abs(abs(f["normal"][axis]) - 1.0) > 1e-9:
            continue
        if abs(f["bbox"]["min"][axis] - level) <= LEVEL and abs(f["bbox"]["max"][axis] - level) <= LEVEL:
            found.append(f)
    return found


def one(found, what, case):
    check(len(found) == 1, f"{case}: {len(found)} faces {what}, not 1")
    check(found[0].get("names"), f"{case}: the face {what} has no name")
    return found[0]


def round_faces(faces, kind, radius):
    return [f for f in faces if f.get("surface") == kind and abs(f.get("radius", 0.0) - radius) <= LEVEL]


def valid(feature, volume):
    return [
        {"expect": {"feature": feature, "status": "ok"}},
        {"expect": {"body": BODY, "volume": volume, "tolerance": TOLERANCE}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
    ]


def preview_of(cli, work, design, case, definition):
    previewed, _ = run(cli, work, case, design, [], preview={"cmd": "add_feature", "def": definition})
    check(isinstance(previewed, dict) and previewed.get("status") == "ok",
          f"{case}: the preview answered {str(previewed)[:600]}")


def probe(cli, work, design, definitions):
    """Each definition previewed, its answer and the traces printed."""
    env = dict(os.environ, MITCAD_SHELL_TRACE="1", MITCAD_IMPORT_TRACE="1")
    for case, definition in definitions:
        asked = os.path.join(work, f"probe-{case}.json")
        answer = os.path.join(work, f"probe-{case}-answer.json")
        script = os.path.join(work, "probe-script.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump([], f)
        with open(asked, "w", encoding="utf-8") as f:
            json.dump({"cmd": "add_feature", "def": definition}, f)
        done = subprocess.run([cli, "run", script, "--open", design, "--preview", asked, answer],
                              capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
        print(f"== {case}: exit {done.returncode}")
        for line in (done.stdout + done.stderr).splitlines():
            if "trace" in line:
                print(f"   {line[:400]}")
        if os.path.exists(answer):
            with open(answer, encoding="utf-8") as f:
                got = json.load(f)
            if isinstance(got, dict):
                print("   " + json.dumps({k: v for k, v in got.items() if k not in ("meshes", "mesh", "edges",
                                                                                   "faces", "bodies")})[:1500])
            else:
                print(f"   {str(got)[:600]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--probe", action="store_true")
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return

    body = slab_volume(RADIUS, RADIUS, HALF)
    cavity = slab_volume(RADIUS - WALL, RADIUS - WALL, HALF - WALL)
    before = faces_of(args.cli, args.work, design, "opened",
                      [{"expect": {"body": BODY, "volume": body, "tolerance": TOLERANCE}}])
    cut = one(plane_at(before, 0, CUT, "opened"), f"at x = {CUT}", "opened")
    floor = one(plane_at(before, 2, FLOOR, "opened"), f"at z = {FLOOR}", "opened")
    dome = one(round_faces(before, "sphere", RADIUS), "on the dome", "opened")
    one(round_faces(before, "cylinder", RADIUS), "on the cylinder", "opened")
    print(f"ok   opened: {len(before)} faces, volume {body:.6f}; the cut {cut['names'][0]}, "
          f"the split {floor['names'][0]}, the dome {dome['names'][0]}")

    shell = {"type": "shell", "body": BODY, "faces": [cut["names"][0], floor["names"][0]],
             "inside": WALL, "tangent_chain": True, "rounded": False}

    def offset(distance, chain):
        return {"type": "offset_face", "body": BODY, "faces": [dome["names"][0]], "distance": distance,
                "tangent_chain": chain}

    if args.probe:
        cases = [("shell-3", shell), ("shell-2", dict(shell, inside=2.0)), ("shell-1", dict(shell, inside=1.0)),
                 ("shell-3-rounded", dict(shell, rounded=True))]
        for chain in (True, False):
            for distance in (-3.0, -2.0, -1.0, -0.5, 0.5, 1.0, 2.0, 3.0):
                cases.append((f"offset-{distance:g}-{'chain' if chain else 'alone'}", offset(distance, chain)))
        probe(args.cli, args.work, design, cases)
        return

    # The report's Shell: previewed, committed, the openings clear.
    preview_of(args.cli, args.work, design, "shell-preview", shell)
    after = faces_of(args.cli, args.work, design, "shell",
                     [{"cmd": "add_feature", "uid": "F14", "def": shell}] + valid("F14", body - cavity))
    for axis, level, area, what in (
            (0, CUT, end_at_cut(RADIUS, HALF) - end_at_cut(RADIUS - WALL, HALF - WALL), f"at x = {CUT}"),
            (2, FLOOR, section(RADIUS, HALF) - section(RADIUS - WALL, HALF - WALL), f"at z = {FLOOR}")):
        ends = plane_at(after, axis, level, "shell")
        total = sum(f["area"] for f in ends)
        check(ends and abs(total - area) <= TOLERANCE * area,
              f"shell: the wall's end {what} has {total:.6f} mm2 in {len(ends)} faces, not {area:.6f} "
              f"(the body's section less the cavity's)")
    check(round_faces(after, "sphere", RADIUS - WALL), "shell: no inside of the dome at radius 18.2")
    check(round_faces(after, "cylinder", RADIUS - WALL), "shell: no inside of the cylinder at radius 18.2")
    print(f"ok   shell: {WALL:g} mm inside, Sharp, the cut and the split open; volume {body - cavity:.6f}")

    # Offset Face of the dome: Tangent Chain on (the panel's default) and
    # off, out and in; Press Pull with Continue set to Offset is the same
    # definition, committed and edited.
    for chain in (True, False):
        for distance in (1.0, -1.0):
            definition = offset(distance, chain)
            case = f"offset {distance:+g} with Tangent Chain {'on' if chain else 'off'}"
            moved = RADIUS + distance
            volume = slab_volume(moved if chain else RADIUS, moved, HALF)
            preview_of(args.cli, args.work, design, f"offset-preview-{distance:g}-{chain}", definition)
            after = faces_of(args.cli, args.work, design, f"offset-{distance:g}-{chain}",
                             [{"cmd": "add_feature", "uid": "F14", "def": definition}] + valid("F14", volume))
            spheres = [f for f in round_faces(after, "sphere", moved) if dome["names"][0] in (f.get("names") or [])]
            check(spheres, f"{case}: no dome of radius {moved:g} holding its name")
            if chain:
                check(round_faces(after, "cylinder", moved), f"{case}: the cylinder is not at radius {moved:g}")
            else:
                check(round_faces(after, "cylinder", RADIUS), f"{case}: the cylinder is not kept")
            print(f"ok   {case}: volume {volume:.6f}")
    steps = ([{"cmd": "add_feature", "uid": "F14", "def": offset(1.0, True)}] +
             valid("F14", slab_volume(RADIUS + 1.0, RADIUS + 1.0, HALF)) +
             [{"cmd": "edit_feature", "uid": "F14", "def": offset(-1.0, True)}] +
             valid("F14", slab_volume(RADIUS - 1.0, RADIUS - 1.0, HALF)) +
             [{"cmd": "recompute", "all": True}] +
             valid("F14", slab_volume(RADIUS - 1.0, RADIUS - 1.0, HALF)))
    run(args.cli, args.work, "press-pull", design, steps)
    print("ok   Press Pull with Continue set to Offset: +1 mm, edited to -1 mm, recomputed")
    print("ok   the reported Shell and Offset Face on the split dome slab")


if __name__ == "__main__":
    main()

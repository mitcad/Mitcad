# SPDX-License-Identifier: MIT
"""The 3MF and STL files of a reported large linked assembly, read back
(mitcad#7906, cloud report #2722): slicers failed on both. Run by hand, not
by a check: the design shows 6,534 bodies at 20,880 places, and an export
takes minutes (Low 6.6 million facets, High 43 million). The checks run
export-linked-assembly-test.py, a small assembly of the same shape.

  python3 export-linked-assembly-reported.py --cli <mitcad-cli> --work <folder>
      [--export low.3mf] [--export high.3mf] [--export high.stl]
  python3 export-linked-assembly-reported.py --read <file.3mf|file.stl> ...

The first form finds the reporter's archive in `cloud-2722/` under
MITCAD_MITCAD_REPORTED by its content id `a6ed90d5` (the first 8 hex digits
of its SHA-256), unpacks it into the work folder, as the design (content id
`3302b3bf`) places bodies of the designs beside it, opens it once and makes
the exports asked for (low.3mf when none is), as File › Export sends them
with nothing selected. Every body the design shows must be in a 3MF file at
each place it is shown at, its mesh as large as the body; an STL file has as
many facets as a 3MF file of its refinement at every placement, when both
are made. The second form reads files made before.

mesh_export_files.py checks each file's own references, numbers and length.
A row of each file is printed: its bytes, those of its model part, its
meshes, places, facets, facets with two corners at one point, and box.
"""

import argparse
import hashlib
import io
import json
import math
import os
import subprocess
import sys
import zipfile

from mesh_export_files import Box, Stl, ThreeMf, check

FOLDER = "cloud-2722"
ARCHIVE = "a6ed90d5"  # the report's archive
DESIGN = "3302b3bf"  # the design opened
NAMES = ("low.3mf", "high.3mf", "high.stl")
# How far a mesh may reach past its body's box, mm: Low's surface deviation
# is 0.1 mm.
PAST = 0.2


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_archive():
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", ""), FOLDER)
    check(os.path.isdir(folder), f"MITCAD_MITCAD_REPORTED/{FOLDER} is not there")
    for name in sorted(os.listdir(folder)):
        if name.endswith(".zip"):
            with open(os.path.join(folder, name), "rb") as f:
                data = f.read()
            if content_id(data) == ARCHIVE:
                return data
    sys.exit(f"FAIL: no archive {ARCHIVE} in {folder}")


def unpack(data, folder):
    """The archive's files under `folder`, none outside it; the design's path."""
    design = None
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for member in archive.infolist():
            if member.is_dir():
                continue
            parts = member.filename.split("/")
            check(not any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts),
                  "the archive names a file outside its folder")
            path = os.path.join(folder, *parts)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            content = archive.read(member)
            with open(path, "wb") as f:
                f.write(content)
            if len(parts) == 1 and content_id(content) == DESIGN:
                design = path
    check(design, f"no design {DESIGN} in the archive")
    return design


def row(name, size, model, meshes, places, facets, collapsed, box):
    print(f"{name:<9} {size:>11} {model:>12} {meshes:>6} {places:>6} {facets:>9} {collapsed:>9}  {box}",
          flush=True)


def read(path):
    """The file's row; its facets, and a 3MF file's meshes with their placements."""
    if path.endswith(".stl"):
        stl = Stl(path)
        row(stl.name, stl.size, "-", "-", "-", stl.facets, stl.collapsed, stl.box)
        return stl.facets, stl.box, None
    model = ThreeMf(path)
    placed = model.placed()
    box = Box()
    for part, at in placed:
        for transform in at:
            box.join(part.box(transform))
    facets = sum(part.triangles * len(at) for part, at in placed)
    row(model.name, model.size, model.model_size, len(placed), sum(len(at) for _, at in placed), facets,
        sum(part.collapsed * len(at) for part, at in placed), box)
    return facets, box, placed


def as_shown(name, answer, placed, bodies, places):
    """A 3MF file's meshes are the bodies shown, where they are shown."""
    written = [m["body"] for m in answer["meshes"]]
    left_out = {b["body"] for b in answer["skipped"]}
    check(set(written) | left_out == set(places), f"{name}: not the bodies shown")
    check(len(placed) == len(written), f"{name}: {len(placed)} meshes for {len(written)} bodies")
    worst = 0.0
    for (part, at), mesh in zip(placed, answer["meshes"]):
        what = f"{name}: {mesh['body']}"
        check((part.name, part.triangles) == (mesh["name"], mesh["triangles"]),
              f"{what}: {part.triangles} triangles as {part.name}, told otherwise")
        body, own = Box(*bodies[mesh["body"]]), part.box()
        check(own.past(body) <= PAST, f"{what}: the mesh reaches {own.past(body):.3f} mm past the body")
        # The kernel's box of a curved body may be a little wide.
        short = body.past(own)
        check(short <= 1.0 + 0.02 * math.dist(body.min, body.max),
              f"{what}: the mesh ends {short:.3f} mm short of the body")
        worst = max(worst, short)
        there = places[mesh["body"]]  # in the design's order, as the file's
        check(len(at) == len(there) and all(abs(x - y) < 1e-4 for a, b in zip(at, there)
                                            for x, y in zip(a, b)),
              f"{what}: at {len(at)} places, shown at {len(there)}, or elsewhere")
    print(f"ok   {name}: every body where the design shows it, a mesh at most {worst:.3f} mm short of its body")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli")
    parser.add_argument("--work")
    parser.add_argument("--export", action="append", choices=NAMES)
    parser.add_argument("--read", nargs="+")
    args = parser.parse_args()
    if bool(args.read) == bool(args.cli and args.work):
        parser.error("give --cli and --work, or --read")
    title = ("file", "bytes", "model part", "meshes", "places", "facets", "collapsed", " box")
    if args.read:
        row(*title)
        for path in args.read:
            read(path)
        return

    work = os.path.abspath(args.work)
    project = os.path.join(work, "project")
    os.makedirs(project, exist_ok=True)
    design = unpack(find_archive(), project)
    names = args.export or ["low.3mf"]
    steps = [{"query": {"query": "bodies", "bbox": True}}, {"query": {"query": "instances", "shown": True}}]
    for name in names:
        path = os.path.join(work, name)
        # An older run's file does not pass for this one's.
        with open(path, "wb"):
            pass
        refinement, kind = name.split(".")
        steps.append({"cmd": "export", "path": path, "visible": True, "format": kind,
                      "refinement": refinement})
    script, answers = os.path.join(work, "script.json"), os.path.join(work, "answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f)
    print(f"opening the design and exporting {', '.join(names)}", flush=True)
    run = subprocess.run([args.cli, "run", script, "--open", design, "--timings", "--answers", answers],
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    log = run.stdout.decode("utf-8", "replace").splitlines()
    print("\n".join(line for line in log if line.startswith("Timing steps")), flush=True)
    check(run.returncode == 0, f"the run ended with {run.returncode}\n" + "\n".join(log[-40:]))
    with open(answers, encoding="utf-8") as f:
        listed, instances, *exports = json.load(f)

    bodies = {b["uid"]: (b["bbox"]["min"], b["bbox"]["max"]) for b in listed if "bbox" in b}
    places = {}
    for i in instances:
        if not i.get("reference"):
            m = i["transform"]
            # A 3MF transform has the rows of the turn's transpose, then the move.
            places.setdefault(i["body"], []).append(tuple(m[r][c] for c in range(4) for r in range(3)))
    print(f"shown: {len(places)} bodies at {sum(map(len, places.values()))} places")
    row(*title)
    made = {name: read(os.path.join(work, name)) for name in names}
    for name, answer in zip(names, exports):
        for warning in answer.get("warnings", []):
            print(f"warning of {name}: {warning}")
        if made[name][2] is None:
            check(set(answer["bodies"]) == set(places), f"{name}: not the bodies shown")
        else:
            as_shown(name, answer, made[name][2], bodies, places)
    if "high.stl" in made and "high.3mf" in made:
        (facets, box, _), (others, other, _) = made["high.stl"], made["high.3mf"]
        skipped = exports[names.index("high.3mf")]["skipped"]
        # The STL file also holds the surface bodies, which 3MF leaves out.
        check(facets > others if skipped else facets == others,
              f"high.stl: {facets} facets, {others} in high.3mf")
        check(skipped or box.far(other) < 0.01, "high.stl: not the box of high.3mf")
        print("ok   high.stl: the facets of high.3mf at every placement")


if __name__ == "__main__":
    main()

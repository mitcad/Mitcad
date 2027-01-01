# SPDX-License-Identifier: MIT
"""Faces of .3dm B-reps that run to a pole of their surface, through OCCT
(mitcad#8190, GitHub #2210): a cone to its apex came in with its base circle
alone and was built on the wrong side of it, or invalid.

- The test writer's model (`--case pole-faces`): a cone on a surface of
  revolution, the same on a NURBS surface, and a ball with a flat (both poles
  and a hole), three valid solids of two faces and their exact volumes.
- The report's model, in `github-2210/` under MITCAD_MITCAD_REPORTED, found by
  its archive's content id (left out where it is not there): no warning, and one
  valid solid of seven faces with the volume of the STEP file of the same part,
  each in its file's unit.

  python3 import-3dm-pole-faces-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys
import zipfile

from reported_designs import check, content_id, run

FOLDER = "github-2210"
MODEL = "8866b224"
STEP = "507fea72"
STEP_UNIT = 1000.0  # mm: the STEP file is in metres


def unpacked(work, archive, suffix):
    """The one `suffix` file of the report's archive with that content id,
    copied into `work`, or None after a line that says so."""
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", ""), FOLDER)
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip"):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != archive:
                continue
        with zipfile.ZipFile(path) as z:
            files = [e for e in z.infolist() if e.filename.lower().endswith(suffix)
                     and not e.filename.startswith("__MACOSX/")]
            check(len(files) == 1, f"the archive {archive} holds {len(files)} {suffix} files, not one")
            copy = os.path.join(work, "reported" + suffix)
            with open(copy, "wb") as out:
                out.write(z.read(files[0]))
        return copy
    print(f"not there: archive {archive} in {FOLDER}/ under MITCAD_MITCAD_REPORTED")
    return None


def called(what, arguments):
    done = subprocess.run(arguments, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8",
                          errors="replace")
    check(done.returncode == 0, f"{what} failed ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
    return done.stdout


def solids(cli, work, case, design):
    """The design's bodies, each with the number of its faces."""
    def items(answer, key):
        return answer.get(key, []) if isinstance(answer, dict) else answer

    bodies = items(run(cli, work, case, design, [], query={"query": "bodies", "properties": True})[1], "bodies")
    faces = run(cli, work, f"{case}-faces", design, [],
                query=[{"query": "faces", "body": b["uid"], "geometry": True} for b in bodies])[1]
    for body, found in zip(bodies, faces):
        body["face_count"] = len(items(found, "faces"))
        print(f"     {case}: {body['volume']:.6f} mm3, {body['area']:.6f} mm2, {body['face_count']} faces")
    return bodies


def import_3dm(cli, work, case, model):
    """The import's report and its bodies: valid solids, and no warning."""
    design = os.path.join(work, f"{case}.mitcad")
    report = json.loads(called(case, [cli, "import-3dm", model, "--json", "--check", "--save", design]))["import"]
    check(report["warnings"] == [] and report["render_mesh_fallbacks"] == 0, f"{case}: {report['warnings']}")
    check(report["solids"] == report["bodies"] == report["valid"],
          f"{case}: {report['bodies']} bodies, {report['solids']} solids, {report['valid']} valid")
    return report, solids(cli, work, case, design)


def written(cli, work):
    model = os.path.join(work, "pole-faces.3dm")
    called("the test model", [cli, "import-3dm", "--write-test", model, "--case", "pole-faces"])
    _, bodies = import_3dm(cli, work, "written", model)
    # Radius 30, height 40; a ball of radius 20 without its cap 8 high.
    cone = math.pi * 30**2 * 40 / 3
    ball = math.pi * (4 * 20**3 / 3 - 8**2 * (3 * 20 - 8) / 3)
    found = sorted(b["volume"] for b in bodies)
    # The cones' circles run along a parameter and are exact. The ball's hole
    # is a curve through points that healing projects onto its B-spline, less
    # than a micrometre off: a micrometre all over the ball is allowed.
    ball_area = math.pi * (4 * 20**2 - 2 * 20 * 8 + 8 * (2 * 20 - 8))
    near = [1e-3 * ball_area, 1e-6 * cone, 1e-6 * cone]
    check(len(found) == 3 and all(abs(a - b) <= n for a, b, n in zip(found, [ball, cone, cone], near)),
          f"the volumes are {found}, not {[ball, cone, cone]} within {near}")
    check([b["face_count"] for b in bodies] == [2, 2, 2], "a solid has not its two faces")
    print("ok   the written cones and the ball with a flat")


def reported(cli, work):
    model, step = unpacked(work, MODEL, ".3dm"), unpacked(work, STEP, ".stp")
    if model is None or step is None:
        return
    report, bodies = import_3dm(cli, work, "reported", model)
    design = os.path.join(work, "reference.mitcad")
    called("the STEP import", [cli, "import", step, "--save", design])
    reference = solids(cli, work, "reference", design)
    check(len(bodies) == len(reference) == 1, f"{len(bodies)} bodies, {len(reference)} in the STEP file")
    check(bodies[0]["face_count"] == 7, f"the solid has {bodies[0]['face_count']} faces, not 7")
    # Both files have the same numbers, but the STEP file has them in metres:
    # they are compared in each file's own unit. The model's tolerance all over
    # its surface is allowed.
    unit = report["unit_mm"]
    print(f"     the model's unit: {report['file_units']}, {unit} mm, assumed: {report['units_assumed']}")
    volume = bodies[0]["volume"] / unit**3
    expected, area = reference[0]["volume"] / STEP_UNIT**3, reference[0]["area"] / STEP_UNIT**2
    near = report["tolerance"] * area
    check(abs(volume - expected) <= near,
          f"the volume is {volume}, not {expected} within {near}, in the files' units")
    print("ok   the reported model, as its STEP file")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    # Both are tried, also after one that fails: one run tells of all.
    failed = 0
    for part in (written, reported):
        try:
            part(options.cli, work)
        except SystemExit:
            failed = 1
    return failed


if __name__ == "__main__":
    sys.exit(main())

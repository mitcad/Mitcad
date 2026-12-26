# SPDX-License-Identifier: MIT
"""The reported `.par` files and their `.asm` assembly of GitHub #1183
(mitcad#6766; never committed), imported by the real kernel.

The report's archive lies in `github-1183/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256) as each file
in it is; it is unpacked into the work folder, where the assembly finds its
files beside it by the names it saved.

The files store no volume, and no copy in another format came with them. The
expected volumes were therefore worked out from the stored geometry apart from
MitCad: each face's planes, cylinders and tori integrated over its stored
edges (a script of its own, no geometry kernel; a second run about another
origin gave the same). The expected boxes are the ones the assembly stores for
its components, and the same as those of the integration.

`--case components`: each of the six files imported by itself: one body, a
closed valid solid with every stored face, its volume and box as expected.

`--case assembly`: the assembly: six occurrences of six files, each at its
stored placement, nothing hidden, suppressed or missing; saved and opened
again, each body's box is the expected one where it is placed, and two
mirrored plates whose inner faces look at each other are 231 mm apart.

Skipped when the archive is not there.

  python3 par-reported-test.py --cli <mitcad-cli> --work <folder> --case components|assembly
"""

import argparse
import hashlib
import json
import os
import sys
import zipfile

from reported_designs import check, run, timed_run

FOLDER = "github-1183"
ARCHIVE = "560dc9e7"
ASSEMBLY = "44e8e7ca"
TOLERANCE = 0.01  # mm, the import's geometric tolerance
VOLUME_TOLERANCE = 1e-5  # of the volume

# Each component's file in the assembly's order: its content id, volume (mm³),
# box (mm), faces, and where the assembly places it: the rows of its rotation
# and its translation (mm).
SAME = ((1, 0, 0), (0, 1, 0), (0, 0, 1))
HALF_TURN = ((-1, 0, 0), (0, -1, 0), (0, 0, 1))
LEANING = ((-1, 0, 0), (0, -0.999406, 0.034462), (0, 0.034462, 0.999406))
COMPONENTS = [
    ("bf503fc8", 922116.09, ((-120.5, -7.5, 0), (120.5, 7.5, 295)), 35, SAME, (0, 0, 0)),
    ("529e4f74", 611386.95, ((-15, 0, 0), (0, 145, 300)), 22, HALF_TURN, (-130.5, 7.5, 0)),
    ("3d5b2b50", 611386.95, ((0, 0, 0), (15, 145, 300)), 22, HALF_TURN, (130.5, 7.5, 0)),
    ("001dcfcc", 1085194.86, ((-120.5, -7.5, 0), (120.5, 7.5, 314.8)), 42, HALF_TURN, (0, -130, 0)),
    ("2972b77b", 128281.54, ((-120.5, -62.5, 0), (120.5, 62.5, 6)), 42, HALF_TURN, (0, -65, 5)),
    ("e189614f", 530189.0, ((-130.5, -75.5087, 0), (130.5, 70, 15)), 42, LEANING, (0, -67.7956, 297.6506)),
]
PLATES = (1, 2)  # the mirrored plates
PLATES_APART = 231.0


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def unpack(work, skip):
    """The archive's files by content id, unpacked into `work`, or None after
    the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{skip} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip"):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        files = {}
        os.makedirs(work, exist_ok=True)
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                base = os.path.basename(info.filename)
                if not base.lower().endswith((".par", ".asm")):
                    continue
                data = z.read(info)
                files[content_id(data)] = os.path.join(work, base)
                with open(files[content_id(data)], "wb") as f:
                    f.write(data)
        return files
    print(f"{skip} (no archive {ARCHIVE} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def near(a, b, tolerance=TOLERANCE):
    return all(abs(x - y) <= tolerance for x, y in zip(a, b))


def check_body(report, expected, case):
    """A file's one body against its expected volume, box and faces."""
    _, volume, (low, high), faces, _, _ = expected
    bodies = report["bodies"]
    check(len(bodies) == 1, f"{case}: {len(bodies)} bodies, not 1")
    body = bodies[0]
    check(body["built"] and body["valid"] and body["solid"] and body["kind"] == "solid",
          f"{case}: the body is no closed valid solid: {json.dumps(body)[:600]}")
    check(body["issues"] == [], f"{case}: not read: {body['issues']}")
    check(body["stored_faces"] == faces and body["faces"] == faces,
          f"{case}: {body['faces']} of {body['stored_faces']} stored faces, not {faces}")
    check(abs(body["volume"] - volume) <= VOLUME_TOLERANCE * volume,
          f"{case}: volume {body['volume']} mm³, not {volume}")
    bounds = body["bounds"]
    check(near(bounds["min"], low) and near(bounds["max"], high), f"{case}: box {bounds}, not {low} to {high}")
    check(len(body["colour"] or []) == 3, f"{case}: the body has no colour")
    print(f"ok   {case}: a valid solid of {faces} faces, {body['volume']:.2f} mm³, box {low} to {high}")


def import_file(cli, work, case, path, more=()):
    """`mitcad-cli import-par` of a file: its report."""
    report = os.path.join(work, f"{case}.json")
    done = timed_run(case, [cli, "import-par", path, "--check", "--report", report, *more])
    check(done.returncode == 0, f"{case}: import-par failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    with open(report, encoding="utf-8") as f:
        return json.load(f)


def components(cli, work, files):
    for i, expected in enumerate(COMPONENTS):
        case = f"component {i + 1}"
        check(expected[0] in files, f"{case}: no file {expected[0]} in the archive")
        report = import_file(cli, work, f"component-{i + 1}", files[expected[0]])
        check_body(report, expected, case)
        said = report["warnings"]
        check(len(said) == 1 and "feature history was not brought in" in said[0], f"{case}: warnings {said}")


def placed_at(instances, move, case):
    """The body placed with the translation `move`."""
    found = [i for i in instances if near([row[3] for row in i["transform"][:3]], move, 1e-3)]
    check(len(found) == 1, f"{case}: {len(found)} bodies are placed at {move}")
    return found[0]


def assembly(cli, work, files):
    check(ASSEMBLY in files, f"no file {ASSEMBLY} in the archive")
    saved = os.path.join(work, "assembly.mitcad")
    report = import_file(cli, work, "assembly", files[ASSEMBLY], ("--save", saved))
    counts = report["occurrences"]
    check(counts == {"placed": 6}, f"the occurrences are {counts}, not 6 placed")
    parts = report["parts"]
    check((parts["files"], parts["imported"], parts["missing"], parts["failed"]) == (6, 6, 0, 0), f"files: {parts}")
    check(report["boxes"] == {"compared": 6, "agree": 6}, f"boxes: {report['boxes']}")
    check([f["found_by"] for f in report["files"]] == ["beside"] * 6, "a file was not found beside the assembly")
    for i, (file, placed, expected) in enumerate(zip(report["files"], report["placements"], COMPONENTS)):
        case = f"occurrence {i + 1}"
        check_body(file["report"], expected, case)
        rows, turn, move = placed["rows"], expected[4], expected[5]
        check(near([r[3] for r in rows], move, 1e-4), f"{case}: at {[r[3] for r in rows]}, not {move}")
        check(all(near(rows[k][:3], turn[k], 1e-6) for k in range(3)), f"{case}: turned by {rows}, not {turn}")
    print("ok   six occurrences of six files at their stored placements")

    # Saved and opened again: the boxes where the bodies are placed (the box
    # of the leaning body is not its own box turned: left out).
    _, (instances,) = run(cli, work, "instances", saved, [], query=[{"query": "instances", "properties": True}])
    check(len(instances) == 6, f"{len(instances)} bodies are placed, not 6")
    placed = [placed_at(instances, c[5], f"occurrence {i + 1}") for i, c in enumerate(COMPONENTS)]
    for i, (_, _, box, _, turn, move) in enumerate(COMPONENTS):
        if turn is LEANING:
            continue
        corners = [[sum(turn[k][j] * side[j] for j in range(3)) + move[k] for k in range(3)] for side in box]
        low = [min(c[k] for c in corners) for k in range(3)]
        high = [max(c[k] for c in corners) for k in range(3)]
        bbox = placed[i]["bbox"]
        check(near(bbox["min"], low) and near(bbox["max"], high),
              f"occurrence {i + 1}: its body is in {bbox}, not {low} to {high}")
    a, b = ({"body": placed[i]["body"], "occurrence": "/".join(placed[i]["path"])} for i in PLATES)
    _, (measured,) = run(cli, work, "measure", saved, [], query=[{"query": "measure", "a": a, "b": b}])
    distance = measured["between"]["distance"]
    check(abs(distance - PLATES_APART) <= TOLERANCE, f"the plates are {distance} mm apart, not {PLATES_APART}")
    print(f"ok   the mirrored plates are {distance:.3f} mm apart")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", required=True, choices=("components", "assembly"))
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    files = unpack(work, f"par reported {options.case}: skipped")
    if files is None:
        return 0
    {"components": components, "assembly": assembly}[options.case](options.cli, work, files)
    return 0


if __name__ == "__main__":
    sys.exit(main())

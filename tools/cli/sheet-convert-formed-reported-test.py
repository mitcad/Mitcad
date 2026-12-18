# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal and Flat Pattern of the reported `.ipt` bracket
(mitcad#2962, GitHub mitcad/Mitcad#824; never committed).

The report's archive is in `github-824/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), the part
in it by its own, copied into the work folder. The part is a sheet-metal
bracket: a C channel 1.6 thick and 60 wide, its base (y 0..1.6, from
x -50) bent up 90 degrees into a web (x 48.4..50) and the web bent 90
degrees back into a top flange (y 23.4..25, back to x 25), both bends
with an inside radius of 1.6 and an outside radius of 3.2 about the same
axis. The base has its two outer corners rounded 6, a hole of 15.55 and a
half-round notch of radius 15 on its end, its corners rounded 2; the top
flange a 6 x 6 chamfered corner and a 2 x 7.5 slot. The file's sheet rules:
thickness 1.6, bend radius 1.6, K-factor 0.47.

Its stored body is imported as a base feature (`mitcad-cli import-ipt
--bodies-only`): the solid with its bends as cylindrical faces, as the
report converts it. `mitcad-cli info --names` gives its faces: the two
largest flat ones are the base's two sides, each of the area measured from
the file (5247.788 mm2: the base 96.8 x 60 less the rounds, the hole and the
notch). The body's volume over that one face's area is 2.466922, the number
the report's refusal gave, which is no wall thickness.

Each of the two faces is then picked, as the report picks the inner one,
in `mitcad-cli run` on the imported design: rules of the file's values,
Convert to Sheet Metal with no Bend Edges, Exact. The sheet has the body's
volume (12945.884 mm3) and two bends of the body's radius 1.6, and its Flat
Pattern is the blank of both flanges, the web, both bends' allowance
(pi/2)(1.6 + 0.47 x 1.6) = 3.6945 (the offset the file's own unfolded edge
parameters carry) and the holes and cut-outs: 8082.129 mm2. Skipped when
the folder or the archive is not there.

  python3 sheet-convert-formed-reported-test.py --cli <mitcad-cli> --work <folder>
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

ARCHIVE = "bcbb844c"  # the reporter's archive
PART = "6abf7303"  # the part in it
FOLDER = "github-824"
SKIP = "sheet convert formed reported: skipped"
TIMEOUT = test_time_scale.limit(600)

THICKNESS = 1.6
RADIUS = 1.6
K = 0.47
ALLOWANCE = math.pi / 2 * (RADIUS + K * THICKNESS)
# The base's face: 96.8 x 60, less the two rounds of 6 at its outer corners,
# the hole of 15.55 and the notch (a half circle of 15 on the end, its
# corners rounded 2, the rounds' centres sqrt(17^2 - 2^2) from the notch's).
FILLET_AT = math.sqrt(17.0 ** 2 - 2.0 ** 2)
TANGENT = 15.0 * FILLET_AT / 17.0


def under_circle(r, a):
    """The area under sqrt(r^2 - u^2) from 0 to a."""
    return 0.5 * (a * math.sqrt(r * r - a * a) + r * r * math.asin(a / r))


NOTCH = 2.0 * (under_circle(15.0, TANGENT) + 2.0 * (FILLET_AT - TANGENT)
               - under_circle(2.0, FILLET_AT - TANGENT))
BASE = 96.8 * 60.0 - 2.0 * (36.0 - 9.0 * math.pi) - math.pi * 7.775 ** 2 - NOTCH
WEB = 18.6 * 60.0
TOP = 21.8 * 60.0 - 18.0 - 15.0  # less the chamfered corner and the slot
BENDS = 2.0 * 60.0 * math.pi / 4.0 * ((RADIUS + THICKNESS) ** 2 - RADIUS ** 2)
VOLUME = THICKNESS * (BASE + WEB + TOP) + BENDS
BLANK = BASE + WEB + TOP + 2.0 * 60.0 * ALLOWANCE
REPORTED_RATIO = 2.466922  # the report's volume over the face's area

RULES = {"type": "sheet_rules", "thickness": THICKNESS, "bend_radius": RADIUS,
         "allowance": {"type": "k_factor", "k": K}, "reference_side": "front",
         "bend_relief": {"type": "rectangular", "width": 1.6, "depth": 0.8},
         "corner_relief": {"type": "round", "width": 6.4, "depth": 6.4}}


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


def find_part(work):
    """The part copied into `work` from the reporter's archive, or None."""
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
                if not entry.filename.lower().endswith(".ipt"):
                    continue
                data = archive.read(entry)
                if content_id(data) == PART:
                    os.makedirs(work, exist_ok=True)
                    part = os.path.join(work, "bracket.ipt")
                    with open(part, "wb") as out:
                        out.write(data)
                    return part
        fail(f"the archive {ARCHIVE} holds no part {PART}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def cli(args, what):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout}{result.stderr}")
    return result.stdout


def near(a, b, relative=1e-6):
    return abs(a - b) <= relative * max(1.0, abs(b))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    part = find_part(options.work)
    if part is None:
        return 0

    stored = os.path.join(options.work, "stored.mitcad")
    cli([options.cli, "import-ipt", part, "--bodies-only", "--save", stored],
        "the import of the stored body")
    # The body and its faces: "Faces of <uid>: <the faces query's answer>".
    faces_of = {}
    for line in cli([options.cli, "info", stored, "--names"], "info --names").splitlines():
        if line.startswith("Faces of ") and ": " in line:
            uid, answer = line[len("Faces of "):].split(": ", 1)
            faces_of[uid] = json.loads(answer)
    if len(faces_of) != 1:
        fail(f"the import gave {len(faces_of)} bodies, not the bracket alone: {sorted(faces_of)}")
    body, faces = next(iter(faces_of.items()))
    if len(faces) != 34:
        fail(f"the stored body has {len(faces)} faces, not 34")
    flat = sorted((f for f in faces if f.get("surface") == "plane"), key=lambda f: -f["area"])
    sides = flat[:2]
    for side in sides:
        if not near(side["area"], BASE):
            fail(f"the base's side {side['names']} has an area of {side['area']}, not {BASE}")
    if flat[2]["area"] > BASE / 2.0:
        fail(f"a third flat face nearly as large as the base's: {flat[2]}")
    # The body's volume (checked by the first expectation of each run below)
    # over one side's area: the report's number.
    ratio = VOLUME / sides[0]["area"]
    if f"{ratio:.6f}" != f"{REPORTED_RATIO:.6f}":
        fail(f"the volume over the base's area is {ratio:.6f}, the report gave {REPORTED_RATIO}")
    print(f"ok   the stored body: the base's two sides of {BASE:.3f} mm2, volume over that area "
          f"{ratio:.6f} as reported")

    for n, side in enumerate(sides):
        face = side["names"][0]
        steps = [
            {"expect": {"body": body, "volume": VOLUME}},
            {"cmd": "add_feature", "uid": "F901", "name": "BracketRules", "def": RULES},
            {"cmd": "add_feature", "uid": "F902", "name": "BracketSheet",
             "def": {"type": "sheet_convert", "rules": "F901", "body": body, "face": face}},
            {"expect": {"feature": "BracketSheet", "status": "ok"}},
            {"expect": {"bodies": 1, "body": body, "volume": VOLUME}},
            {"expect": {"query": {"query": "sheet_state", "body": body},
                        "result": {"status": "valid",
                                   "bends": [{"radius": RADIUS}, {"radius": RADIUS}]}}},
            {"cmd": "set_flat_pattern", "body": body},
            {"expect": {"query": {"query": "flat_pattern", "body": body},
                        "result": {"status": "valid", "area": BLANK}}},
        ]
        script = os.path.join(options.work, f"convert-{n}.json")
        with open(script, "w", encoding="utf-8") as out:
            json.dump(steps, out, indent=1)
        cli([options.cli, "run", script, "--open", stored,
             "--save", os.path.join(options.work, f"converted-{n}.mitcad")],
            f"the conversion picked on {face}")
        print(f"ok   picked on {face}: one sheet of the body's volume {VOLUME:.3f} mm3 with two "
              f"bends of radius {RADIUS}, its blank {BLANK:.3f} mm2")
    return 0


if __name__ == "__main__":
    sys.exit(main())

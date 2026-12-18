# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal and Flat Pattern of the four reported `.ipt`
sheet-metal parts of GitHub mitcad/Mitcad#1329 (mitcad#3830; never
committed).

The report's archive is in `github-1329/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), each part
in it by its own, copied into the work folder and imported as the report
opens it (`mitcad-cli import-ipt`, the standard import), which brings the
file's sheet rules as the timeline's second feature (F2). Each part is then
converted, picked on each of its two largest flat faces in turn, with those
rules, Exact, no Bend Edges and no Rip Edges, as the report converts it:

- a cover 100 x 100, 1.6 thick (rules K 0.47): its base bent up 90 degrees
  into three walls (inside radius 1.6), whose ends run past the base's
  edges at the corners (the bends' tangent lines 96.8 and 98.046 long, the
  ends of the bends helices between them), and each wall folded back 180
  degrees at its top (inside radius 0.4: an open hem with a gap of 0.8).
  The corners' bend ends are stored as cubic patches up to 0.05 mm inside
  the bends' cylinders, their edges carrying that tolerance, so the faces'
  integrals give the body 5.9 mm3 (0.014 %) less than its mesh and the
  sheet; the sheet is the body within the slack of those edges.
  It converts into one sheet with six bends (three of
  radius 1.6, three of 0.4), and its blank is the faces' outlines and the
  bends' strips developed by K 0.47: 26515.0866 mm2;
- a hood 1.2 thick (K 0.446): a base bent up into two side walls and a
  back wall leaning 15 degrees (all inside radius 1.2, the corners' tangent
  lines of other lengths, as the cover's), the back wall bent into a top.
  It converts with four bends of 1.2, its blank 54851.8076 mm2;
- a door 2.5 thick (K 0.55): a tray whose four walls run past its base's
  edges at the corners, as the cover's (inside radius 2.5), with a blind
  hole of 4 drilled square to the base into one bend's outside (mitcad#3886):
  it converts with four bends of 2.5, the hole cut through that bend square
  to the material, with a warning that says so; its blank is the panels and
  strips, 176590.7454 mm2, less the hole developed at the neutral radius
  3.875 (the 15.0646 mm2 it takes from the outer cylinder of radius 5, times
  3.875 / 5): 176579.0704 mm2;
- an adaptor bracket 2 thick (K 0.33): a channel of two bends of inside
  radius 2 whose ends are cut by parallel planes square to its walls,
  leaning 2.10 degrees from square to its base (mitcad#3886): it converts
  with its two bends, cut square along the picked side's edges, with a
  warning that says the ends lean; its blank is the picked side's: 5746.4340
  mm2 picked inside (the bends' inner cylinders the front), 5744.8913 mm2
  outside.

The blanks are the panels' areas plus each bend's strip, its allowance
times the mean of its tangent lines' lengths, measured on the parts' faces.
Skipped when the folder or the archive is not there.

  python3 sheet-convert-formed-1329-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

import test_time_scale

ARCHIVE = "5efa01f5"  # the reporter's archive
FOLDER = "github-1329"
SKIP = "sheet convert formed 1329 reported: skipped"
TIMEOUT = test_time_scale.limit(900)

# Each part by its content id: its name in the work folder and what its
# conversion gives (the bends' inside radii and the blank's area, or the
# blank picked with the bends' inside or outside the front; the warning it
# gives and the relative tolerance of its blank).
PARTS = {
    "19fd4fb0": {"name": "cover", "radii": [0.4, 0.4, 0.4, 1.6, 1.6, 1.6],
                 "blank": 26515.0866},
    "1c783983": {"name": "hood", "radii": [1.2, 1.2, 1.2, 1.2], "blank": 54851.8076},
    "b3a45507": {"name": "door", "radii": [2.5, 2.5, 2.5, 2.5], "blank": 176579.070372,
                 "warning": "a hole or pocket inside a bend does not go through the sheet "
                            "square to it",
                 "tolerance": 1e-6},
    "fa4cf125": {"name": "bracket", "radii": [2.0, 2.0],
                 "blank": {"inside": 5746.434034, "outside": 5744.891343},
                 "warning": "faces at the edges of the sheet lean up to 2.10 degrees off "
                            "square to it",
                 "tolerance": 1e-6},
}


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


def find_parts(work):
    """The parts copied into `work` from the reporter's archive by content
    id, or None."""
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
        found = {}
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.filename.lower().endswith(".ipt"):
                    continue
                data = archive.read(entry)
                part = content_id(data)
                if part in PARTS:
                    os.makedirs(work, exist_ok=True)
                    copy = os.path.join(work, PARTS[part]["name"] + ".ipt")
                    with open(copy, "wb") as out:
                        out.write(data)
                    found[part] = copy
        missing = sorted(set(PARTS) - set(found))
        if missing:
            fail(f"the archive {ARCHIVE} holds no parts {missing}")
        return found
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def cli(args, what):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout}{result.stderr}")
    return result.stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    parts = find_parts(options.work)
    if parts is None:
        return 0

    for part, path in sorted(parts.items(), key=lambda p: PARTS[p[0]]["name"]):
        want = PARTS[part]
        label = want["name"]
        imported = os.path.join(options.work, f"{label}.mitcad")
        cli([options.cli, "import-ipt", path, "--save", imported], f"the import of the {label}")
        # The body and its faces: "Faces of <uid>: <the faces query's answer>".
        faces_of = {}
        for line in cli([options.cli, "info", imported, "--names"], "info --names").splitlines():
            if line.startswith("Faces of ") and ": " in line:
                uid, answer = line[len("Faces of "):].split(": ", 1)
                faces_of[uid] = json.loads(answer)
        if len(faces_of) != 1:
            fail(f"the {label} came in as {len(faces_of)} bodies: {sorted(faces_of)}")
        body, faces = next(iter(faces_of.items()))
        flat = sorted((f for f in faces if f.get("surface") == "plane"), key=lambda f: -f["area"])
        for n, side in enumerate(flat[:2]):
            face = side["names"][0]
            convert = {"cmd": "add_feature", "uid": "F901", "name": "ReportedSheet",
                       "def": {"type": "sheet_convert", "rules": "F2", "body": body,
                               "face": face, "development": "exact"}}
            converted = {"feature": "ReportedSheet", "bodies": 1}
            if "warning" in want:
                converted.update({"status": "warning", "error_contains": want["warning"]})
            else:
                converted["status"] = "ok"

            def blank_steps(blank):
                return [
                    {"cmd": "set_flat_pattern", "body": body},
                    {"expect": {"query": {"query": "flat_pattern", "body": body},
                                "result": {"status": "valid", "area": blank},
                                "tolerance": want.get("tolerance", 1e-3)}},
                ]

            # A blank of either side is checked once the sheet says which
            # side is its front.
            sided = isinstance(want["blank"], dict)
            steps = [convert, {"expect": converted}]
            if not sided:
                steps += blank_steps(want["blank"])
            script = os.path.join(options.work, f"{label}-{n}.json")
            with open(script, "w", encoding="utf-8") as out:
                json.dump(steps, out, indent=1)
            query = os.path.join(options.work, f"{label}-{n}-query.json")
            with open(query, "w", encoding="utf-8") as out:
                json.dump({"query": "sheet_state", "body": body}, out)
            answer = os.path.join(options.work, f"{label}-{n}-sheet.json")
            cli([options.cli, "run", script, "--open", imported, "--query", query, answer],
                f"the {label}'s conversion picked on {face}")
            with open(answer, encoding="utf-8") as f:
                state = json.load(f)
            state = state.get("result", state)
            radii = sorted(b["radius"] for b in state.get("bends", []))
            if state.get("status") != "valid" or len(radii) != len(want["radii"]) or any(
                    abs(a - b) > 1e-6 for a, b in zip(radii, want["radii"])):
                fail(f"the {label} picked on {face}: the sheet is {state.get('status')} with "
                     f"bends of {radii}, not {want['radii']}")
            blank = want["blank"]
            if sided:
                inside = state["bends"][0]["folded_embedding"]["inner_is_front"]
                blank = blank["inside" if inside else "outside"]
                script = os.path.join(options.work, f"{label}-{n}-blank.json")
                with open(script, "w", encoding="utf-8") as out:
                    json.dump([convert, *blank_steps(blank)], out, indent=1)
                cli([options.cli, "run", script, "--open", imported],
                    f"the {label}'s blank picked on {face}")
            print(f"ok   the {label} picked on {face}: one sheet of the body, bends of {radii}, "
                  f"its blank {blank} mm2" + (", with its warning" if "warning" in want else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())

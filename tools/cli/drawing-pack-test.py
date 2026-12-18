# SPDX-License-Identifier: MIT
"""Export Drawing Pack over a project, through OCCT (mitcad#3493).

A project with version history holds three designs made by the scripts
tests/drawing_pack_plate.json (a plate, part number PL-100, with a
drawing), tests/drawing_pack_sheet.json (a sheet-metal L, no drawing) and
tests/drawing_pack_assembly.json (the components Plate, part number PL-100
too, and Spacer; no drawing), recorded as a version; then the plate's
saved file is changed (part number PL-101), so that the pack, which reads
the plate at its latest version (HEAD), names and draws it as recorded.

`mitcad-cli pack` with one plan: the plate's STEP, drawing PDF, two picked
faces as DXF (the second a face the plate does not have) and 3MF; the
sheet's Flat Pattern DXF and its drawings (none); the assembly's STEP,
Plate's STEP and drawings (none), Spacer's 3MF; prefix DP-7, stamp
20261205-1430. Checked:

- without a choice for taken names: the plate's STEP and Plate's have one
  name, so have the two faces; both are listed and nothing is written;
- with "number": every file written under <prefix>_<stamp>_<part number
  or name>, the second of a name with " (2)"; the face the plate does not
  have fails partway through and the 3MF after it is still written; the
  drawings that are not there are listed as unavailable with why;
- the files are those the single exports write: the part's and Plate's
  STEP files have their bodies (compare-step), the assembly's is Export's
  (its DATA section; Spacer placed where its occurrence puts it), the
  drawing PDF is export-drawing's of
  the recorded plate, the Flat Pattern DXF's entities are export-flat's;
  the face's outline is on the cutting layer, the 3MF files are 3MF;
- run again with "skip": nothing is written over (the files' bytes stay);
- the designs' files and the project's versions are as they were.

  python3 drawing-pack-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import difflib
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile

import test_time_scale

HERE = os.path.dirname(os.path.abspath(__file__))
TIMEOUT = test_time_scale.limit(600)
AUTHOR = "Mitcad Test <test@example.invalid>"
PREFIX = "DP-7"
STAMP = "20261205-1430"
TOP = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"
MISSING = "F2:side(nothing)"


def clipped(text):
    if len(text) <= 3000:
        return text
    return text[:1500] + "\n...\n" + text[-1500:]


def run(cli, args, ok=True):
    r = subprocess.run([cli] + args, capture_output=True, text=True, timeout=TIMEOUT)
    if ok and r.returncode != 0:
        sys.exit(f"{' '.join(args[:2])} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return r


def named(stem, extension):
    return f"{PREFIX}_{STAMP}_{stem}.{extension}"


def digest(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def tree_digest(folder):
    """The sha256 of every file under the folder, by its relative path."""
    digests = {}
    for base, _, files in os.walk(folder):
        if os.sep + ".git" in base + os.sep:
            continue
        for name in files:
            path = os.path.join(base, name)
            digests[os.path.relpath(path, folder)] = digest(path)
    return digests


def entities(path):
    """The ENTITIES section of a DXF file, as text."""
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read()
    start = text.find("ENTITIES")
    end = text.find("ENDSEC", start)
    if start < 0 or end < 0:
        sys.exit(f"{path} has no ENTITIES section")
    return text[start:end]


def step_data(path):
    """A STEP file's DATA section (its HEADER has the time it was written)."""
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read()
    start = text.find("\nDATA;")
    if start < 0:
        sys.exit(f"{path} has no DATA section")
    return text[start:]


def pdf_body(path):
    """A PDF's bytes without what may hold a date or an id."""
    with open(path, "rb") as f:
        data = f.read()
    return re.sub(rb"/(CreationDate|ModDate|ID)\s*(\([^)]*\)|\[[^\]]*\])", b"", data)


def last_json(text):
    for line in reversed(text.splitlines()):
        if line.startswith("{"):
            return json.loads(line)
    sys.exit(f"no JSON answer:\n{clipped(text)}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = args.cli
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    project = os.path.join(work, "project")
    out = os.path.join(work, "pack")

    # The project, its designs and their version.
    run(cli, ["project", "init", project, "--author", AUTHOR])
    designs = {}
    for name in ["plate", "sheet", "assembly"]:
        designs[name] = os.path.join(project, f"{name}.mitcad")
        run(cli, ["run", os.path.join(HERE, "tests", f"drawing_pack_{name}.json"), "--save", designs[name]])
    run(cli, ["version", "save"] + list(designs.values()) + ["-m", "Pack designs", "--author", AUTHOR])
    # The recorded plate as a design of its own, for the single exports.
    recorded = os.path.join(work, "recorded-plate.mitcad")
    run(cli, ["version", "show", designs["plate"], "HEAD", "--save", recorded])
    # The saved plate changed after its version.
    renumber = os.path.join(work, "renumber.json")
    with open(renumber, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Part number",
                    "value": "PL-101"}], f)
    run(cli, ["run", renumber, "--open", designs["plate"], "--save", designs["plate"]])
    before = tree_digest(project)
    history = run(cli, ["history", designs["plate"], "--json"]).stdout

    plan = {
        "project": project, "folder": out, "prefix": PREFIX, "stamp": STAMP,
        "designs": [
            {"path": "plate.mitcad", "version": "HEAD",
             "picks": [{"row": "design", "items": ["step", "drawings", "faces", "3mf"]}],
             "faces": [{"body": "F2.b0", "face": TOP}, {"body": "F2.b0", "face": MISSING}]},
            {"path": "sheet.mitcad",
             "picks": [{"row": "design", "items": ["flat_patterns", "drawings"]}]},
            {"path": "assembly.mitcad",
             "picks": [{"row": "design", "items": ["step"]},
                       {"row": "C1", "items": ["step", "drawings"]},
                       {"row": "C2", "items": ["3mf"]}]},
        ],
    }

    def pack(name, taken):
        path = os.path.join(work, f"{name}.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(dict(plan, taken=taken) if taken else plan, f)
        return run(cli, ["pack", path, "--json"], ok=False)

    # Taken names without a choice: listed, nothing written.
    first = pack("plan-unchosen", None)
    if first.returncode != 1:
        sys.exit(f"a pack with taken names ran ({first.returncode}):\n{clipped(first.stdout)}{clipped(first.stderr)}")
    for name in [named("PL-100", "step"), named("PL-100 face", "dxf")]:
        if f"Taken: {name}" not in first.stdout:
            sys.exit(f"{name} not listed as taken:\n{clipped(first.stdout)}")
    if os.path.isdir(out) and os.listdir(out):
        sys.exit(f"files written although names were taken: {os.listdir(out)}")

    # Numbered: everything written but the face that is not there.
    second = pack("plan-numbered", "number")
    answer = last_json(second.stdout)
    states = {f["name"]: f for f in answer["files"]}
    expected = {
        named("PL-100", "step"): "written",
        named("PL-100", "pdf"): "written",
        named("PL-100 face", "dxf"): "written",
        named("PL-100 face (2)", "dxf"): "failed",
        named("PL-100", "3mf"): "written",
        named("sheet", "dxf"): "written",
        named("assembly", "step"): "written",
        named("PL-100 (2)", "step"): "written",
        named("Spacer", "3mf"): "written",
    }
    found = {name: states[name]["state"] for name in states}
    if found != expected:
        sys.exit(f"the pack's files: {json.dumps(found, indent=1)}\nexpected {json.dumps(expected, indent=1)}")
    if second.returncode != 1 or answer["written"] != 8 or answer["failed"] != 1:
        sys.exit(f"the failure partway through: {second.returncode}, {answer}")
    if not states[named("PL-100 face (2)", "dxf")].get("error"):
        sys.exit("the failed face has no reason")
    if sorted(os.listdir(out)) != sorted(n for n, s in expected.items() if s == "written"):
        sys.exit(f"the folder holds {sorted(os.listdir(out))}")
    unavailable = {(u["design"], u["kind"]): u["note"] for u in answer["unavailable"]}
    if unavailable.get(("sheet.mitcad", "drawings")) != "the design has no drawings" or \
            unavailable.get(("assembly.mitcad", "drawings")) != "the component has no drawings":
        sys.exit(f"the drawings that are not there: {answer['unavailable']}")

    # The single exports' files.
    file = lambda stem, extension: os.path.join(out, named(stem, extension))
    run(cli, ["compare-step", recorded, file("PL-100", "step"), "--max-relative", "1e-6"])
    # The assembly's STEP places Spacer 5 mm up where its occurrence puts it
    # (compare-step measures the bodies in their components' coordinates):
    # compared with Export's file of it, written under the same name.
    single_folder = os.path.join(work, "single")
    os.makedirs(single_folder)
    single_step = os.path.join(single_folder, named("assembly", "step"))
    run(cli, ["export", designs["assembly"], single_step])
    if step_data(single_step) != step_data(file("assembly", "step")):
        # Where they part (mitcad#3747: the parts' colours once came in
        # either order).
        diff = difflib.unified_diff(step_data(single_step).splitlines(),
                                    step_data(file("assembly", "step")).splitlines(),
                                    "export", "pack", n=1, lineterm="")
        sys.exit("the pack's assembly STEP is not Export's:\n" + clipped("\n".join(diff)))
    run(cli, ["compare-step", designs["assembly"], file("PL-100 (2)", "step"), "--body", "F2.b0",
              "--max-relative", "1e-6"])
    single_pdf = os.path.join(work, "single.pdf")
    run(cli, ["export-drawing", recorded, single_pdf, "--drawing", "D1", "--title", "plate"])
    if pdf_body(single_pdf) != pdf_body(file("PL-100", "pdf")):
        sys.exit("the pack's drawing PDF is not the drawing's single export")
    single_flat = os.path.join(work, "single-flat.dxf")
    run(cli, ["export-flat", designs["sheet"], "F3.b0", single_flat])
    if entities(single_flat) != entities(file("sheet", "dxf")):
        sys.exit("the pack's Flat Pattern DXF is not Export Flat Pattern's")
    if "CUT_OUTER" not in entities(file("PL-100 face", "dxf")):
        sys.exit("the face's outline is not on the cutting layer")
    for stem in ["PL-100", "Spacer"]:
        with zipfile.ZipFile(file(stem, "3mf")) as archive:
            if "3D/3dmodel.model" not in archive.namelist():
                sys.exit(f"{stem}.3mf is no 3MF file: {archive.namelist()}")

    # Again with "skip": nothing written over.
    written = {name: digest(os.path.join(out, name)) for name in os.listdir(out)}
    third = pack("plan-skipped", "skip")
    answer = last_json(third.stdout)
    if answer["written"] != 0 or any(f["state"] != "skipped" for f in answer["files"]):
        sys.exit(f"a pack over its own files wrote: {answer}")
    if {name: digest(os.path.join(out, name)) for name in os.listdir(out)} != written:
        sys.exit("a file of the pack was written over")

    # The designs and their versions as they were.
    if tree_digest(project) != before:
        sys.exit("the pack changed the project's files")
    if run(cli, ["history", designs["plate"], "--json"]).stdout != history:
        sys.exit("the pack changed the plate's versions")
    print("drawing pack: 8 files written, 1 failed, nothing written over, designs unchanged")


if __name__ == "__main__":
    main()

# SPDX-License-Identifier: MIT
"""Single items of documents of a reported assembly package (mitcad#3002;
never committed), each a case of its own.

The package is the one of cli.f3d_reported_package (mitcad#2449), found by
its content id (the first 8 hex digits of its SHA-256) under
MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. These items fell back to the file's bodies until
mitcad#3002; each case imports its document alone (`mitcad-cli import-f3d
--design`, by its label in the package) with its JSON report and checks
its item, and that no item of the document falls back:

- `mirror-held-tool`: a mirror of features whose object, a cut, changed
  nothing in the file (its tool lies in an earlier cut's), with the file's
  join flag set: parametric, its bodies checked equal to the file's own
  state after it. MitCad's mirror of features refused the join before.
- `face-pattern-notch`: a circular pattern of the three walls of a notch in
  the side of a ring, open over its top, its bottom and its round side:
  parametric and checked against the file's state. The pattern of faces
  capped openings with planes only before.
- `board`: an electronics board item, now its board's extrusion (the
  outline sketch's profile by the board's thickness): parametric, an
  extrusion, checked against the file's state.
- `component-mirror`: a component mirror (four occurrences of a part
  mirrored across a plane into a new component, placed four times): a
  derive, a mirror and the copies taken out in the new component, whose
  bodies are the file's (volume within 1e-6 relative, centre and box
  within 0.001 mm). The file keeps no state of its own for the item.

Skipped when the folder or the package is not there.

  python3 f3d-reported-package-items-test.py --case <case> --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

PACKAGE = "07f2d948"  # the .f3z package
SKIP = "f3d reported package items: skipped"

# Per case: the document's label in the package, the item's timeline name,
# its type in the report, whether the import reads the documents it refers
# to, and whether the file's history checks it.
CASES = {
    "mirror-held-tool": ("ddb2529d", "Mirror4", "MirrorFeature", False, True),
    "face-pattern-notch": ("cf9aa651", "C-Pattern3", "CircularPatternFeature", False, True),
    "board": ("c5c2c2c2", "Board", "ExtrudeFeature", False, True),
    "component-mirror": ("cad59a8e", "MirrorComponent1", "MirrorComponent", True, False),
}


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folder():
    reported = os.environ.get("MITCAD_F3D_REPORTED", "")
    if reported:
        return reported
    corpus = os.environ.get("MITCAD_F3D_CORPUS", "")
    if not corpus:
        return ""
    return os.path.join(os.path.dirname(os.path.abspath(corpus)), "f3d-reported")


def find(root, suffix, wanted):
    for here, _, files in os.walk(root):
        for name in sorted(files):
            if name.lower().endswith(suffix):
                path = os.path.join(here, name)
                if content_id(path) == wanted:
                    return path
    return None


def check_item(case, item, report):
    """What is wrong with the case's item (empty when nothing)."""
    _, name, kind, _, checked = CASES[case]
    failures = []
    if item.get("type") != kind:
        failures.append(f"{name} is a {item.get('type')}, not a {kind}")
    if item.get("outcome") != "parametric":
        failures.append(f"{name} is {item.get('outcome')}: {item.get('note')}")
    if checked and item.get("verified") is not True:
        failures.append(f"{name}'s bodies are not checked equal to the file's own state after it "
                        f"(verified: {item.get('verified')})")
    features = item.get("features") or []
    if case == "component-mirror":
        if len(features) != 3:
            failures.append(f"{name} made the features {features}: a mirror, a derive and the "
                            f"copies taken out expected")
        elif not item.get("component"):
            failures.append(f"{name}'s features are not in its new component")
        else:
            # The mirror's bodies against the file's bodies of the new component.
            mirrored = [b for b in report.get("bodies", [])
                        if str(b.get("mitcad", "")).startswith(features[0] + ".")]
            if not mirrored:
                failures.append(f"no body of {name}'s mirror is matched to a body of the file")
            for b in mirrored:
                # (Relative to the file's volume.)
                off = b.get("volume_difference")
                if off is None:
                    failures.append(f"{b.get('mitcad')}: its volume was not compared")
                elif abs(off) > 1e-6:
                    failures.append(f"{b.get('mitcad')}: its volume is off by {off} of "
                                    f"{b.get('file_volume')} mm3")
                for key in ("center_distance", "box_distance"):
                    if (b.get(key) or 0.0) > 0.001:
                        failures.append(f"{b.get('mitcad')}: its {key} is {b.get(key)} mm")
    elif not features:
        failures.append(f"{name} made no feature")
    return failures


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", required=True, choices=sorted(CASES))
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    root = folder()
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_F3D_REPORTED is not set and no f3d-reported folder is beside "
              f"MITCAD_F3D_CORPUS)")
        return 0
    package = find(root, ".f3z", PACKAGE)
    if package is None:
        print(f"{SKIP} (no package {PACKAGE} under {root})")
        return 0
    design, name, _, references, _ = CASES[options.case]
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    saved = os.path.join(work, "document.mitcad")
    report_path = os.path.join(work, "report.json")
    command = [options.cli, "import-f3d", package, "--design", design, "--save", saved,
               "--report", report_path, "--hang-limit", "600"]
    if not references:
        command.append("--no-references")
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    out = (done.stdout or "") + (done.stderr or "")
    # Its text report and, with MITCAD_IMPORT_TRACE, its trace, kept.
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{out[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    items = report.get("items", [])
    counts = {}
    for item in items:
        counts[item.get("outcome")] = counts.get(item.get("outcome"), 0) + 1
    print(f"note the document's items: {counts}")

    failures = []
    found = [i for i in items if i.get("name") == name]
    if len(found) != 1:
        failures.append(f"{len(found)} items named {name} in the report, 1 expected")
    else:
        print(f"note {name}: {json.dumps(found[0], sort_keys=True)}")
        failures += check_item(options.case, found[0], report)
    fallen = [f"{i.get('name')}: {i.get('note')}" for i in items if i.get("outcome") == "fallback"]
    if fallen:
        failures.append("items fall back to the file's bodies:\n    " + "\n    ".join(fallen))

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   {options.case}: {name} parametric; no fallback in the document")
    return 0


if __name__ == "__main__":
    sys.exit(main())

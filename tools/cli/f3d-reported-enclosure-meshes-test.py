# SPDX-License-Identifier: MIT
"""A reporter's enclosure and its backplate, each with inserted meshes,
import with their meshes placed and the final solids of the file
(GitHub mitcad/Mitcad#930, mitcad#2899; never committed).

The designs are the reporter's files under MITCAD_MITCAD_REPORTED
(`github-930`), found by their content ids (the first 8 hex digits of the
SHA-256 of the `.f3d` or of the `.zip` that holds it) and copied into the
work folder: the full enclosure (56 timeline items) and the backplate
(18 items).

What mitcad#2899 fixed, checked on both (the outcomes of the bundle
check of 14.12.2026):

- The import finishes and is not stopped; the enclosure has 56 timeline
  items, the backplate 18.
- Every Base Mesh Feature row brings its mesh in, parametric: newer mesh
  body records have a prologue four bytes longer, and the two stored
  placements were read early and refused ("the mesh body's two
  placements differ"); the mesh body's earlier container (before its
  face-grouping step) was reported as placed by no mesh body. No note or
  warning says either.
- The backplate's undecoded Modify row is a rigid move of its second mesh,
  replayed as a Move of the mesh body, parametric.
- Every other item is parametric (the Convert Mesh rows as MitCad's
  Convert Mesh, verified against the history; the enclosure's Extrude6,
  Extrude19 and Sketch15, which the report of GitHub #930 named, too),
  except the face-grouping rows, skipped with their note (a mesh body
  brought in keeps no face groups).
- Every body stored in the file is matched by a replayed one of the same
  volume (relative difference at most 1e-3): the replay, or the
  stored-geometry safeguard where a step cannot be replayed faithfully.

The enclosure's two rectangular patterns are symmetric in both directions
(mitcad#4975): the file puts an even count's extra copy ahead of the
original, and numbers the suppressed elements alternately ahead and behind
it. R-Pattern2 (12 x 11, 95 elements suppressed) is parametric with the
file's 37 copies (before: 9658 mm3 removed against the file's 11432 mm3).

R-Pattern1 (3 x 4, nothing suppressed, optimized compute) is parametric
(mitcad#5012): its feature's tool is two slots, and the four copies of the
second slot that would run over the inner edge of a wall leave a floor of
the tool on the wall where the original slot leaves none; the optimized
compute leaves them out, so the pattern removes nine times its
extrusion's volume, eleven copies less those four slots, as the file
does. Before, MitCad cut them and the item fell back to the stored
geometry. Each item that is not parametric must say why in its note (an
accurate report); their outcomes and notes are printed.

The backplate's converted bodies keep more faces than the file's (213
against 100, 62 against 23); the face counts are printed, not checked.
The first one's mesh has four rounded corners and four slots with round
ends whose chords lie 0.031 and 0.028 mm off the rounds. Convert Mesh
makes such a run of chords one arc only within its tolerance (mitcad#5013),
and the import converts within 0.01 mm. Within 0.05 mm the body came in
within 0.000012 mm of the file's, with 101 faces, but the enclosure's
Extrude6 was then no longer confirmed by the history (mitcad#5072). The
second one is the faceted mode's, whose curved regions stay planar facets.

Skipped when the folder or a design is not there.

  python3 f3d-reported-enclosure-meshes-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

FOLDER = "github-930"
# Per design: the `.f3d`'s content id and the reporter's archive's.
DESIGNS = {
    "enclosure": {"26cc9779", "4b6978bb"},
    "backplate": {"d496c08b", "e45e331a"},
}
SKIP = "f3d reported enclosure meshes: skipped"
VOLUME_TOLERANCE = 1e-3
MESH_ROW = "Base Mesh Feature"
MESH_NOTES = ("two placements differ", "no mesh body of the design places it")
# The enclosure's items mitcad#2899 names, printed with their outcomes.
NAMED = ("Extrude6", "R-Pattern1", "R-Pattern2", "Sketch15", "Extrude19")
# Per design: its number of timeline items, and the items that may come in
# otherwise than parametric with the outcomes they may have; every other
# item must be parametric.
EXPECTED = {
    "enclosure": (56, {
        "GenerateFaceGroups1": ("skipped",),
    }),
    "backplate": (18, {
        "GenerateFaceGroups1": ("skipped",),
        "GenerateFaceGroups2": ("skipped",),
    }),
}


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_designs(work):
    """{label: path} of the designs copied into `work`, or None after the
    skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    found = {}
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        lower = name.lower()
        if not os.path.isfile(path) or not lower.endswith((".f3d", ".zip")):
            continue
        with open(path, "rb") as f:
            data = f.read()
        own = content_id(data)
        candidates = []
        if lower.endswith(".f3d"):
            candidates.append((own, data))
        else:
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.filename.lower().endswith(".f3d"):
                        inner = z.read(info)
                        candidates.append((own, inner))
                        candidates.append((content_id(inner), inner))
        for label, ids in DESIGNS.items():
            if label in found:
                continue
            for cid, content in candidates:
                if cid in ids:
                    design = os.path.join(work, f"{label}.f3d")
                    with open(design, "wb") as f:
                        f.write(content)
                    found[label] = design
                    break
    missing = sorted(set(DESIGNS) - set(found))
    if missing:
        print(f"{SKIP} (no {', '.join(missing)} design under {folder})")
        return None
    return found


def run(command):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def check_design(cli, work, label, design, failures):
    imported = os.path.join(work, f"{label}.mitcad")
    report_path = os.path.join(work, f"{label}-report.json")
    status, out, err = run([cli, "import-f3d", design, "--save", imported,
                            "--report", report_path, "--hang-limit", "1200"])
    with open(os.path.join(work, f"{label}-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        failures.append(f"{label}: the import failed ({status}):\n{(out + err)[-4000:]}")
        return
    with open(report_path, encoding="utf-8") as f:
        designs = json.load(f)["designs"]
    for report in designs:
        if report.get("stopped"):
            failures.append(f"{label}: the import stopped: {json.dumps(report.get('stopped'))}")
        items = report.get("items", [])
        outcomes = {}
        for item in items:
            outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
        print(f"note {label}: {len(items)} items: {json.dumps(outcomes, sort_keys=True)}")

        mesh_rows = 0
        modify_rows = 0
        for item in items:
            name = str(item.get("name"))
            kind = str(item.get("type"))
            outcome = item.get("outcome")
            note = str(item.get("note") or "")
            if outcome != "parametric" or name in NAMED:
                print(f"note {label}: {name} ({kind}) {outcome}: {note[:400]}")
            if outcome != "parametric" and not note:
                failures.append(f"{label}: {name} ({kind}) is {outcome} without a note")
            if any(text in note for text in MESH_NOTES):
                failures.append(f"{label}: {name}'s note: {note[:400]}")
            if name.startswith(MESH_ROW):
                mesh_rows += 1
                if outcome == "skipped":
                    failures.append(f"{label}: {name} is skipped: {note[:400]}")
            if label == "backplate" and ("Modify" in kind or name.startswith("Modify")):
                modify_rows += 1
                if outcome in ("skipped", "fallback"):
                    failures.append(f"{label}: the mesh move {name} is {outcome}: {note[:400]}")
            allowed = EXPECTED[label][1].get(name, ("parametric",))
            if outcome not in allowed:
                failures.append(f"{label}: {name} ({kind}) is {outcome}, not "
                                f"{' or '.join(allowed)}: {note[:400]}")
        if len(items) != EXPECTED[label][0]:
            failures.append(f"{label}: {len(items)} items, not {EXPECTED[label][0]}")
        if mesh_rows == 0:
            failures.append(f"{label}: no {MESH_ROW} row in the report")
        if label == "backplate" and modify_rows == 0:
            failures.append(f"{label}: no Modify row in the report")
        for warning in report.get("warnings", []):
            if any(text in str(warning) for text in MESH_NOTES):
                failures.append(f"{label}: warning: {str(warning)[:400]}")

        bodies = report.get("bodies", [])
        if not bodies:
            failures.append(f"{label}: no body of the file compared")
        for body in bodies:
            print(f"note {label}: body {body.get('file')} -> {body.get('mitcad')}: volume "
                  f"{body.get('file_volume')} / {body.get('mitcad_volume')}, deviation "
                  f"{body.get('max_deviation')} mm, centres {body.get('center_distance')} mm, "
                  f"faces {body.get('file_faces')} / {body.get('mitcad_faces')}")
            difference = body.get("volume_difference")
            if body.get("mitcad") is None or difference is None:
                failures.append(f"{label}: the file's body {body.get('file')} has no replayed body")
            elif abs(difference) > VOLUME_TOLERANCE:
                failures.append(f"{label}: the file's body {body.get('file')}: volume "
                                f"{body.get('mitcad_volume')} against the file's "
                                f"{body.get('file_volume')} ({difference:+.2e})")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    designs = find_designs(work)
    if designs is None:
        return 0
    failures = []
    for label in sorted(designs):
        check_design(options.cli, work, label, designs[label], failures)
    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the reported enclosure and backplate import with their meshes placed and "
          "the file's final solids")
    return 0


if __name__ == "__main__":
    sys.exit(main())

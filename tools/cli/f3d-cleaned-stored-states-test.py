# SPDX-License-Identifier: MIT
"""A cut and a rounding on the file's stored states cleaned of faces
narrower than the import tolerance, on the stored design (mitcad#5050,
follow-up of mitcad#4822).

The design is rank 153 of the fallback chain list: a design of
MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
content id (the first 8 hex digits of its SHA-256). Rank 154 is another
version of it that imports the same.

Revolve2 (item 34), a full-turn cut, keeps the file's stored bodies: no
profile in the file rebuilds its stored result (mitcad#4649). Its stored
state 13 has five faces along the ring's cavity whose outlines cross
themselves (the shape check: self-intersecting wires, the shell not
orientable; mitcad#4570): 0.0172, 0.0228, 0.0230 and 0.0077 mm2, about
0.002 to 0.003 mm wide on average (area over half the perimeter), and
0.1499 mm2 between sides 8.4 mm long (0.018 mm on average), which the
owner's rule keeps (no exception, no raised tolerance; mitcad#4822).

Since mitcad#4822 the stored bodies brought in for the items to run on
lose their faces narrower than the geometric tolerance (0.01 mm,
mitcad#224) at their widest point, where the shape check finds the solid
invalid at them; the first modelling item on such a state says how many
in its note and in the report's `cleaned_faces`. Since mitcad#5157 a face
whose edges' 3D curves give no band within the tolerance, and one of whose
edges has a tolerance over it (the second face's two crossing sides have
0.088 and 0.091 mm), is measured on the face too, between its edges' curves
on its surface (its own outline); a band's area must be at most the
tolerance times half its perimeter, which keeps the fifth face (0.1499
against 0.130 mm2).

The test asks for the outcomes measured with mitcad#5157 (bundle-dev-984;
core/import/docs/f3d-fallbacks.md "The bands measured on their faces"):

- The import goes on to its end: 50 timeline items, each with an outcome.
- Revolve2 keeps the stored bodies, with the note that no profile in the
  file rebuilds its stored result.
- Extrude7 (item 36) runs on state 13 cleaned of 2 narrow faces and falls
  back, unsolved: its note says that a face of the cut's result has an
  outline that crosses itself. The cause is the bands that stay as wider
  than the tolerance at a point (0.01148, 0.01176 and 0.03684 mm wide;
  the first measured on its face, equal to the width between its edges'
  3D curves); the trace must list at least one band of state 13 so kept.
- Fillet4 (item 42) is parametric and verified against the file's state
  after it (mitcad#5263, port patch 5263). Its eight edges are the two
  loops where a plane cuts across the tube of a spline face of revolution
  closed in both directions, one of five edges (the shortest 0.53 mm)
  over the face's seam of revolution. Before, the rounding's guide turned
  back 0.1 mm on the 0.53 mm edge (the guide's closure joined at speeds
  24 times apart), the walk dragged and left a twisted surface, and the
  spline face rebuilt round the rounding lost the cut's side of its
  outline (a seam whose curves on the face are splines was not known to
  close it); the item fell back.
- The other items as they are: parametric, Fillet2 (item 40) skipped (it
  left the bodies as they were in the file). Fillet1 (item 37) is
  mitcad#5042's (cli.f3d_frame_corner_roundings): its outcome is printed,
  not asked for.

The import runs with MITCAD_IMPORT_TRACE set, and the cleaning's lines of
its trace are always printed (the first wanted item of mitcad#5157): each
stored body's faces taken out, and each face taken out or kept up to four
times the tolerance wide, with its width (on its face, with the width
between its edges' 3D curves, where measured there), length, area and why
it was kept; a body whose shell did not close again with the same lines.
The whole output is in <work>/import-output.txt.

Skipped when the design is not there.

  python3 f3d-cleaned-stored-states-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import sys

from reported_designs import timed_run

LABEL = "f3d cleaned stored states"
DESIGN_ID = "920a1cef"
# (Only files of the design's size are hashed.)
BYTES = 524412
ITEMS = 50
REVOLVE = 34
EXTRUDE = 36
FILLET = 42
# The faces narrower than the tolerance taken out of state 13 before
# Extrude7 (measured with mitcad#5157: the other bands are wider than the
# tolerance at a point, or the shape check finds nothing wrong with them).
STATE_13_CLEANED = 2
# A trace line of a band kept as wider than the tolerance: Extrude7's cause.
KEPT_WIDER = "(wider than the tolerance)"
CLEANED_WORDS = "the stored state it ran on was cleaned of "
STALE_WORDS = "no profile in the file rebuilds its stored result"
# Extrude7's cut on the cleaned state: a face of the result whose outline
# crosses itself (boolean.cpp's refusal in words).
CROSSING_WORDS = "the outline of a face of the result crosses itself"
# Timeline index -> (name, the outcomes taken).
EXPECTED = {
    REVOLVE: ("Revolve2", {"fallback"}),
    35: ("Sketch24", {"parametric"}),
    EXTRUDE: ("Extrude7", {"fallback"}),
    # mitcad#5042's: printed, not asked for.
    37: ("Fillet1", {"parametric", "partial", "fallback"}),
    38: ("Sketch25", {"parametric"}),
    39: ("Extrude8", {"parametric"}),
    40: ("Fillet2", {"skipped"}),
    41: ("Fillet3", {"parametric"}),
    FILLET: ("Fillet4", {"parametric"}),
    43: ("Fillet5", {"parametric"}),
    44: ("Fillet6", {"parametric"}),
    45: ("Fillet7", {"parametric"}),
    46: ("Fillet8", {"parametric"}),
    47: ("Fillet9", {"parametric"}),
    48: ("Sketch26", {"parametric"}),
    49: ("Loft3", {"parametric"}),
}
# The trace's lines on the cleaning (import-replay `cleaned_stored`,
# geometry/src/sliver_faces.cpp): each stored body's first line, and a
# line per band taken out or kept.
TRACE_FIRST = "import: "
TRACE_BODY = "narrower than"
TRACE_BAND = ": a band "
TRACE_LINES = 60


def cleaning_lines(output):
    """The lines of the import's trace on the cleaning of stored bodies."""
    return [line for line in output.splitlines()
            if (line.startswith(TRACE_FIRST) and TRACE_BODY in line) or TRACE_BAND in line]


def find_design():
    """The design under MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (each one
    folder or several separated by ':' or ';'), or None."""
    folders = []
    for variable in ("MITCAD_F3D_BACKUP", "MITCAD_F3D_CORPUS"):
        for folder in os.environ.get(variable, "").replace(";", ":").split(":"):
            if folder and os.path.isdir(folder):
                folders.append(folder)
    for folder in folders:
        for root, dirs, files in os.walk(folder):
            dirs.sort()
            for name in sorted(files):
                if not name.lower().endswith(".f3d"):
                    continue
                path = os.path.join(root, name)
                if os.path.getsize(path) != BYTES:
                    continue
                with open(path, "rb") as f:
                    if hashlib.sha256(f.read()).hexdigest()[:8] == DESIGN_ID:
                        return path
    return None


def short(item):
    """One line of an item for a failure or a note."""
    keys = ("index", "name", "type", "outcome", "verified", "input_provenance",
            "change_difference", "geometric_check", "geometric_deviation", "exact_retry",
            "cleaned_faces", "seconds", "note")
    return json.dumps({k: item[k] for k in keys if k in item})[:800]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    design = find_design()
    if design is None:
        print(f"{LABEL}: skipped (no design {DESIGN_ID} in MITCAD_F3D_BACKUP or "
              f"MITCAD_F3D_CORPUS)")
        return 0

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    output_path = os.path.join(work, "import-output.txt")
    done = timed_run("import", [options.cli, "import-f3d", design, "--save", imported,
                                "--report", report_path, "--hang-limit", "900"],
                     env=dict(os.environ, MITCAD_IMPORT_TRACE="1"))
    output = (done.stdout or "") + (done.stderr or "")
    with open(output_path, "w", encoding="utf-8") as f:
        f.write(output)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{output[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]

    failures = []
    items = report.get("items", [])
    if report.get("stopped"):
        failures.append(f"the import stopped: {json.dumps(report.get('stopped'))[:600]}")
    if len(items) != ITEMS:
        failures.append(f"{len(items)} timeline items in the report, not {ITEMS}")
    if any(not item.get("outcome") for item in items):
        failures.append("an item without an outcome")
    by_index = {item.get("index"): item for item in items}

    for index in sorted(EXPECTED):
        name, outcomes = EXPECTED[index]
        item = by_index.get(index)
        if item is None:
            failures.append(f"no item {index} in the report")
            continue
        if item.get("name") != name:
            failures.append(f"item {index} is {item.get('name')}, not {name}")
        if item.get("outcome") not in outcomes:
            failures.append(f"item {index} is {item.get('outcome')}, not "
                            f"{' or '.join(sorted(outcomes))}: {short(item)}")
        if len(outcomes) > 1:
            print(f"note item {index}: {short(item)}")

    # Revolve2: the stored bodies, and why.
    revolve = by_index.get(REVOLVE, {})
    if revolve.get("outcome") == "fallback" and STALE_WORDS not in (revolve.get("note") or ""):
        failures.append(f"Revolve2's note does not say that {STALE_WORDS}: {short(revolve)}")

    # Extrude7: on state 13 cleaned of 2 narrow faces; falling back, its
    # cut's result refused for a face whose outline crosses itself.
    extrude = by_index.get(EXTRUDE, {})
    note = extrude.get("note") or ""
    words = f"{CLEANED_WORDS}{STATE_13_CLEANED} faces "
    if extrude.get("cleaned_faces") != STATE_13_CLEANED or words not in note:
        failures.append(f"Extrude7 did not run on state 13 cleaned of {STATE_13_CLEANED} faces: "
                        f"{short(extrude)}")
    if extrude.get("outcome") == "fallback" and CROSSING_WORDS not in note:
        failures.append(f"Extrude7's note does not say that {CROSSING_WORDS}: {short(extrude)}")

    # Fillet4: parametric and verified against the file's state after it
    # (mitcad#5263).
    fillet = by_index.get(FILLET, {})
    print(f"note item {FILLET}: {short(fillet)}")
    if fillet.get("outcome") == "parametric" and fillet.get("verified") is not True:
        failures.append(f"Fillet4 is parametric but not verified against the file's state after it: "
                        f"{short(fillet)}")

    # The cleaning's lines of the trace, always: the bands' widths as the
    # cleaning measures them (mitcad#5157).
    trace = cleaning_lines(output)
    if extrude.get("outcome") == "fallback" and not any(KEPT_WIDER in line for line in trace):
        failures.append(f"Extrude7 falls back, but the trace lists no band kept as {KEPT_WIDER}")
    for line in trace[:TRACE_LINES]:
        print(f"trace {line[:400]}")
    if len(trace) > TRACE_LINES:
        print(f"trace ({len(trace) - TRACE_LINES} lines more in {output_path})")

    if failures:
        # What explains it too: the replay's word on its bodies.
        replaced = report.get("replaced")
        if replaced:
            failures.append(f"the replay was replaced: {json.dumps(replaced)[:600]}")
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   Extrude7 falling back on state 13 cleaned of {STATE_13_CLEANED} faces (bands wider "
          f"than the tolerance at a point stay), Fillet4 parametric and verified (mitcad#5263); "
          f"Revolve2 and the other items as before")
    return 0


if __name__ == "__main__":
    sys.exit(main())

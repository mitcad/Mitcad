# SPDX-License-Identifier: MIT
"""A frame corner's three weighted tangent roundings that meet past a tip
they consume, on the stored design (mitcad#5042, follow-up of mitcad#4894).

The design is rank 153 of the fallback chain list: a design of
MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
content id (the first 8 hex digits of its SHA-256). Rank 154 is another
version of it that imports the same. Its Fillet1 (item 37) rounds the three
edges between the frame corner's tubes (radius 19.5) with 2 at a tangency
weight of 2 (the set's `TangencyWeight`; every other set of the design has
1): the stored blends are the conic through the rolling ball's contact
points (mitcad#4862), and past the rod's tip they consume the three blends
cut one another along three curves that meet at one point (port patch
4821). The file adds 104.6 mm3 there (its state after the item).

The bevel path cannot cut its bevels by one another; since mitcad#4894 the
rolling ball fillet of the same edges is built (port patch 4821 cuts its
blends by one another) and re-cut with the conics (`reweight_blends`,
geometry/src/blend.cpp). Before, Fillet1 fell back to the file's bodies.

- The import goes on to its end: 50 timeline items, each with an outcome.
- Fillet1 is parametric and verified against the file's state after it,
  its inputs read (the weight decoded), its change within the import's
  change tolerance (1 %) of the file's +104.6 mm3, and its feature's set
  carries `tangency_weight` 2 with the constant radius 2.
- The items after it as they were with Fillet1 taken from the file's
  bodies (mitcad#4512, the design's journal): parametric, Fillet2 (item
  40) skipped (it left the bodies as they were in the file). Fillet4 (item
  42) is mitcad#5050's (the stored states cleaned of narrow faces): its
  outcome is printed, not asked for.

The items before Fillet1 (Revolve2, Extrude7: mitcad#4649, mitcad#5050)
are not asked for here but by the second check of the same import
(mitcad#6053), f3d-cleaned-stored-states-test.py: it was the test
cli.f3d_cleaned_stored_states, which imported the design a second time. It
runs as a child process on this import's report and output, also where this
check failed, and its failure is named by its old test and its tickets.

The import runs with the roundings' traces on (MITCAD_DRESSUP_TRACE,
MITCAD_DRESSUP_TRIES): a failure prints the weighted re-cut's lines (each
blend's walk and how far its conic surface reaches past it, each cut's
faces and ends on the new surfaces, each try and why it was not made).
The import's and the booleans' traces are on too (MITCAD_IMPORT_TRACE,
MITCAD_BOOLEAN_TRACE): a failing item after Fillet1 prints the import's
lines naming it and the geometry's notes among them (each definition
tried, why it was not taken, the surfaces it met), then the booleans'
lines among them that took a second or more (each one's phases). A
failing run with one of TRACES set in its own environment prints the
import's whole standard error after the failures (a send-back run's trace).
Skipped when the design is not there.

  python3 f3d-frame-corner-roundings-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

from reported_designs import timed_run

LABEL = "f3d frame corner roundings"
DESIGN_ID = "920a1cef"
# (Only files of the design's size are hashed.)
BYTES = 524412
ITEMS = 50
FILLET = 37
# The file's change for Fillet1, mm3 (its state 15 against state 14).
FILE_CHANGE = 104.6
# The import's change tolerance (history.rs `CHANGE`), relative to the
# change.
CHANGE = 0.01
RADIUS = 2.0
WEIGHT = 2.0
# Timeline index -> (name or None when not asked, the outcomes taken).
EXPECTED = {
    FILLET: ("Fillet1", {"parametric"}),
    38: (None, {"parametric"}),
    39: ("Extrude8", {"parametric"}),
    40: ("Fillet2", {"skipped"}),
    41: (None, {"parametric"}),
    # mitcad#5050's: printed, not asked for.
    42: ("Fillet4", {"parametric", "partial", "fallback"}),
}
EXPECTED.update({k: (None, {"parametric"}) for k in range(43, ITEMS)})
EXPECTED[44] = ("Fillet6", {"parametric"})
EXPECTED[45] = ("Fillet7", {"parametric"})
# The traces whose output a failing run prints.
TRACES = ("MITCAD_IMPORT_TRACE", "MITCAD_DRESSUP_TRACE", "MITCAD_DRESSUP_TRIES")
# The lines of the weighted re-cut's trace a failure prints (the roundings'
# traces are always on), at most RECUT_LINES of them.
RECUT_MARKS = ("conic re-cut", "re-cut from the rolling ball")
RECUT_LINES = 500
# The lines of the import's and the booleans' traces (always on) a failure
# prints for each item after Fillet1 that failed: those naming the item
# (with the geometry's notes among them), then the booleans' and threads'
# lines among them of a second or more, at most ITEM_LINES each.
ITEM_MARKS = ("boolean-trace:", "local-boolean-trace:", "thread-trace:")
ITEM_LINES = 300


def seconds_of(line):
    """A trace line's `total=` time in seconds (0 without one)."""
    found = re.search(r"\btotal=([0-9.]+)", line)
    return float(found.group(1)) if found else 0.0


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


def parameter_value(saved, v):
    """A definition's slot as a number: a number or a parameter's name;
    None when it is neither."""
    if isinstance(v, bool):
        return None
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, dict) and "value" in v:
        return parameter_value(saved, v["value"])
    for p in saved.get("parameters", []):
        if p.get("name") == v:
            try:
                return float(p.get("value"))
            except (TypeError, ValueError):
                return None
    return None


def short(item):
    """One line of an item for a failure or a note (its note whole: a
    re-cut's error names each surface's distance and its end)."""
    keys = ("index", "name", "type", "outcome", "verified", "input_provenance",
            "change_difference", "geometric_check", "geometric_deviation", "exact_retry",
            "cleaned_faces", "seconds", "note")
    return json.dumps({k: item[k] for k in keys if k in item})[:3000]


def cleaned_stored_states(report_path, output_path):
    """The second check of the import (mitcad#5050, mitcad#5157,
    mitcad#5263): whether it passed."""
    script = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                          "f3d-cleaned-stored-states-test.py")
    done = subprocess.run([sys.executable, script, "--report", report_path,
                           "--output", output_path],
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          encoding="utf-8", errors="replace")
    print(done.stdout, end="")
    if done.returncode != 0:
        print("FAIL the stored states cleaned of narrow faces (formerly "
              "cli.f3d_cleaned_stored_states; mitcad#5050, mitcad#5157, mitcad#5263): "
              "the lines above")
    return done.returncode == 0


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
    # The roundings' traces are always on: a failure prints the re-cut's
    # lines (RECUT_MARKS) without a traced run. So are the import's and the
    # booleans': a failing item after Fillet1 prints each definition it
    # tried, why it was not taken, and each boolean's phases and time
    # (Extrude8, item 39, ran out of its time on Fillet1's body).
    env = dict(os.environ, MITCAD_DRESSUP_TRACE="1", MITCAD_DRESSUP_TRIES="1",
               MITCAD_IMPORT_TRACE="1", MITCAD_BOOLEAN_TRACE="1")
    done = timed_run("import", [options.cli, "import-f3d", design, "--save", imported,
                                "--report", report_path, "--hang-limit", "900"], env=env)
    output_path = os.path.join(work, "import-output.txt")
    with open(output_path, "w", encoding="utf-8") as f:
        f.write((done.stdout or "") + (done.stderr or ""))
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n"
              f"{((done.stdout or '') + (done.stderr or ''))[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    # The other check of the same import, whatever this one finds.
    cleaned_ok = cleaned_stored_states(report_path, output_path)

    failures = []
    items = report.get("items", [])
    if report.get("stopped"):
        failures.append(f"the import stopped: {json.dumps(report.get('stopped'))[:600]}")
    if len(items) != ITEMS:
        failures.append(f"{len(items)} timeline items in the report, not {ITEMS}")
    if any(not item.get("outcome") for item in items):
        failures.append("an item without an outcome")
    by_index = {item.get("index"): item for item in items}
    # The names of the items after Fillet1 that came out otherwise.
    failed_after = []

    for index in sorted(EXPECTED):
        name, outcomes = EXPECTED[index]
        item = by_index.get(index)
        if item is None:
            failures.append(f"no item {index} in the report")
            continue
        if name is not None and item.get("name") != name:
            failures.append(f"item {index} is {item.get('name')}, not {name}")
        if item.get("outcome") not in outcomes:
            failures.append(f"item {index} is {item.get('outcome')}, not "
                            f"{' or '.join(sorted(outcomes))}: {short(item)}")
            if index > FILLET and item.get("name"):
                failed_after.append(item["name"])
        if len(outcomes) > 1:
            print(f"note item {index}: {short(item)}")

    # Fillet1: verified against the file's state after it, its change the
    # file's +104.6 mm3, its inputs read.
    fillet = by_index.get(FILLET, {})
    if fillet.get("outcome") == "parametric":
        if fillet.get("verified") is not True:
            failures.append(f"Fillet1 is not verified against the file's state after it: "
                            f"{short(fillet)}")
        off = fillet.get("change_difference")
        if off is not None and off > CHANGE:
            failures.append(f"Fillet1's change is {off * 100:.2f} % off the file's "
                            f"+{FILE_CHANGE} mm3, more than {CHANGE * 100:.0f} %: {short(fillet)}")
        if fillet.get("input_provenance") != "read":
            failures.append(f"Fillet1's inputs are {fillet.get('input_provenance')}, not read: "
                            f"{short(fillet)}")

    # Its feature: one set of constant radius 2 at the tangency weight 2.
    with open(imported, encoding="utf-8") as f:
        saved = json.load(f)
    uids = fillet.get("features") or []
    features = [f for f in saved.get("features", []) if f.get("uid") in uids]
    sets = [s for f in features if f.get("type") == "fillet" for s in f.get("sets") or []]
    if fillet.get("outcome") == "parametric":
        if not sets:
            failures.append(f"Fillet1's features {uids} have no fillet set: "
                            f"{json.dumps(features)[:600]}")
        for s in sets:
            size = s.get("size") or {}
            radius = parameter_value(saved, size.get("radius"))
            weight = parameter_value(saved, s.get("tangency_weight"))
            if (size.get("type") != "constant" or radius is None
                    or abs(radius - RADIUS) > 1e-9 or weight is None
                    or abs(weight - WEIGHT) > 1e-9 or s.get("continuity") == "curvature"):
                failures.append(f"Fillet1's set is not tangent of constant radius {RADIUS} at "
                                f"the tangency weight {WEIGHT}: {json.dumps(s)[:600]}")

    if failures:
        # What explains it: the replay's first deviation and the final
        # bodies against the stored ones.
        replaced = report.get("replaced")
        if replaced:
            failures.append(f"the replay was replaced: {json.dumps(replaced)[:600]}")
        for failure in failures:
            print(f"FAIL {failure}")
        # The weighted re-cut's trace (always on): each blend's walk and
        # how far its conic surface reaches, each cut's faces and ends, and
        # each try of the roundings with why it was not made.
        recut = [line for line in (done.stderr or "").splitlines()
                 if any(mark in line for mark in RECUT_MARKS)]
        if recut:
            print(f"the weighted re-cut's trace ({len(recut)} lines, at most {RECUT_LINES}):")
            for line in recut[:RECUT_LINES]:
                print(f"  {line[:2000]}")
        # Each failing item after Fillet1: the import's lines naming it
        # (each definition tried and why it was not taken) and the booleans'
        # and threads' lines among them (each operation's phases and time).
        lines = (done.stderr or "").splitlines()
        for name in failed_after:
            named = [k for k, line in enumerate(lines) if name in line]
            if not named:
                continue
            window = lines[named[0]:named[-1] + 1]
            own = [line for line in window if name in line or line.startswith("geometry:")]
            print(f"the import's lines on {name} ({len(own)} lines, at most {ITEM_LINES}):")
            for line in own[:ITEM_LINES]:
                print(f"  {line[:2000]}")
            slow = [line for line in window
                    if any(line.startswith(mark) for mark in ITEM_MARKS) and seconds_of(line) >= 1.0]
            print(f"the operations of {name} of a second or more ({len(slow)} lines, "
                  f"at most {ITEM_LINES}):")
            for line in slow[:ITEM_LINES]:
                print(f"  {line[:2000]}")
        # A traced run (one of TRACES set, as a send-back run asks) shows
        # the import's standard error after the failures: the import's and
        # the roundings' traces, each try's time and why it was not made.
        if any(os.environ.get(variable) for variable in TRACES):
            print("the import's standard error, traced:")
            for line in (done.stderr or "").splitlines():
                print(f"  {line}")
        return 1
    print(f"ok   Fillet1's three weighted tangent roundings meeting past the tip parametric, "
          f"verified ({short(fillet)}), the items after it as before")
    return 0 if cleaned_ok else 1


if __name__ == "__main__":
    sys.exit(main())

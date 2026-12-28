# SPDX-License-Identifier: MIT
"""A reported design with a symmetric pattern measured by its extent and a
rounding over the pattern's countersunk holes (mitcad#6249; never committed).

The design is the reporter's archive under MITCAD_MITCAD_REPORTED
(`github-1886`), found by its content id (the first 8 hex digits of the
SHA-256 of the `.f3d` or of the `.zip` that holds it) and copied into the
work folder. Its 12 timeline items: a tube on two legs with flanges, a
countersunk hole in one flange, its Rectangular Pattern (9 along the
flange, symmetric, by an extent of 70 mm to each side), a Mirror of it to
the shorter flange, and roundings, the first of 8 mm at the foot of both
legs over all the holes.

One import, with its JSON report, and the imported design read twice:
`--part import` opens it with the results the import handed over
(`import-f3d --result-store`), as the application opens an import;
`--part opened`, a ctest of its own after that one, opens the same saved
design without them, so that every feature is evaluated again (28 s of the
128 s both took in one test, mitcad#6804). It imports the design itself where
no finished import by this `mitcad-cli` lies in the work folder (run alone, or
the import failed), and checks that report too. Both check the body:

- every item is parametric, the pattern, the mirror and the roundings
  verified against the file's states (before, the extent was taken as the
  whole span: the holes lay at 0, ±8.75, …, ±35 mm, reported as verified, and
  the first rounding fell back);
- the rounding of 1 mm round the legs' ends too (Fillet2, mitcad#6518): it
  runs on past the end of the longer leg's inner edge, up along the 10 mm
  rounding there, and ends where that one runs tangentially into the tube's
  end, carried on over its cylinder continued and cut off by the end's plane
  (geometry/src/tangent_ends.hpp; it came in as the stored body before);
- the bores (radius 1.75) lie at 0, ±17.5, ±35, ±52.5 and ±70 mm along the
  long flange, at 0, ±17.5 and ±35 mm along the short one, and nowhere else;
- the first rounding's faces (radius 8) are the file's: ten pieces on the
  long flange, six on the short one;
- the body has the file's 116 faces (mitcad#6647): the last rounding
  (Fillet5) is one face along each end of the tube. At one end it had been
  built 0.1 % smaller than asked, in three pieces
  (core/import/docs/f3d-history.md, "A rounding that ends where the face
  beside it runs tangentially into another"); so its cylinders have the
  radius asked for too, and the two pieces at the legs' ends lie on their
  tori, which one refused face elsewhere on the body had prevented. The rim
  at that end lies on its torus too: its last piece stayed a B-spline of its
  own (117 faces) while its short contact with the tube was put on a circle
  fitted through three points. The rim at z = +45 lies on its torus too
  (mitcad#7186): it was refused while the volume before the conversion was
  measured 2.8 mm3 off. Where the count is wrong, the import's trace says
  which walked face was refused and why (print_walked).

The steps of a rounding that is not parametric are printed, those past such
an end first.

Skipped when the folder or the design is not there.

  python3 f3d-reported-symmetric-extent-test.py --cli <mitcad-cli> --work <folder> --part import|opened
"""

import argparse
import collections
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import zipfile

from reported_designs import run

FOLDER = "github-1886"
# The `.f3d` and the reporter's archive that holds it.
IDS = {"5512a94c", "f7891fe5"}
SKIP = "f3d reported symmetric extent: skipped"
ITEMS = 12
VERIFIED = ["R-Pattern1", "Mirror1", "Fillet4", "Fillet1", "Fillet2", "Fillet5"]
BORE = 1.75
ROUNDING = 8.0
# The bores' places (x, z), mm.
HOLES = sorted([(-22.75, 17.5 * k) for k in range(-4, 5)] + [(22.75, 17.5 * k) for k in range(-2, 3)])
# The rounding's faces by the side of the design they lie on.
PIECES = {-1: 10, 1: 6}
LENGTH = 1e-3  # mm
# The file's faces of the body after the last item, that item's radius and
# its pieces on a torus: the rim at each end of the tube (at z = +45 since
# mitcad#7186), and one about a leg's rounding at each end.
FACES = 116
LAST_ROUNDING = 1.0
LAST_TORI = 4
# The most steps printed of an item that failed, and the words of those that
# are printed first (over_tangent_ends).
STEPS = 60
FIRST = "past an end where a round face runs into a plane"
# The most lines of the trace printed of walked faces (print_walked).
WALKED = 40
# In the work folder: the imported design, its report and the results the
# import handed over.
IMPORTED = "imported.mitcad"
REPORT = "report.json"
STORE = "results"
# Written once an import has ended and saved both: its mark, emptied before the
# next one begins.
FINISHED = "import-finished.txt"
MARK = "finished"


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design copied into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path) or not name.lower().endswith((".f3d", ".zip")):
            continue
        with open(path, "rb") as f:
            data = f.read()
        found = None
        if name.lower().endswith(".f3d"):
            found = data if content_id(data) in IDS else None
        else:
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.filename.lower().endswith(".f3d"):
                        inner = z.read(info)
                        if content_id(data) in IDS or content_id(inner) in IDS:
                            found = inner
                            break
        if found is not None:
            design = os.path.join(work, "reported.f3d")
            with open(design, "wb") as f:
                f.write(found)
            return design
    print(f"{SKIP} (no design {sorted(IDS)} in the folder)")
    return None


def print_steps(item, trace):
    """The steps the fillets of an item that failed took (its features' lines
    of MITCAD_DRESSUP_TRACE and MITCAD_DRESSUP_TRIES), the first ones."""
    features = [str(f) for f in item.get("features", [])]
    lines = [line for line in trace.splitlines()
             if line.startswith("dressup-") and "walked face" not in line
             and any(re.search(rf"\b{re.escape(f)}\b", line) for f in features)]
    lines.sort(key=lambda line: FIRST not in line)
    for line in lines[:STEPS]:
        print(f"note {item.get('name')}: {line[:400]}")
    if len(lines) > STEPS:
        print(f"note {item.get('name')}: {len(lines) - STEPS} more steps in import-output.txt")


def print_walked(work, features):
    """What the import's trace (import-output.txt) says of the walked faces of
    `features`: the surface each was put on, how far its boundary moved, and
    which were refused and why; the last lines, those of the result kept."""
    path = os.path.join(work, "import-output.txt")
    if not os.path.isfile(path):
        print("note no trace of the import in the work folder")
        return
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.rstrip() for line in f if line.startswith("dressup-trace: walked face")
                 and "an input face" not in line and any(f"[{feature}:" in line for feature in features)]
    print(f"note the import's trace of the walked faces of {features}, its last {min(len(lines), WALKED)} "
          f"of {len(lines)} lines:")
    for line in lines[-WALKED:]:
        print(f"note   {line[:400]}")


def print_searches(trace):
    """Where the import's searches past narrow faces went (mitcad#6804): how
    many it made, their seconds on all threads, how many it took from the same
    search made before, how many builds of the kernel it left out so, and how
    long the results cut out again took."""
    made, seconds, taken, cuts, cut_seconds = 0, 0.0, 0, 0, 0.0
    for line in trace.splitlines():
        if not line.startswith("dressup-trace") or "past the narrow faces: try" not in line:
            continue
        if "taken from the same search" in line:
            taken += "the fillet on it built" in line or "the fillet on it failed" in line or "nothing to fill" in line
        elif regions := re.search(r"regions ([\d.]+) s", line):
            made += 1
            seconds += float(regions[1])
        if cut := re.search(r"(?:cut out again in|in all, the cut) ([\d.]+) s", line):
            cuts += 1
            cut_seconds += float(cut[1])
    left_out = trace.count("the kernel's build left out: the same contours failed")
    print(f"note searches past narrow faces: {made} made, {seconds:.1f} s on all threads; {taken} taken from "
          f"the same made before; {left_out} builds of the kernel left out")
    print(f"note results cut out again: {cuts}, {cut_seconds:.1f} s on all threads")


def cylinders(faces, radius):
    return [f for f in faces if abs(f.get("radius", 0.0) - radius) < LENGTH]


def mark(work, text):
    with open(os.path.join(work, FINISHED), "w", encoding="utf-8") as f:
        f.write(text)


def import_finished(cli, work):
    """Whether the work folder holds a finished import, made since `cli` was
    built."""
    path = os.path.join(work, FINISHED)
    try:
        with open(path, encoding="utf-8") as f:
            if f.read().strip() != MARK:
                return False
        return (os.path.getmtime(path) >= os.path.getmtime(cli)
                and all(os.path.isfile(os.path.join(work, name)) for name in (IMPORTED, REPORT)))
    except OSError:
        return False


def import_design(cli, work, design):
    """The design imported and saved in `work`, its results handed over to
    the empty store there: the report's items, or None after a FAIL line."""
    mark(work, "")
    # (The test's own store, empty at the start: no results of an earlier run.)
    store = os.path.join(work, STORE)
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store, exist_ok=True)
    started, processor = time.monotonic(), os.times()
    done = subprocess.run([cli, "import-f3d", design, "--save", os.path.join(work, IMPORTED),
                           "--report", os.path.join(work, REPORT), "--result-store", store],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=dict(os.environ, MITCAD_DRESSUP_TRACE="1", MITCAD_DRESSUP_TRIES="1"))
    # (Its processor time tells a busy machine from work of its own; 0 on Windows.)
    ended = os.times()
    spent = ended.children_user + ended.children_system - processor.children_user - processor.children_system
    print(f"time import: {time.monotonic() - started:.1f} s, {spent:.1f} s of processor time")
    output = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(output)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{output[-4000:]}")
        return None
    items = read_items(work)
    mark(work, MARK)
    for item in items:
        print(f"note {item.get('name')}: {item.get('outcome')}, verified {item.get('verified')}, "
              f"{item.get('seconds')} s")
        if item.get("outcome") != "parametric":
            print_steps(item, output)
    print_searches(output)
    return items


def read_items(work):
    with open(os.path.join(work, REPORT), encoding="utf-8") as f:
        return json.load(f)["designs"][0].get("items", [])


def check_items(items):
    """The failures of the import's report, in words."""
    failures = []
    if len(items) != ITEMS:
        failures.append(f"{len(items)} timeline items in the report, not {ITEMS}")
    for item in items:
        if item.get("outcome") != "parametric":
            failures.append(f"{item.get('name')} is {item.get('outcome')}: {str(item.get('note'))[:600]}")
    by_name = {str(item.get("name")): item for item in items}
    for name in VERIFIED:
        item = by_name.get(name, {})
        if item.get("verified") is not True:
            failures.append(f"{name} does not match the file's state after it: verified "
                            f"{item.get('verified')}, {str(item.get('note'))[:600]}")
    return failures


def check_body(cli, work, case, items, store=None):
    """The failures of the imported design's body, opened with the results
    of `store` where given: its faces, its bores and the first rounding's
    pieces."""
    made = [i for i in items if i.get("type") == "ExtrudeFeature" and i.get("features")]
    if not made:
        return ["no extrusion made a feature"]
    failures = []
    # The body is the first extrusion's.
    body = f"{made[0]['features'][0]}.b0"
    _, answer = run(cli, work, case, os.path.join(work, IMPORTED), [],
                    query={"query": "faces", "body": body, "geometry": True}, store=store)
    every = answer.get("faces", []) if isinstance(answer, dict) else answer if isinstance(answer, list) else []
    kinds = collections.Counter(str(f.get("surface")) for f in every)
    print(f"note {len(every)} faces of {body}, the file's {FACES}: {dict(sorted(kinds.items()))}")
    last = [str(n) for i in items if i.get("name") == "Fillet5" for n in i.get("features", [])]
    rounded = [f for f in every
               if any(str(n).startswith(f"{feature}:") for feature in last for n in f.get("names", []))]
    found = len(failures)
    if len(every) != FACES:
        failures.append(f"{body} has {len(every)} faces, the file's {FACES}")
    smaller = [f for f in rounded if f.get("surface") == "cylinder"
               and abs(f.get("radius", 0.0) - LAST_ROUNDING) > 1e-6]
    if smaller:
        failures.append(f"Fillet5 has cylinders of radius {[f.get('radius') for f in smaller]}, "
                        f"not {LAST_ROUNDING}")
    tori = [f for f in rounded if f.get("surface") == "torus"]
    if len(tori) < LAST_TORI:
        failures.append(f"Fillet5 has {len(tori)} faces on a torus, not {LAST_TORI} or more")
    if len(failures) > found:
        for f in rounded:
            print(f"note   {f.get('surface')} {f.get('names')} area {f.get('area')} box {f.get('bbox')}")
        print_walked(work, last)
    faces = [f for f in every if f.get("surface") == "cylinder"]
    holes = sorted({(round(f["origin"][0], 3) + 0.0, round(f["origin"][2], 3) + 0.0)
                    for f in cylinders(faces, BORE)})
    print(f"note the bores: {holes}")
    if len(holes) != len(HOLES) or any(abs(a - b) > LENGTH for got, want in zip(holes, HOLES)
                                       for a, b in zip(got, want)):
        failures.append(f"the bores of {body} lie at {holes}, not {HOLES}")
    for sign, count in PIECES.items():
        pieces = [f for f in cylinders(faces, ROUNDING) if f["origin"][0] * sign > 0]
        print(f"note the rounding's pieces at x {'<' if sign < 0 else '>'} 0: {len(pieces)}")
        if len(pieces) != count:
            failures.append(f"the first rounding has {len(pieces)} faces at x "
                            f"{'<' if sign < 0 else '>'} 0, the file's {count}")
    return failures


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=["import", "opened"], default="import")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    design = find_design(work)
    if design is None:
        return 0

    if options.part == "import":
        items = import_design(options.cli, work, design)
        if items is None:
            return 1
        failures = check_items(items)
        failures += check_body(options.cli, work, "imported", items, os.path.join(work, STORE))
        passed = ("the symmetric pattern by extent places its holes where the file does, and the "
                  "roundings are parametric")
    else:
        failures = []
        if import_finished(options.cli, work):
            items = read_items(work)
        else:
            print("note no finished import in the work folder: the design is imported here")
            items = import_design(options.cli, work, design)
            if items is None:
                return 1
            failures = check_items(items)
        failures += check_body(options.cli, work, "opened", items)
        passed = "the saved design evaluated again has the same holes and roundings"

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   {passed}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

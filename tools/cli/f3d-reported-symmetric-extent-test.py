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

One import, with its JSON report, and one reading of the imported design:

- every item but one is parametric, the pattern, the mirror and the
  roundings verified against the file's states (before, the extent was taken
  as the whole span: the holes lay at 0, ±8.75, …, ±35 mm, reported as
  verified, and the first rounding fell back);
- the one is the rounding of 1 mm round the legs' ends, a known gap: it ends
  where the 10 mm rounding runs tangentially into the tube's end, and the
  file carries it on there over that rounding's cylinder continued, cut off
  by the end's plane
  (core/import/docs/f3d-history.md, "A rounding that ends where the face
  beside it runs tangentially into another"). MitCad has no such end yet. It
  may come in as the stored body for that cause alone; once it is
  parametric it has to match the file's state like the others;
- the bores (radius 1.75) lie at 0, ±17.5, ±35, ±52.5 and ±70 mm along the
  long flange, at 0, ±17.5 and ±35 mm along the short one, and nowhere else;
- the first rounding's faces (radius 8) are the file's: ten pieces on the
  long flange, six on the short one.

The steps of a rounding that is not parametric are printed.

Skipped when the folder or the design is not there.

  python3 f3d-reported-symmetric-extent-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile

from reported_designs import run

FOLDER = "github-1886"
# The `.f3d` and the reporter's archive that holds it.
IDS = {"5512a94c", "f7891fe5"}
SKIP = "f3d reported symmetric extent: skipped"
ITEMS = 12
VERIFIED = ["R-Pattern1", "Mirror1", "Fillet4", "Fillet1", "Fillet2", "Fillet5"]
# Items that may still come in as stored bodies, each for the one cause named.
GAPS = {"Fillet2": "the geometry kernel cannot end the rounding at a vertex: "
                   "the rounding's contact does not reach the edge at the vertex"}
BORE = 1.75
ROUNDING = 8.0
# The bores' places (x, z), mm.
HOLES = sorted([(-22.75, 17.5 * k) for k in range(-4, 5)] + [(22.75, 17.5 * k) for k in range(-2, 3)])
# The rounding's faces by the side of the design they lie on.
PIECES = {-1: 10, 1: 6}
LENGTH = 1e-3  # mm
# The most steps printed of an item that failed.
STEPS = 60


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
    for line in lines[:STEPS]:
        print(f"note {item.get('name')}: {line[:400]}")
    if len(lines) > STEPS:
        print(f"note {item.get('name')}: {len(lines) - STEPS} more steps in import-output.txt")


def cylinders(faces, radius):
    return [f for f in faces if abs(f.get("radius", 0.0) - radius) < LENGTH]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    design = find_design(work)
    if design is None:
        return 0

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    done = subprocess.run([options.cli, "import-f3d", design, "--save", imported, "--report", report_path],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=dict(os.environ, MITCAD_DRESSUP_TRACE="1", MITCAD_DRESSUP_TRIES="1"))
    output = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(output)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{output[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        items = json.load(f)["designs"][0].get("items", [])

    failures = []
    gaps = set()
    if len(items) != ITEMS:
        failures.append(f"{len(items)} timeline items in the report, not {ITEMS}")
    for item in items:
        print(f"note {item.get('name')}: {item.get('outcome')}, verified {item.get('verified')}, "
              f"{item.get('seconds')} s")
        name = str(item.get("name"))
        if (name in GAPS and item.get("outcome") == "fallback"
                and GAPS[name] in str(item.get("note")).split("; the other definitions:")[0]):
            gaps.add(name)
            print(f"note {name}: a known gap, the stored body stands in: {str(item.get('note'))[:300]}")
            print_steps(item, output)
        elif item.get("outcome") != "parametric":
            failures.append(f"{item.get('name')} is {item.get('outcome')}: {str(item.get('note'))[:600]}")
            print_steps(item, output)
    by_name = {str(item.get("name")): item for item in items}
    for name in VERIFIED:
        item = by_name.get(name, {})
        if name in gaps:
            continue
        if item.get("verified") is not True:
            failures.append(f"{name} does not match the file's state after it: verified "
                            f"{item.get('verified')}, {str(item.get('note'))[:600]}")

    # The bores and the rounding's faces of the body, the first extrusion's.
    made = [i for i in items if i.get("type") == "ExtrudeFeature" and i.get("features")]
    if not made:
        failures.append("no extrusion made a feature")
    else:
        body = f"{made[0]['features'][0]}.b0"
        _, answer = run(options.cli, work, "imported", imported, [],
                        query={"query": "faces", "body": body, "geometry": True, "surface": "cylinder"})
        faces = answer.get("faces", []) if isinstance(answer, dict) else []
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

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the symmetric pattern by extent places its holes where the file does, and the "
          "rounding over them is parametric" + (f"; known gaps: {', '.join(sorted(gaps))}" if gaps else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())

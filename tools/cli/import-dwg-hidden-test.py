# SPDX-License-Identifier: MIT
"""What a .dwg drawing hides comes in hidden (mitcad#6300): the reader's test
drawing with its case "hidden" (core/dwg/src/testfile.rs) imported by
`mitcad-cli import-dwg`, every placed body compared with what the drawing
shows of it.

- Solids on a frozen layer and one invisible on its own, an invisible 3D
  face: hidden bodies.
- The block Plate, all on layer 0: shown where its insert's layer is on, its
  occurrences on the layer that is off, on the frozen one and of the
  invisible insert hidden. The same through the block Cell.
- The block Frame, a cube on layer 0 and a cylinder on a layer that is on:
  the insert on the layer that is off shows the cylinder alone (the
  component "Frame (1)"), the one on the frozen layer nothing. The scaled
  inserts, copied into the design, the same.

How each version of the format stores these states is core.dwg's.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

# Each placed body: the occurrences above it, its name, whether it is shown.
# The bodies directly in the design have the root component's name above
# them, written here as "". A body's name is the document's: one that is
# taken already gets a number, so Frame's cube is "Solid 1 (2)".
EXPECTED = {
    # The 3D faces, the polyface mesh and the subdivision mesh, shown; the
    # invisible 3D face.
    ("", "Mesh 1"): True,
    ("", "Mesh 2"): True,
    ("", "Mesh 3"): True,
    ("", "Mesh 4"): False,
    # The test drawing's scaled insert.
    ("", "Solid 1"): True,
    # On the frozen layer, and invisible.
    ("", "Solid 2"): False,
    ("", "Solid 3"): False,
    # Frame scaled, on the layer that is off: its cube on layer 0 hidden, its
    # cylinder shown; on the frozen layer: both hidden.
    ("", "Solid 4"): False,
    ("", "Solid 5"): True,
    ("", "Solid 6"): False,
    ("", "Solid 7"): False,
    ("Plate:1", "Plate"): True,
    ("Plate:2", "Plate"): False,
    ("Plate:3", "Plate"): False,
    ("Plate:4", "Plate"): False,
    ("Frame:1", "Solid 1 (2)"): True,
    ("Frame:1", "Solid 2 (2)"): True,
    ("Frame (1):1", "Solid 1 (3)"): False,
    ("Frame (1):1", "Solid 2 (3)"): True,
    ("Frame:2", "Solid 1 (2)"): False,
    ("Frame:2", "Solid 2 (2)"): False,
    ("Cell:1/Plate:5", "Plate"): True,
    ("Cell:2/Plate:5", "Plate"): False,
}
# A placed body's line: its place, name and id, and whether it is hidden. The
# id is matched as one: names have parentheses too, and so has "(hidden)".
PLACED = re.compile(r"^  (.+)/([^/]+) \(F\d+\.b\d+\)( \(hidden\))?: volume ", re.MULTILINE)
# The test drawing's own blocks: 2 Segments of a chord and 2 Braces each, and
# an array of 6 Braces, all shown.
OTHERS = 12


def run(*command):
    result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8")
    if result.returncode != 0:
        sys.exit(f"{command[1:]} exited with {result.returncode}:\n{result.stdout}{result.stderr}")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True, type=Path)
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    drawing = str(args.work / "hidden.dwg")
    run(args.cli, "import-dwg", "--write-test", drawing, "--version", "R2018", "--case", "hidden")
    # --check: every body built and valid, within the drawing's extents.
    text = run(args.cli, "import-dwg", drawing, "--check")

    failures = []
    for line in [
        "18 bodies (14 solids, 4 meshes; 18 valid), 6 components",
        # Bodies: 6 in the design, 1 in Frame (1). Occurrences: 3 of Plate,
        # 1 of Frame and 1 of Cell.
        "Hidden, as in the drawing: 7 bodies, 5 occurrences",
        "Component Frame (1): 2 bodies, 1 occurrences (1 placements)",
    ]:
        if line not in text:
            failures.append(f"not in the report: {line}")

    placed = text.partition("\nPlaced bodies: ")[2]
    found = {}
    for at, name, hidden in PLACED.findall(placed):
        key = (at if ":" in at else "", name)
        if key in found:
            failures.append(f"placed twice: {key}")
        found[key] = not hidden
    others = {k: v for k, v in found.items() if re.match(r"(Segment|Brace):", k[0])}
    if len(others) != OTHERS or not all(others.values()):
        failures.append(f"the test drawing's own blocks: {others}")
    for key in sorted(EXPECTED.keys() | (found.keys() - others.keys())):
        want, have = EXPECTED.get(key), found.get(key)
        if want != have:
            failures.append(f"{key}: shown {have}, expected {want}")

    if failures:
        print("\n".join(failures))
        sys.exit(f"{len(failures)} failures in the import's output:\n{text}")
    print(f"dwg hidden content: {len(found)} placed bodies as the drawing shows them")


if __name__ == "__main__":
    main()

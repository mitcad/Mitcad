# SPDX-License-Identifier: MIT
"""Thicken of a band round a box whose free edge crosses the box's edges at an
angle, on the reporter's design (mitcad#8161, MitCad Cloud report 2824; never
committed), with the real kernel.

The design is in `cloud-2824/` under MITCAD_MITCAD_REPORTED, found by its
content id. A spline projected on a box splits four of its faces; an Offset
Surface of 0 mm of the four pieces within its outline is the band, folded over
three of the box's edges, which Thicken1 thickens by 1 mm. At each edge of the
box the wall had a fin.

One mitcad-cli run adds a Thicken of the band as a new body and asks after
each of 1 mm, -1 mm and 1 mm symmetric: the feature built, and its body is one
valid solid. The one on the outside of the box holds the band's area times
the thickness and, along each crease, a square of the thickness: a fin adds to
that.

Skipped when the folder or the design is not there.

  python3 thicken-oblique-creases-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "cloud-2824"
DESIGN = "7386fb1c"
SKIP = "thicken oblique creases reported: skipped"

THICKEN = "F8161"
CASES = (("1 mm", 1.0, False), ("-1 mm", -1.0, False), ("1 mm symmetric", 1.0, True))
VOLUME_WITHIN = 2.0e-3  # mm3

BODIES = {"query": {"query": "bodies", "properties": True}}


def is_crease(edge):
    """Whether the edge lies between two faces: `E{A|B}`, A and B not one."""
    name = edge.get("name") or ""
    if not name.startswith("E{"):
        return False
    inner = name[2:name.rindex("}")]
    depth = 0
    for i, c in enumerate(inner):
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "|" and depth == 0:
            return inner[:i] != inner[i + 1:]
    return False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0

    stored = load(design)
    sheets = feature(stored, "Thicken1")["bodies"]
    check(len(sheets) == 1, f"Thicken1 thickens {sheets}, not one body")
    steps = [{"cmd": "set_marker", "position": len(stored["features"])}, BODIES,
             {"query": {"query": "edges", "body": sheets[0]}}]
    for k, (_, thickness, symmetric) in enumerate(CASES):
        steps += [{"cmd": "edit_feature" if k else "add_feature", "uid": THICKEN, "def": {
                      "type": "thicken", "bodies": sheets, "thickness": thickness, "symmetric": symmetric,
                      "operation": "new_body", "participants": []}},
                  {"query": {"query": "feature", "uid": THICKEN}},
                  BODIES,
                  {"query": {"query": "check_geometry", "bodies": [f"{THICKEN}.b0"], "intersections": False}}]
    answers = run(options.cli, work, "thickened", design, steps, answers=True)[2]

    band = [b for b in answers[1] if b["uid"] == sheets[0]]
    check(len(band) == 1 and band[0]["faces"] == 4, f"the band is {band}, not one body of four faces")
    creases = [e["length"] for e in answers[2] if is_crease(e)]
    free = [e for e in answers[2] if not is_crease(e)]
    wanted = band[0]["area"] + sum(creases)
    # Everything measured, before the first check.
    print(f"the band: {band[0]['area']:.6f} mm2, creases of {creases} mm, free edges "
          f"{[(e['curve'], e['length']) for e in free]}; {wanted:.6f} mm3 for 1 mm on the outside")
    volumes = {}
    for k, (case, _, _) in enumerate(CASES):
        built, bodies, checked = answers[4 + 4 * k:7 + 4 * k]
        made = [b for b in bodies if b["uid"].startswith(f"{THICKEN}.")]
        volumes[case] = sum(b["volume"] for b in made)
        print(f"{case}: {built.get('status')}, {[(b.get('kind'), b['faces']) for b in made]} faces, "
              f"{volumes[case]:.6f} mm3, checked: {str(checked)[:400]}")

    # The projected outline is one loop that crosses three edges of the box, each
    # twice. A crease that is not sewn would be two free lines.
    check(len(creases) == 3, f"the band has creases of {creases} mm, not three")
    check(all(e["curve"] == "bspline" for e in free), "a free edge of the band is not on the projected spline")
    for k, (case, _, _) in enumerate(CASES):
        built, bodies, checked = answers[4 + 4 * k:7 + 4 * k]
        check(built.get("status") == "ok", f"{case}: the Thicken is {built}")
        made = [b for b in bodies if b["uid"].startswith(f"{THICKEN}.")]
        check(len(made) == 1 and made[0].get("kind") == "solid", f"{case}: made {made}, not one solid")
        sound = checked.get("bodies", [])
        check(len(sound) == 1 and sound[0].get("valid") is True, f"{case}: not valid: {str(checked)[:800]}")

    outside = max(volumes["1 mm"], volumes["-1 mm"])
    check(abs(outside - wanted) <= VOLUME_WITHIN,
          f"1 mm on the outside holds {outside:.6f} mm3, not {wanted:.6f}: {outside - wanted:.6f} beside the band")
    print("ok   the band thickened to each side and to both: valid, no fin at the box's edges")
    return 0


if __name__ == "__main__":
    sys.exit(main())

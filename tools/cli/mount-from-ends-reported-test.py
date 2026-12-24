# SPDX-License-Identifier: MIT
# check-all sources: core/model-build/src/mount.rs core/model-build/src/place.rs core/model-api/src/build.rs
"""Where End A and End B are for Mount Component's From, on the reporter's
design of MitCad Cloud report #2385 (mitcad#6293), with the real kernel.

The design lies in cloud-2385/ under MITCAD_MITCAD_REPORTED, found by its
content id or its archive's: a frame of eight square tubes, each 1000 long,
in the component Component1 (O1), and an imported component (C10) with no
mount setup. The report's mount is previewed (`build_mount_preview`) with
the reporter's own picks: C10's flat face and two of its holes, the -Y side
of the standing tube C2, Offset 0, holes through the first wall.

- From End B, as reported: the holes where the reporter's log has them
  (17.463 and 122.238 from End B), and `from_ends` at the tube's two ends on
  its axis, (0, 0, 0) and (0, 0, 1000);
- From End A: the same ends, the component moved to the End A half;
- a tube placed on another tube's side has that one's ends in `build_parts`,
  1000 apart; the first tube and one on an end have none.

Skipped when the folder or the design is not there.

  python3 mount-from-ends-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, dist, find_design, run

FOLDER = "cloud-2385"
ARCHIVE = "46952234"  # the report's archive
DESIGN = "28fa781e"  # the design in it
SKIP = "mount from ends reported: skipped"

LENGTH = 1000.0
TOLERANCE = 0.01  # mm
END_A = [0.0, 0.0, 0.0]
END_B = [0.0, 0.0, LENGTH]
# The holes' heights in the reporter's log, From End B with Offset 0.
REPORTED_HOLES = [877.762, 982.537]

SETUP = {"face": {"body": "F17.b3", "face": "F17:import(65)"},
         "holes": [{"body": "F17.b3", "face": "F17:import(305)"},
                   {"body": "F17.b3", "face": "F17:import(301)"}]}


def preview(end):
    return {"query": "build_mount_preview", "component": "C10", "setup": SETUP,
            "at": {"occurrence": "O2",
                   "geometry": {"body": "F1.b0", "face": "F1:part(F2:side(c30[c29,c34]))"},
                   "point": [0, -25.4, 950], "offset": 0, "from": end},
            "hole": {"depth": "first_wall"}}


def check_ends(answer, case):
    ends = answer.get("from_ends")
    check(isinstance(ends, dict), f"{case}: no from_ends: {str(answer)[:400]}")
    for key, wanted in (("a", END_A), ("b", END_B)):
        check(dist(ends[key], wanted) <= TOLERANCE, f"{case}: end {key} at {ends[key]}, not {wanted}")
    print(f"ok   {case}: End A at {ends['a']}, End B at {ends['b']}")


def heights(answer):
    return sorted(h["at"]["origin"][2] for h in answer["holes"])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0

    _, (from_b, from_a, listed) = run(options.cli, work, "mount", design, [],
                                      query=[preview("b"), preview("a"), {"query": "build_parts"}])

    check_ends(from_b, "from End B")
    found = heights(from_b)
    check(len(found) == 2 and all(abs(f - w) <= TOLERANCE for f, w in zip(found, REPORTED_HOLES)),
          f"from End B: the holes at {found}, not {REPORTED_HOLES} as reported")
    check_ends(from_a, "from End A")
    found = heights(from_a)
    check(len(found) == 2 and 0.0 < found[0] and found[1] < LENGTH / 2.0,
          f"from End A: the holes at {found}, not at End A")
    print(f"ok   from End A the component is at End A: its holes at {found}")

    parts = {p["component"]: p for p in listed["parts"]}
    for uid in ("C2", "C3", "C5"):
        check(parts[uid]["from_ends"] is None, f"{uid} is on no side: {parts[uid]['from_ends']}")
    for uid in ("C4", "C6", "C7", "C8", "C9"):
        ends = parts[uid]["from_ends"]
        check(isinstance(ends, dict) and abs(dist(ends["a"], ends["b"]) - LENGTH) <= TOLERANCE,
              f"{uid}: the ends of the tube it is on are {ends}")
    print("ok   the tubes on another one's side have its ends")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
# check-all sources: core/model-build/src/mount.rs core/model-build/src/place.rs core/model-api/src/build.rs
"""Mount Component from End B with Count on the reporter's design of MitCad
Cloud report #2609 (mitcad#7306), with the real kernel.

The design lies in cloud-2609/ under MITCAD_MITCAD_REPORTED, found by its
content id or its archive's: a frame in the component Component1 (C1, active)
with an imported component (C16) mounted on four of its tubes from End A, ten
or nine of them 100 apart. The fifth tube (C10, O10, its body F20.b0) is
joined from the other rail, and the reporter's click on its side took From
End B: every try was refused with "the hole meets no wall", for the copies
went off End B instead of towards End A.

The report's mount, with the panel's values (End B, 50 mm, Count 9, Spacing
100 mm, tapped through the first wall, ISO 4017 screws with washers):

- previewed: on the side picked (face_yp), its holes centred across it, where
  the same mount from End A has them from that end (57.144 and 112.706),
  through the near wall, the copies 150 to 850 from End B;
- mounted as the panel does it (the mount, then the screws and the copies as
  the set's edit): nine mounts on the tube, 50 to 850 from End B, the tube
  losing the 18 bores through its near wall;
- the 39 mounts the design has stay as they are stored.

Skipped when the folder or the design is not there.

  python3 mount-end-b-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, dist, find_design, load, off_line, run

FOLDER = "cloud-2609"
ARCHIVE = "3d6fa4f4"  # the report's archive
DESIGN = "a08f2307"  # the design in it
SKIP = "mount end b reported: skipped"

TOLERANCE = 0.01  # mm
HALF = 25.4  # the tube's side from its axis
WALL = 3.175
HOLES = [57.144, 112.706]  # from the end, as on the tubes mounted 50 from End A
COPIES = [150.0 + 100.0 * k for k in range(8)]
BORE = 4.133974596  # an M5 thread's, as the design's mounts have it
NEXT = "C211"  # the copy the mount makes: the design's components end at C210

AT = {"occurrence": "O10", "geometry": {"body": "F20.b0", "face": "F20:part(F2:side(c40[c39,c44]))"},
      "offset": "50 mm", "from": "b"}
HOLE = {"kind": "tapped", "depth": "first_wall"}
HARDWARE = {"screw": "iso4017", "washer": True, "nut": False, "length": 16}
REPEAT = {"count": 9, "distance": "100 mm"}


def same(a, b):
    """Two records' values, numbers within a micrometre."""
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= 1e-3
    return a == b


def check_preview(answer):
    check(answer["side"] == "face_yp", f"on {answer['side']}, not the side picked")
    a, b = answer["from_ends"]["a"], answer["from_ends"]["b"]
    length = dist(a, b)
    along = [(a[i] - b[i]) / length for i in range(3)]
    found = []
    for hole in answer["holes"]:
        origin = hole["at"]["origin"]
        far = sum((origin[i] - b[i]) * along[i] for i in range(3))
        # Centred across the side: no farther from the tube's axis than the
        # side itself is.
        out = off_line(origin, b, along)
        check(abs(out - HALF) <= TOLERANCE, f"a hole {out} from the tube's axis, not {HALF}: not centred on the side")
        crossings = hole["crossings"]
        wanted = [0.0, WALL, 2 * HALF - WALL, 2 * HALF]
        check(len(crossings) == 4 and all(abs(c - w) <= 1e-3 for c, w in zip(crossings, wanted)),
              f"a hole's axis crosses the tube at {crossings}, not {wanted}")
        check(abs(hole["depth"] - WALL) <= 1e-3, f"a hole {hole['depth']} deep, not the wall's {WALL}")
        found.append(far)
    found.sort()
    check(len(found) == 2 and all(abs(f - w) <= TOLERANCE for f, w in zip(found, HOLES)),
          f"the holes {found} from End B, not {HOLES}")
    copies = [c["offset"] for c in answer["copies"]]
    check(copies == COPIES, f"the copies {copies} from End B, not {COPIES}")
    print(f"ok   the preview: on {answer['side']}, holes {found} from End B, copies at {copies}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = {c["uid"]: c["build"]["mount"] for c in load(design)["components"]
              if c.get("build", {}).get("role") == "mounted"}

    preview = {"query": "build_mount_preview", "component": "C16", "at": AT, "hole": HOLE,
               "hardware": HARDWARE, "repeat": REPEAT}
    bores = 18 * math.pi * (BORE / 2) ** 2 * WALL
    script = [
        {"expect": {"body": "F20.b0", "keep": "tube"}},
        {"cmd": "build_mount", "component": "C16", "copy": True, "at": AT, "hole": HOLE},
        {"cmd": "build_mount_edit", "component": NEXT, "hardware": HARDWARE, "repeat": REPEAT},
        {"expect": {"body": "F20.b0", "volume_kept": "tube", "added": -bores, "tolerance": 1e-5}},
    ]
    # The preview is the same on the tube mounted already: its copy's holes
    # are planned on the tube as it was before the previewed component's own.
    _, (previewed, listed) = run(options.cli, work, "mount", design, script,
                                 query=[preview, {"query": "build_mounts"}])
    check_preview(previewed)

    mounts = {m["component"]: m for m in listed["mounts"]}
    made = [m for uid, m in mounts.items() if uid not in stored]
    check(all(m["mount"]["at"]["occurrence"] == "O10" and m["mount"]["at"]["from"] == "b"
              and m["mount"]["side"] == "face_yp" and not m["out_of_date"] for m in made),
          f"the mounts made are not all on the side picked: {str(made)[:600]}")
    lead = mounts[NEXT]["mount"]
    check(lead["at"]["offset"] == "50 mm" and lead["repeat"]["count"] == 9, f"the first mount: {lead}")
    offsets = sorted(m["mount"]["at"]["offset"] for m in made if m["component"] != NEXT)
    check(offsets == COPIES, f"the copies mounted {offsets} from End B, not {COPIES}")
    print(f"ok   mounted: {len(made)} on the tube, the copies at {offsets}")

    check(len(stored) == 39, f"the design has {len(stored)} mounts, not 39")
    for uid, mount in stored.items():
        check(same(mounts[uid]["mount"], mount) and not mounts[uid]["out_of_date"],
              f"the stored mount of {uid} is not as it was: {mounts[uid]['mount']}, stored {mount}")
    print("ok   the 39 mounts of the design are as stored")
    return 0


if __name__ == "__main__":
    sys.exit(main())

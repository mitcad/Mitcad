# SPDX-License-Identifier: MIT
"""Mirror of Components on the reporter's design of MitCad Cloud report
#1970 (mitcad#5135; never committed), with the real kernel.

The design lies in `cloud-1970/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 64c60b2b, SHA-256 64c60b2bc56fc1ea...), the
design in it by its own content id (c2d7b590), copied into the work folder.
Its features: Sketch1 (F1, two texts on XY in the component Parent),
Extrude1 and Extrude2 (F2, F3, 5 mm, New component: the components
BodyMirror and ComponentMirror, both placed at the parent's origin, their
letters about 13 mm along X and 14..19 mm along Y from it), Mirror1 (F4,
Mirror of Bodies in BodyMirror about YZ) and Mirror2 (F5, Mirror of
Components of the occurrence O1/O3 about YZ, its copy the occurrence O1/O4).

The checks, each by mitcad-cli run on the design (the bodies' boxes from
the `instances` query with `properties`, all bodies of an occurrence
together):

- opened as saved (a design of an earlier version): Mirror2 builds and its
  copy keeps the place it had, turned about the component's origin plane:
  its box is the source's with x and y negated (the reported "diagonal"
  copy);
- Mirror2 edited with the same definition: its copy fills the box of the
  mirror image of the source's letters, x negated, the same y (14..19) and
  z (0..5), within 0.01 mm; Mirror1's bodies are as before;
- saved after the edit and opened again: the copy stays there.

Skipped when the folder or the design is not there.

  python3 component-mirror-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1970"
ARCHIVE = "64c60b2b"  # the report's archive
DESIGN = "c2d7b590"  # the design in it
SKIP = "component mirror reported: skipped"

MIRROR = "F5"  # Mirror2
SOURCE = ["O1", "O3"]  # Parent / ComponentMirror
COPY = ["O1", "O4"]  # its copy, placed by Mirror2
BODY_MIRROR = ["O1", "O2"]  # Parent / BodyMirror, with Mirror1's bodies
DEFINITION = {"type": "mirror", "objects": {"type": "components", "occurrences": ["O1/O3"]},
              "plane": "yz"}
TOLERANCE = 0.01  # mm, the import's geometric tolerance

INSTANCES = {"query": "instances", "properties": True, "hidden": True}
FEATURE = {"query": "feature", "uid": MIRROR}


def box(instances, path, case):
    """The box around the bodies the occurrence at `path` shows."""
    found = [i for i in instances if i.get("path") == path]
    check(found, f"{case}: no bodies at {'/'.join(path)}")
    lows = []
    highs = []
    for i in found:
        bbox = i.get("bbox")
        check(bbox, f"{case}: {i.get('name')} at {'/'.join(path)} has no box")
        lows.append(bbox["min"])
        highs.append(bbox["max"])
    return ([min(p[k] for p in lows) for k in range(3)],
            [max(p[k] for p in highs) for k in range(3)])


def same_box(found, wanted, case, what):
    check(all(abs(found[s][k] - wanted[s][k]) <= TOLERANCE for s in range(2) for k in range(3)),
          f"{case}: {what} is {found}, not {wanted}")


def negated(b, axes):
    """`b` with its coordinates on `axes` negated."""
    low = [(-b[1][k] if k in axes else b[0][k]) for k in range(3)]
    high = [(-b[0][k] if k in axes else b[1][k]) for k in range(3)]
    return (low, high)


def state(cli, work, case, design, steps, save=None):
    """The instances and Mirror2's status after `steps`."""
    _, (instances, feature) = run(cli, work, case, design, steps, query=[INSTANCES, FEATURE], save=save)
    check(isinstance(instances, list), f"{case}: the instances query answered {str(instances)[:400]}")
    check(isinstance(feature, dict) and feature.get("status") == "ok",
          f"{case}: Mirror2 does not build: {str(feature)[:400]}")
    return instances


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    kinds = {f.get("uid"): (f.get("name"), f.get("type")) for f in stored.get("features", [])}
    check(kinds.get(MIRROR) == ("Mirror2", "mirror") and kinds.get("F4") == ("Mirror1", "mirror"),
          f"the design's features are {kinds}")
    mirror = next(f for f in stored["features"] if f.get("uid") == MIRROR)
    check("about_centre" not in mirror, f"the design's Mirror2 is not of an earlier version: {mirror}")

    opened = state(options.cli, work, "opened", design, [])
    source = box(opened, SOURCE, "opened")
    check(13.0 < source[0][1] and source[1][1] < 20.0 and abs(source[0][2]) <= TOLERANCE
          and abs(source[1][2] - 5.0) <= TOLERANCE,
          f"the source's letters are not at y 14..19, z 0..5: {source}")
    same_box(box(opened, COPY, "opened"), negated(source, (0, 1)), "opened",
             "the copy of a design saved before (as it was)")
    print(f"ok   opened as saved: the copy keeps its place {box(opened, COPY, 'opened')}")

    saved = os.path.join(work, "edited.mitcad")
    edit = [{"cmd": "edit_feature", "uid": MIRROR, "def": DEFINITION}]
    edited = state(options.cli, work, "edited", design, edit, save=saved)
    same_box(box(edited, SOURCE, "edited"), source, "edited", "the source")
    image = negated(source, (0,))
    same_box(box(edited, COPY, "edited"), image, "edited", "the copy")
    same_box(box(edited, BODY_MIRROR, "edited"), box(opened, BODY_MIRROR, "opened"), "edited",
             "BodyMirror with Mirror1's bodies")
    print(f"ok   edited: the copy fills the mirror image's box {image}")

    check("about_centre" in next(f for f in load(saved)["features"] if f.get("uid") == MIRROR),
          "the edited Mirror2 is saved without the current rule")
    reopened = state(options.cli, work, "reopened", saved, [])
    same_box(box(reopened, COPY, "reopened"), image, "reopened", "the copy")
    print("ok   saved and opened again: the copy stays at the mirror image")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""Mirror of Components in the component's own plane of symmetry on the
reporter's design of MitCad Cloud report #2092 (mitcad#5446; never
committed), with the real kernel.

The design lies in `cloud-2092/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 08612cc1, SHA-256 08612cc1db6439db...), the
design in it by its own content id (f0faf0ea), copied into the work folder.
In its component Parent (O1, at the origin) lettering on XY is extruded
5 mm with New component into six components. Mirror1, Mirror2 and Mirror3
(F11..F13) are Mirror of Bodies of three of them about their XY, YZ and XZ
planes; Mirror4, Mirror5 and Mirror6 (F14..F16) Mirror of Components of the
other three (O1/O3, O1/O6, O1/O7) about Parent's XY, YZ and XZ, saved with
`about_centre: true` by 0.91.0, their copies O1/O10, O1/O11 and O1/O13.

The lettering is symmetric about its own Z mid-plane only, so each copy is
the exact mirror image of its source when reflected in that plane, as the
bodies of Mirror of Bodies are of theirs. The checks, on the design opened
as saved (the rule applies to the mirrors saved with `about_centre: true`),
from the `properties` query (every placed body with a density, so that each
has its centre of mass and inertia):

- the reference: each body of Mirror1..3 is the mirror image of one body of
  its component (centre of mass and box within 0.01 mm, inertia within
  1e-3 of its largest entry), the same comparison as below;
- each body of each copy of Mirror4..6 is the mirror image of the same body
  of the source in the mirror's plane, by the same comparison: a copy
  turned half a turn (the reported "180 degree rotation") moves the letters'
  centres by millimetres;
- the copy's bodies together fill the mirror image of the source's box
  (mitcad#5135).

Skipped when the folder or the design is not there.

  python3 component-mirror-symmetric-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2092"
ARCHIVE = "08612cc1"  # the report's archive
DESIGN = "f0faf0ea"  # the design in it
SKIP = "component mirror symmetric reported: skipped"

TOLERANCE = 0.01  # mm, the import's geometric tolerance
INERTIA = 1e-3  # of the largest entry of the inertia

XY = (0.0, 0.0, 1.0)
YZ = (1.0, 0.0, 0.0)
XZ = (0.0, 1.0, 0.0)
# Mirror of Bodies: (name, uid, the plane's normal, its component's path).
BODY_MIRRORS = [("Mirror1", "F11", XY, "O1/O2"), ("Mirror2", "F12", YZ, "O1/O8"),
                ("Mirror3", "F13", XZ, "O1/O9")]
# Mirror of Components: (name, uid, normal, the source's path, the copy's).
COMPONENT_MIRRORS = [("Mirror4", "F14", XY, "O1/O3", "O1/O10"),
                     ("Mirror5", "F15", YZ, "O1/O6", "O1/O11"),
                     ("Mirror6", "F16", XZ, "O1/O7", "O1/O13")]
PLANES = {XY: "xy", YZ: "yz", XZ: "xz"}

PROPERTIES = {"query": "properties", "density": 1.0}


def path_of(entry):
    """An entry's occurrence path as text (`O1/O3`), empty for the root's."""
    path = entry.get("path") or ""
    return "/".join(path) if isinstance(path, list) else path


def reflected_point(p, n):
    d = sum(p[k] * n[k] for k in range(3))
    return [p[k] - 2.0 * d * n[k] for k in range(3)]


def reflected_box(bbox, n):
    """The box of the mirror image in the origin's plane of normal `n`
    (one of the axes)."""
    axis = n.index(1.0)
    low = [(-bbox["max"][k] if k == axis else bbox["min"][k]) for k in range(3)]
    high = [(-bbox["min"][k] if k == axis else bbox["max"][k]) for k in range(3)]
    return low, high


def reflected_inertia(inertia, n):
    """M I M with M the reflection in the plane of normal `n`."""
    m = [[(1.0 if r == c else 0.0) - 2.0 * n[r] * n[c] for c in range(3)] for r in range(3)]
    mi = [[sum(m[r][k] * inertia[k][c] for k in range(3)) for c in range(3)] for r in range(3)]
    return [[sum(mi[r][k] * m[k][c] for k in range(3)) for c in range(3)] for r in range(3)]


def near(a, b, tolerance):
    return all(abs(a[k] - b[k]) <= tolerance for k in range(len(a)))


def image_mismatch(source, image, n):
    """Why `image` is not the mirror image of `source` in the plane of
    normal `n` through the origin, or None when it is."""
    for entry in (source, image):
        for key in ("center_of_mass", "inertia", "bbox"):
            if entry.get(key) is None:
                return f"{entry.get('uid')} at {path_of(entry)} has no {key}"
    centre = reflected_point(source["center_of_mass"], n)
    if not near(image["center_of_mass"], centre, TOLERANCE):
        return f"its centre of mass is {image['center_of_mass']}, not {centre}"
    low, high = reflected_box(source["bbox"], n)
    if not (near(image["bbox"]["min"], low, TOLERANCE) and near(image["bbox"]["max"], high, TOLERANCE)):
        return f"its box is {image['bbox']['min']}..{image['bbox']['max']}, not {low}..{high}"
    inertia = reflected_inertia(source["inertia"], n)
    scale = max(abs(v) for row in inertia for v in row) or 1.0
    if not all(near(image["inertia"][r], inertia[r], INERTIA * scale) for r in range(3)):
        return f"its inertia is {image['inertia']}, not {inertia}"
    return None


def union_box(entries):
    return ([min(e["bbox"]["min"][k] for e in entries) for k in range(3)],
            [max(e["bbox"]["max"][k] for e in entries) for k in range(3)])


def print_symmetry(cli, work, design, name, originals):
    """On a failure: the Symmetry Check of the source's bodies about the
    planes through the centre of their box at right angles to X, Y and Z
    (each body against its own faces), so that the log shows which plane
    the kernel finds the contents symmetric about, or why it cannot tell."""
    low, high = union_box(originals.values())
    centre = [(low[k] + high[k]) / 2.0 for k in range(3)]
    print(f"     {name}: the source's box {low}..{high}, its centre {centre}")
    queries = [{"query": "symmetry_check", "bodies": sorted(originals), "mode": "reference",
                "references": [{"origin": centre, "normal": list(normal)}], "tolerance": TOLERANCE,
                "triangles": False} for normal in (YZ, XZ, XY)]
    _, answers = run(cli, work, f"symmetry-{name}", design, [], query=queries)
    for axis, answer in zip("XYZ", answers):
        if not isinstance(answer, dict) or "error" in answer or "bodies" not in answer:
            print(f"     {name}: about its own {axis} plane: {str(answer)[:600]}")
            continue
        classes = {}
        for body in answer["bodies"]:
            for face in body.get("faces", []):
                classes[face.get("class")] = classes.get(face.get("class"), 0) + 1
        print(f"     {name}: about its own {axis} plane: symmetric {answer.get('symmetric')}, "
              f"faces by class {classes}")


def check_design(stored):
    features = {f.get("uid"): f for f in stored.get("features", [])}
    for name, uid, n, _ in BODY_MIRRORS:
        f = features.get(uid, {})
        check(f.get("name") == name and f.get("type") == "mirror"
              and f.get("objects", {}).get("type") == "bodies" and f.get("plane") == PLANES[n],
              f"the design's {uid} is not {name}, a Mirror of Bodies about {PLANES[n]}: {str(f)[:300]}")
    for name, uid, n, source, copy in COMPONENT_MIRRORS:
        f = features.get(uid, {})
        check(f.get("name") == name and f.get("type") == "mirror"
              and f.get("objects") == {"type": "components", "occurrences": [source]}
              and f.get("plane") == PLANES[n] and f.get("about_centre") is True,
              f"the design's {uid} is not {name}, a Mirror of Components of {source} about "
              f"{PLANES[n]} saved with about_centre: {str(f)[:300]}")
        made = [o for o in stored.get("occurrences", [])
                if (o.get("pattern") or {}).get("feature") == uid]
        check(len(made) == 1 and f"O1/{made[0].get('uid')}" == copy,
              f"{name}'s copy is not {copy}: {made}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    check_design(load(design))

    mirrors = [uid for _, uid, _, _ in BODY_MIRRORS] + [uid for _, uid, _, _, _ in COMPONENT_MIRRORS]
    queries = [PROPERTIES] + [{"query": "feature", "uid": uid} for uid in mirrors]
    _, answers = run(options.cli, work, "opened", design, [], query=queries)
    properties, statuses = answers[0], answers[1:]
    for uid, feature in zip(mirrors, statuses):
        check(isinstance(feature, dict) and feature.get("status") == "ok",
              f"{uid} does not build: {str(feature)[:400]}")
    check(isinstance(properties, dict) and isinstance(properties.get("bodies"), list),
          f"the properties query answered {str(properties)[:400]}")
    entries = properties["bodies"]

    # The reference: Mirror of Bodies' bodies are the mirror images of
    # bodies of their components.
    for name, uid, n, path in BODY_MIRRORS:
        here = [e for e in entries if path_of(e) == path]
        images = [e for e in here if str(e.get("uid", "")).startswith(f"{uid}.")]
        sources = [e for e in here if not str(e.get("uid", "")).startswith(f"{uid}.")]
        check(images and sources, f"{name}: no bodies or no images at {path}")
        for image in images:
            whys = [image_mismatch(s, image, n) for s in sources]
            check(None in whys, f"{name}: its body {image.get('uid')} is the mirror image of no body "
                                f"of {path} ({whys[0]})")
        print(f"ok   {name} (Mirror of Bodies, {PLANES[n]}): {len(images)} bodies, each the mirror "
              f"image of one of {path}")

    # Mirror of Components: each copy's bodies the mirror images of the
    # source's, by the same comparison.
    for name, _, n, source, copy in COMPONENT_MIRRORS:
        originals = {e.get("uid"): e for e in entries if path_of(e) == source}
        copies = {e.get("uid"): e for e in entries if path_of(e) == copy}
        check(originals, f"{name}: no bodies at {source}")
        check(set(copies) == set(originals),
              f"{name}: the copy {copy} shows {sorted(copies)}, the source {sorted(originals)}")
        for body, original in sorted(originals.items()):
            why = image_mismatch(original, copies[body], n)
            if why is not None:
                print_symmetry(options.cli, work, design, name, originals)
            check(why is None, f"{name} ({PLANES[n]}): the copy's {body} is not the mirror image of "
                               f"the source's: {why}")
        low, high = reflected_box({"min": union_box(originals.values())[0],
                                   "max": union_box(originals.values())[1]}, n)
        found = union_box(copies.values())
        check(near(found[0], low, TOLERANCE) and near(found[1], high, TOLERANCE),
              f"{name}: the copy fills {found}, not the mirror image's box {low}..{high}")
        print(f"ok   {name} (Mirror of Components, {PLANES[n]}): the copy's {len(copies)} bodies are "
              f"the mirror images of the source's")
    return 0


if __name__ == "__main__":
    sys.exit(main())

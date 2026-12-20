# SPDX-License-Identifier: MIT
"""Mirror of Components of a component symmetric about none of its own
planes on the reporter's design of GitHub mitcad/Mitcad#1760 (mitcad#5521;
never committed), with the real kernel.

The design lies in `github-1760/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 6424fb54, SHA-256 6424fb541edd9cc0...), the
design in it by its own content id (e40ad385), copied into the work folder.
Its component C1 (placed by O1 at the root's origin) has one body, F2.b0: a
plate extruded from a sketch on XZ (F2), a slot cut through it (F5) and its
outer edges rounded on one side only (F3, the radius the parameter d6,
4 mm), so that it is symmetric about none of its own planes. Mirror1 (F7)
mirrors O1 about the root's YZ plane, saved by 0.91.0 without
`mirror_images`; its copy is the occurrence O3 of C1.

The checks, from the `properties` query (every placed body with a density,
so that each has its centre of mass and inertia):

- opened as saved (a design of an earlier version): Mirror1 builds and its
  copy is still the occurrence of C1, turned (the reported "rotation, not a
  mirror"; the reference below says by how much it misses the image);
- Mirror1 edited with the same definition, and a Mirror of Bodies of F2.b0
  about C1's YZ plane added as the reference (O1 is at the origin, so it is
  the image in the root's YZ too): the copy O3 is an occurrence of a new
  component "<C1's name> Mirrored" holding a `derive` of C1's bodies in
  C1's own coordinates, a `mirror` of the copies about an origin plane and
  a `remove_body` of the copies; its one body is the mirror image of F2.b0
  in YZ (centre of mass and box within 0.01 mm, inertia within 1e-3 of its
  largest entry), as the reference's body is;
- the fillet's radius changed to 3 mm (d6): the image follows (its centre
  of mass and inertia change, and it is still the mirror image);
- saved after the edit and opened again: the same.

Skipped when the folder or the design is not there.

  python3 component-mirror-asymmetric-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "github-1760"
ARCHIVE = "6424fb54"  # the report's archive
DESIGN = "e40ad385"  # the design in it
SKIP = "component mirror asymmetric reported: skipped"

TOLERANCE = 0.01  # mm, the import's geometric tolerance
INERTIA = 1e-3  # of the largest entry of the inertia

MIRROR = "F7"  # Mirror1
FILLET = "F3"
BODY = "F2.b0"
SOURCE = "O1"
COPY = "O3"
YZ = (1.0, 0.0, 0.0)
DEFINITION = {"type": "mirror", "objects": {"type": "components", "occurrences": [SOURCE]},
              "plane": "yz"}
REFERENCE = {"cmd": "add_feature", "component": "C1",
             "def": {"type": "mirror", "objects": {"type": "bodies", "bodies": [BODY]},
                     "plane": "yz"}}
FILLET_EDITED = {"cmd": "set_parameter", "name": "d6", "expression": "3 mm"}

PROPERTIES = {"query": "properties", "density": 1.0}
FEATURE = {"query": "feature", "uid": MIRROR}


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


def complete(entry):
    for key in ("center_of_mass", "inertia", "bbox"):
        if entry.get(key) is None:
            return f"{entry.get('uid')} at {path_of(entry)} has no {key}"
    return None


def mismatch(found, centre, low, high, inertia):
    """Why `found` does not have these properties, or None when it has."""
    missing = complete(found)
    if missing:
        return missing
    if not near(found["center_of_mass"], centre, TOLERANCE):
        return f"its centre of mass is {found['center_of_mass']}, not {centre}"
    if not (near(found["bbox"]["min"], low, TOLERANCE) and near(found["bbox"]["max"], high, TOLERANCE)):
        return f"its box is {found['bbox']['min']}..{found['bbox']['max']}, not {low}..{high}"
    scale = max(abs(v) for row in inertia for v in row) or 1.0
    if not all(near(found["inertia"][r], inertia[r], INERTIA * scale) for r in range(3)):
        return f"its inertia is {found['inertia']}, not {inertia}"
    return None


def image_mismatch(source, image, n):
    """Why `image` is not the mirror image of `source` in the plane of
    normal `n` through the origin, or None when it is."""
    missing = complete(source)
    if missing:
        return missing
    low, high = reflected_box(source["bbox"], n)
    return mismatch(image, reflected_point(source["center_of_mass"], n), low, high,
                    reflected_inertia(source["inertia"], n))


def same_body(found, wanted):
    """Why `found` is not where `wanted` is, or None."""
    missing = complete(wanted)
    if missing:
        return missing
    return mismatch(found, wanted["center_of_mass"], wanted["bbox"]["min"], wanted["bbox"]["max"],
                    wanted["inertia"])


def bodies(cli, work, case, design, steps, save=None):
    """The placed bodies after `steps` (Mirror1 must build)."""
    _, (properties, feature) = run(cli, work, case, design, steps, query=[PROPERTIES, FEATURE],
                                   save=save)
    check(isinstance(feature, dict) and feature.get("status") == "ok",
          f"{case}: Mirror1 does not build: {str(feature)[:400]}")
    check(isinstance(properties, dict) and isinstance(properties.get("bodies"), list),
          f"{case}: the properties query answered {str(properties)[:400]}")
    return properties["bodies"]


def at(entries, path, case):
    found = [e for e in entries if path_of(e) == path]
    check(found, f"{case}: no bodies at {path}")
    return found


def check_saved_edit(saved, case):
    """The edited design's Mirror1 lists its mirrored component, which O3
    places and which holds the three features; returns its uid."""
    stored = load(saved)
    mirror = next(f for f in stored["features"] if f.get("uid") == MIRROR)
    check(mirror.get("mirror_images") is True, f"{case}: Mirror1 is saved without mirror_images: {mirror}")
    made = mirror.get("mirrored") or []
    check(len(made) == 1 and made[0].get("source") == SOURCE,
          f"{case}: Mirror1 lists no mirrored component of {SOURCE}: {mirror}")
    component = made[0].get("component")
    names = {c.get("uid"): c.get("name") for c in stored.get("components", [])}
    check(names.get(component) == f"{names.get('C1')} Mirrored",
          f"{case}: the mirrored component is named {names.get(component)!r}")
    copy = next(o for o in stored.get("occurrences", []) if o.get("uid") == COPY)
    check(copy.get("component") == component and (copy.get("pattern") or {}).get("feature") == MIRROR,
          f"{case}: the copy {COPY} is not Mirror1's occurrence of {component}: {copy}")
    types = [f.get("type") for f in stored["features"] if f.get("component") == component]
    check(types == ["derive", "mirror", "remove_body"],
          f"{case}: the mirrored component's features are {types}")
    derive = next(f for f in stored["features"] if f.get("component") == component)
    check(derive.get("from_component") == "C1" and derive.get("bodies") == [BODY],
          f"{case}: the derive does not copy {BODY} of C1: {derive}")
    return component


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
    mirror = next((f for f in stored.get("features", []) if f.get("uid") == MIRROR), {})
    check(mirror.get("type") == "mirror" and mirror.get("objects") == DEFINITION["objects"]
          and mirror.get("plane") == "yz" and "mirror_images" not in mirror,
          f"the design's {MIRROR} is not a Mirror of Components of {SOURCE} about YZ of an earlier "
          f"version: {str(mirror)[:300]}")
    copy = next((o for o in stored.get("occurrences", []) if o.get("uid") == COPY), {})
    check(copy.get("component") == "C1", f"the design's {COPY} is not a copy of C1: {copy}")

    # As saved: the copy of C1, turned.
    opened = bodies(options.cli, work, "opened", design, [])
    original = next((e for e in at(opened, SOURCE, "opened") if e.get("uid") == BODY), None)
    check(original is not None, f"opened: {BODY} is not at {SOURCE}")
    turned = [e for e in at(opened, COPY, "opened") if e.get("uid") == BODY]
    check(len(turned) == 1, f"opened: the copy {COPY} does not show {BODY} of C1")
    print(f"ok   opened as saved: the copy is C1 turned ({image_mismatch(original, turned[0], YZ)})")

    # Edited: the mirrored component, and the reference Mirror of Bodies.
    saved = os.path.join(work, "edited.mitcad")
    edit = [{"cmd": "edit_feature", "uid": MIRROR, "def": DEFINITION}]
    edited = bodies(options.cli, work, "edited", design, edit + [REFERENCE], save=saved)
    component = check_saved_edit(saved, "edited")
    here = at(edited, SOURCE, "edited")
    original = next(e for e in here if e.get("uid") == BODY)
    reference = [e for e in here if e.get("uid") != BODY]
    check(len(reference) == 1, f"edited: the reference Mirror of Bodies made {len(reference)} bodies")
    why = image_mismatch(original, reference[0], YZ)
    check(why is None, f"edited: the reference is not the mirror image of {BODY}: {why}")
    images = at(edited, COPY, "edited")
    check(len(images) == 1, f"edited: the copy {COPY} shows {len(images)} bodies")
    image = images[0]
    why = image_mismatch(original, image, YZ)
    check(why is None, f"edited: the copy's body is not the mirror image of {BODY}: {why}")
    why = same_body(image, reference[0])
    check(why is None, f"edited: the copy's body is not the reference's: {why}")
    print(f"ok   edited: {COPY} is an occurrence of {component}, whose body is the mirror image of "
          f"{BODY}, as Mirror of Bodies makes it")

    # The fillet changed: the image follows.
    changed = bodies(options.cli, work, "fillet", design, edit + [FILLET_EDITED])
    original_changed = next(e for e in at(changed, SOURCE, "fillet") if e.get("uid") == BODY)
    image_changed = at(changed, COPY, "fillet")
    check(len(image_changed) == 1, f"fillet: the copy {COPY} shows {len(image_changed)} bodies")
    why = image_mismatch(original_changed, image_changed[0], YZ)
    check(why is None, f"fillet: the copy's body is not the mirror image of {BODY}: {why}")
    check(same_body(image_changed[0], image) is not None,
          f"fillet: the image did not change with {FILLET}'s radius")
    print(f"ok   {FILLET}'s radius 3 mm: the image follows and stays the mirror image")

    # Saved and opened again.
    reopened = bodies(options.cli, work, "reopened", saved, [])
    again = at(reopened, COPY, "reopened")
    check(len(again) == 1 and same_body(again[0], image) is None,
          f"reopened: the copy is not where it was: {again}")
    print("ok   saved and opened again: the same mirrored component")
    return 0


if __name__ == "__main__":
    sys.exit(main())

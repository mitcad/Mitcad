# SPDX-License-Identifier: MIT
"""The materials of the parts library's BUILD parts (mitcad#3660), read
from tools/libraries/make-profile-library.py (part_build) and its group
files (tools/libraries/profiles) without mitcad-cli: the build block each
part's manifest entry gets.

Every slot profile is of aluminium: its block's `material` is the density
2700 kg/m3 alone, which MitCad reads as the built-in Aluminum, so that a
placed profile is no longer left to the default Steel. Every part whose
name says aluminium (the connector and mounting plates, the base plates,
the brackets, the hexagon bars, the shaft collars, the aluminium plate
panel) is too, and a part sold in aluminium and steel (a `Material` row of
each) is of each row's metal: Aluminium 2700, Steel 7850. A part whose
name says steel never is aluminium; the steel tubes stay at their steel's
density and the timber members keep their species.

mitcad#3675: the laser-cut plates of a plain LP number are of the metal the
supplier's pages give (AlMg3: aluminium), the plates that had no build
block have one with the material (the trapezoidal nut plate, the VESA
adaptors, the lab plate, the NEMA 23 plate), a lead screw nut in an
aluminium housing is of its housing's aluminium, the stainless tube is of
the built-in Stainless Steel's 8000 kg/m3, and a part left without a
material says why (`no_material`).

mitcad#3734: with `--library`, the generated parts library (a clone of the
parts repository after make-parts-library.py) is checked too: every part
of the group files is in its manifest, and its manifest entry's build
block has the material part_build gives it (the part's and each row's),
or none when the part says why it has none.

    python3 profile-materials-test.py --libraries <tools/libraries> [--library <generated library>]
"""

import argparse
import importlib.util
import json
import os
import re
import sys

FAILURES = []
ALUMINIUM = 2700
STEEL = 7850
# The built-in Stainless Steel's density (mitcad#3675).
STAINLESS = 8000


def check(condition, text):
    if not condition:
        FAILURES.append(text)


def load(libraries):
    path = os.path.join(libraries, "make-profile-library.py")
    spec = importlib.util.spec_from_file_location("make_profile_library", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def row_material(build, row):
    """The material a row of the part reads: its own block's fields over
    the part's (as BuildMeta::read_row merges them; a timber row names
    only its species and density)."""
    own = ((build.get("rows") or {}).get(row) or {}).get("material")
    base = build.get("material")
    if not isinstance(own, dict):
        return base
    return dict(base, **own) if isinstance(base, dict) else own


def density(material):
    return material.get("density") if isinstance(material, dict) else None


def says(entry, word):
    text = " ".join(str(entry.get(key) or "") for key in ("name", "designation"))
    return re.search(word, text, re.IGNORECASE) is not None


def check_library(library, entries, builds, left):
    """The generated library's manifest against the group files (mitcad#3734):
    each part's build material (and each row's) as part_build gives it, none
    for a part that says why it has none."""
    with open(os.path.join(library, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    made = {c.get("id"): c for c in manifest.get("components") or [] if isinstance(c, dict)}
    version = manifest.get("library_version") or manifest.get("version")
    carried = rows = 0
    for entry in entries:
        pid = entry.get("id")
        if pid not in builds and pid not in left:
            continue
        component = made.get(pid)
        check(component is not None, f"{pid}: not in the generated library")
        if component is None:
            continue
        got = component.get("build") or {}
        if pid in left:
            check(not isinstance(got.get("material"), dict),
                  f"{pid}: says why it has no material, and the library gives it {got.get('material')}")
            continue
        wanted = builds[pid][1]
        if isinstance(wanted.get("material"), dict):
            carried += 1
            check(got.get("material") == wanted["material"],
                  f"{pid}: the library's material is {got.get('material')}, not {wanted['material']}")
        for row, block in (wanted.get("rows") or {}).items():
            if isinstance(block, dict) and isinstance(block.get("material"), dict):
                rows += 1
                own = ((got.get("rows") or {}).get(row) or {}).get("material")
                check(own == block["material"],
                      f"{pid} {row}: the library's row material is {own}, not {block['material']}")
    print(f"generated library {version}: {carried} parts and {rows} rows carry their material, "
          f"{len(left)} parts say why they have none")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--library", help="a generated parts library (its folder with mitcad-library.json)")
    args = parser.parse_args()
    libraries = os.path.abspath(args.libraries)
    sys.path.insert(0, libraries)
    g = load(libraries)
    entries, _, _ = g.read_groups(os.path.join(libraries, "profiles"), set())
    builds = {e["id"]: (e, g.part_build(e)) for e in entries if isinstance(e.get("build"), dict)}

    # The slot profiles: aluminium, a density alone (no product or species
    # that would make a design material of their own).
    slot_profiles = [i for i, (_, b) in builds.items() if b.get("role") == "profile" and b.get("system")]
    check(len(slot_profiles) >= 80, f"only {len(slot_profiles)} slot profiles in the group files")
    for pid in slot_profiles:
        material = builds[pid][1].get("material")
        check(material == {"density": ALUMINIUM},
              f"{pid}: a slot profile's material is {material}, not aluminium's density alone")

    # Every profile has a material with a density.
    for pid, (_, build) in builds.items():
        if build.get("role") == "profile":
            check(density(build.get("material")) is not None, f"{pid}: a profile without a material density")

    # The steel tubes keep their steel; the timber members their species.
    tubes = [i for i, (e, _) in builds.items() if e.get("category") == "steel-tubes"]
    check(len(tubes) >= 10, f"only {len(tubes)} steel tubes")
    for pid in tubes:
        d = density(builds[pid][1].get("material"))
        check(d in (STEEL, STAINLESS), f"{pid}: a steel tube's density is {d}")
    check(density(builds.get("shs-en10219", ({}, {}))[1].get("material")) == STEEL, "shs-en10219: not steel")
    # The stainless tube is the built-in Stainless Steel (mitcad#3675); its
    # rows' mass per metre stays at the standard's 7970 kg/m3.
    stainless = builds.get("stainless-tube-iso1127", ({}, {}))
    check(stainless[1].get("material") == {"density": STAINLESS},
          f"stainless-tube-iso1127: its material is {stainless[1].get('material')}, not Stainless Steel's density")
    check(g.density_of(stainless[0]) == 7970, "stainless-tube-iso1127: its mass per metre is not the standard's")
    timber = [i for i, (_, b) in builds.items() if b.get("kind") == "timber"]
    check(len(timber) >= 5, f"only {len(timber)} timber members")
    for pid in timber:
        material = builds[pid][1].get("material") or {}
        check(bool(material.get("species")) and density(material) != ALUMINIUM,
              f"{pid}: a timber member's material is {material}")

    # The parts the ticket names: a plate, a base plate, a bracket, a bar,
    # a collar and the aluminium plate panel are aluminium.
    for pid in ("plate18x40-20", "plate-square58-30", "lplate88-30", "bracket20-alu", "bracket40-i8-alu",
                "joint-plate30x60-v1", "plate-x-axle-rear-t6", "monitor-mount-universal-vesa75-400",
                "base-plate-castor-60-s8", "transport-plate-30x60-b8-m8", "panel-alu-4", "bar-hex-sw19",
                "hex-bar-sw19-m8", "collar-flat-8-d25", "slewing-plate-60-aluminium", "tube-d20-core"):
        check(pid in builds, f"{pid}: not in the group files")
        if pid in builds:
            material = builds[pid][1].get("material")
            check(density(material) == ALUMINIUM, f"{pid}: its material is {material}, not aluminium")

    # A part whose name says aluminium is (a lead screw nut in an aluminium
    # housing too: the housing is its main body, mitcad#3675); a part whose
    # name says steel is not.
    named = 0
    for pid, (entry, build) in builds.items():
        if says(entry, r"alumin"):
            named += 1
            check(density(build.get("material")) == ALUMINIUM,
                  f"{pid}: its name says aluminium, its material is {build.get('material')}")
        if says(entry, r"\bsteel\b") and not says(entry, r"alumin"):
            check(density(build.get("material")) != ALUMINIUM, f"{pid}: its name says steel, its material aluminium")
    check(named >= 15, f"only {named} parts whose name says aluminium")

    # A part sold in both metals: each `Material` row is of its own.
    both = 0
    for pid, (entry, build) in builds.items():
        for row in entry.get("rows") or []:
            metal = ((row.get("select") or {}).get("Material") or "").lower()
            if not metal:
                continue
            both += 1
            wanted = {"aluminium": ALUMINIUM, "steel": STEEL}.get(metal)
            got = density(row_material(build, row["name"]))
            check(got == wanted, f"{pid} {row['name']}: the row's density is {got}, not {wanted}")
        default = entry.get("default") or (entry["rows"][0].get("name") if entry.get("rows") else None)
        if default and isinstance(build.get("rows"), dict) and default in build["rows"]:
            check(build.get("material") == row_material(build, default),
                  f"{pid}: the part's material is not its default row's")
    check(both >= 12, f"only {both} rows of a material")
    check(density(row_material(builds["plate28x58-30"][1], "Steel")) == STEEL, "plate28x58-30 Steel: not steel")
    check(density(builds["lplate78-20"][1].get("material")) == STEEL, "lplate78-20: its default row Steel is not")

    # mitcad#3675: the plates of a plain LP number whose data named no metal
    # are AlMg3 by the supplier's pages; the plates that had no build block
    # have one; the nuts in an aluminium housing are of the housing's metal.
    of_aluminium = (
        "lplate58-30", "tplate58-20", "plate30x90-30", "plate30x120-30", "plate34x74-40", "plate40x120-40",
        "plate40x160-40", "plate39x84-45", "plate-double38x78-20", "plate-double58x118-30", "lplate118-30",
        "lplate129-45", "lplate174-45", "tplate78-20", "tplate88-30", "tplate200x160-40", "tplate129-45",
        "tplate174-45", "tplate-rig120x200", "tplate-rig160x120", "tplate-rig160x160", "tplate-rig160x200",
        "xplate120x70-20", "xplate184x104-40",
        "trapezoidal-nut-plate-8x15", "vesa-adaptor-400-t5", "lab-plate-raster-20-30", "motor-plate-nema23-0-short",
        "nut-8x1-5-red-bronze-with-aluminium-housing", "nut-12x3-red-bronze-with-aluminium-housing",
        "nut-12x6p3-red-bronze-with-aluminium-housing", "nut-16x4-red-bronze-with-aluminium-housing",
        "nut-tr12x3-jsrm-with-aluminium-housing")
    # Steel by the supplier: the adjustable foot's plate (its SB number and
    # the only variant sold, 10 mm steel), the steering wheel plates and the
    # VESA adaptor's 3 mm steel twin.
    of_steel = ("plate-adjustable-foot-m12", "steering-bracket-ft-base", "steering-plate-universal",
                "vesa-adaptor-400-t3-steel")
    for pids, wanted in ((of_aluminium, ALUMINIUM), (of_steel, STEEL)):
        for pid in pids:
            check(pid in builds, f"{pid}: has no build block")
            if pid in builds:
                material = builds[pid][1].get("material")
                check(material == {"density": wanted}, f"{pid}: its material is {material}, not {wanted} kg/m3")
    # A part left without a material says why, and has none.
    left = {e["id"]: e for e in entries if e.get("no_material")}
    check(set(left) >= {"heating-bed-holder-200", "heating-bed-holder-300", "shifter-plate-127"},
          f"the parts that say why they have no material are {sorted(left)}")
    for pid, entry in left.items():
        check(not isinstance((entry.get("build") or {}).get("material"), dict),
              f"{pid}: says why it has no material, and has one")
    # Every laser-cut plate of a plain LP number (no SB steel twin's suffix)
    # whose data names no steel has its metal, or says why not.
    plain = 0
    for entry in entries:
        number = str(entry.get("part_number") or "")
        text = " ".join(str(entry.get(k) or "") for k in ("name", "designation", "supplier_url"))
        if not re.fullmatch(r"LP\d+B?", number) or re.search(r"steel", text, re.IGNORECASE):
            continue
        plain += 1
        build = builds.get(entry["id"], (entry, {}))[1]
        rows = [r for r in entry.get("rows") or [] if (r.get("select") or {}).get("Material")]
        has = density(build.get("material")) is not None or (
            rows and all(density(row_material(build, r["name"])) is not None for r in rows))
        check(has or entry["id"] in left, f"{entry['id']} ({number}): no material and no reason for none")
    check(plain >= 55, f"only {plain} plates of a plain LP number")

    print(f"profile materials: {len(slot_profiles)} slot profiles and {named} parts named aluminium of "
          f"aluminium, {both} rows of a material, {len(tubes)} steel tubes, {len(timber)} timber members")
    if args.library:
        check_library(os.path.abspath(args.library), entries, builds, left)
    if FAILURES:
        sys.exit("profile materials: FAILED:\n" + "\n".join(FAILURES))
    print("profile materials: ok")


if __name__ == "__main__":
    main()

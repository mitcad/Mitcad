# SPDX-License-Identifier: MIT
"""The physical materials of the pneumatic cylinder library (mitcad#6271),
on the library that pneumatic-cylinders-library-test.cmake built:

- every body of every design has a material of its own, the one typed here,
  with its density, a Young's modulus and a Poisson's ratio (a body with
  only a look, as all were before, fails); a yield and a tensile strength
  where SOURCES.md has a source for them, none on the unalloyed steel;
- the library's version is designs.json's, with a section in CHANGES.md;
- an ISO 15552 cylinder inserted into another design reports its Barrel's
  aluminum and its Rod's steel mass, worked out by hand from the
  dimensions;
- Update Link from the designs as they were (no materials, an aluminum
  look on the ISO 6432 Barrel): the bodies take the materials, the Barrel
  the new look; a look and a material set by hand on inserted bodies stay;
  the bodies, their places and volumes, the frames and the joints are the
  same as before.

    python3 pneumatic-cylinders-materials-test.py --cli <mitcad-cli> --library <built library> \\
        --designs <tools/libraries/pneumatic-cylinders> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

TUBE = ("Aluminum EN AW-6063 T5", 2.7)
CAST = ("Aluminum casting alloy EN AC-46100", 2.75)
C45 = ("Steel C45 (1.0503)", 7.85)
ROD = ("Stainless steel 1.4305", 7.9)
STAINLESS = ("Stainless steel 1.4301", 7.9)
STEEL = ("Steel, unalloyed", 7.85)
# Each design's bodies: name -> material name, density in g/cm3.
EXPECTED = {
    "iso15552-cylinder": {"Barrel": TUBE, "Rod": C45},
    "iso6432-cylinder": {"Barrel": STAINLESS, "Nut": STEEL, "Rod": ROD},
    "iso21287-cylinder": {"Barrel": TUBE, "Rod": ROD},
    "iso15552-foot": {"Foot": STEEL},
    "iso15552-flange": {"Flange": STEEL},
    "iso15552-rear-clevis": {"Rear clevis": CAST},
    "iso15552-rod-clevis": {"Rod clevis": STEEL},
    "iso15552-rod-eye": {"Rod eye": STEEL},
}
WITHOUT_STRENGTHS = {STEEL[0]}
# The designs opened at the same time: each run is a process of its own.
AT_ONCE = 3


def fail(message):
    sys.exit(f"pneumatic cylinder materials: FAILED: {message}")


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def write(path, value):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(value, f, indent=1)


def same(a, b):
    """Equal JSON values, numbers within 1e-6 (relative, or in mm)."""
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return math.isclose(a, b, rel_tol=1e-6, abs_tol=1e-6)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(same(x, y) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    return a == b


class Cli:
    def __init__(self, cli, work):
        self.cli, self.work = cli, work

    def run(self, name, steps, cwd, opened=None, save=None):
        """Runs the steps; the queries' answers in their order."""
        script = os.path.join(self.work, f"{name}.json")
        answers = os.path.join(self.work, f"{name}-answers.json")
        write(script, steps)
        command = [self.cli, "run", script, "--answers", answers]
        command += ["--open", opened] if opened else []
        command += ["--save", save] if save else []
        done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode != 0:
            fail(f"{name} ({done.returncode}):\n{(done.stdout + done.stderr)[-3000:]}")
        return [a for step, a in zip(steps, read(answers)) if list(step) == ["query"]]


def ask(query, **fields):
    return {"query": {"query": query, **fields}}


def check_designs(cli, library, manifest):
    """Every body of every design made of its material."""
    components = {c["id"]: c for c in manifest["components"]}
    if components.keys() != EXPECTED.keys():
        fail(f"the library has {sorted(components)}, this test knows {sorted(EXPECTED)}")

    def asked(cid):
        return cli.run(cid, [ask("bodies"), ask("properties"), ask("materials")], library,
                       opened=os.path.join(library, *components[cid]["path"].split("/")))

    with ThreadPoolExecutor(max_workers=AT_ONCE) as pool:
        answers = dict(zip(EXPECTED, pool.map(asked, EXPECTED)))
    for cid, expected in EXPECTED.items():
        bodies, properties, materials = answers[cid]
        bare = [b["name"] for b in bodies if not b.get("material")]
        if bare or not bodies:
            fail(f"{cid}: no material of its own on {', '.join(bare) or 'anything: it has no body'}")
        if sorted(b["name"] for b in bodies) != sorted(expected):
            fail(f"{cid}: its bodies are {[b['name'] for b in bodies]}, not {sorted(expected)}")
        for b in properties["bodies"]:
            name, density = expected[b["name"]]
            if b.get("material_name") != name or not same(b.get("density"), density):
                fail(f"{cid}: {b['name']} is {b.get('material_name')}, {b.get('density')} g/cm3, "
                     f"not {name}, {density} g/cm3")
        by_id = {m["id"]: m for m in materials}
        for b in bodies:
            material = by_id[b["material"]]
            values = material.get("properties") or {}
            for key in ("youngs_modulus", "poissons_ratio"):
                if not values.get(key):
                    fail(f"{cid}: {material['name']} has no {key}")
            strengths = [key for key in ("yield_strength", "tensile_strength") if values.get(key) is not None]
            if len(strengths) != (0 if material["name"] in WITHOUT_STRENGTHS else 2):
                fail(f"{cid}: {material['name']} has the strengths {strengths}")
        print(f"ok   {cid}: " + ", ".join(f"{b['name']} {b['material_name']}" for b in properties["bodies"]))


def check_version(manifest, designs):
    version = read(os.path.join(designs, "designs.json"))["library_version"]
    if manifest.get("library_version") != version:
        fail(f"the library's version is {manifest.get('library_version')}, designs.json's {version}")
    with open(os.path.join(designs, "CHANGES.md"), encoding="utf-8") as f:
        if f"## {version}" not in f.read().splitlines():
            fail(f"CHANGES.md has no section for {version}")
    print(f"ok   version {version}")


def check_masses(cli, library, manifest):
    """An ISO 15552 cylinder, bore 50 and stroke 100, in another design: the
    masses of its bodies from its dimensions (the table ISO_15552)."""
    path = next(c["path"] for c in manifest["components"] if c["id"] == "iso15552-cylinder")

    def disc(diameter):
        return math.pi * diameter ** 2 / 4

    # Two covers 64 x 64 x 26, the profile 62 x 62 x 154 between them, the
    # pilot 40 x 4; less the bore, the rod's hole, eight core holes 6.8 x 16
    # and two ports 11.4 x 19.
    barrel = (2 * 64 ** 2 * 26 + 62 ** 2 * 154 + disc(40) * 4 - disc(50) * 154 - disc(20.4) * 30
              - 8 * disc(6.8) * 16 - 2 * disc(11.4) * 19)
    # The piston 49.6 x 53, the rod 20 from it to the shoulder, the thread.
    rod = disc(49.6) * 53 + disc(20) * 163.5 + disc(16) * 32
    masses = {"Barrel": barrel * 2.7e-6, "Rod": rod * 7.85e-6}
    properties, = cli.run("inserted", [
        {"cmd": "insert_component", "path": path, "parameters": {"Bore": "50", "Stroke": "100 mm"},
         "name": "Cylinder"}, ask("properties")], library)
    found = {b["name"]: b for b in properties["bodies"]}
    if found.keys() != masses.keys():
        fail(f"the inserted cylinder has the bodies {sorted(found)}")
    for name, mass in masses.items():
        body = found[name]
        material, density = EXPECTED["iso15552-cylinder"][name]
        if body.get("material_name") != material or not same(body.get("density"), density):
            fail(f"inserted, {name} is {body.get('material_name')}, {body.get('density')} g/cm3")
        if not math.isclose(body.get("mass") or 0.0, mass, rel_tol=1e-4):
            fail(f"inserted, {name} weighs {body.get('mass')} kg, not {mass:.4f}")
        print(f"ok   inserted: {name} {material}, {body['mass']:.4f} kg")
    if not math.isclose(properties["total"]["mass"], sum(masses.values()), rel_tol=1e-4):
        fail(f"the cylinder weighs {properties['total']['mass']} kg, not {sum(masses.values()):.4f}")


def without_materials(steps):
    """The ISO 6432 cylinder's script as it was before the materials: the
    looks alone, the Barrel's aluminum's."""
    kept = [dict(s) for s in steps if s.get("cmd") not in ("create_material", "set_body_material")]
    looks = [s for s in kept if s.get("cmd") == "set_body_appearance"]
    if len(looks) != 3 or len(steps) - len(kept) != 6:
        fail(f"the ISO 6432 script sets {len(looks)} looks and has {len(steps) - len(kept)} material steps")
    looks[0]["appearance"] = "aluminum_anodized"
    return kept


def check_update(cli, designs, work):
    project = os.path.join(work, "project")
    os.makedirs(project)
    part, holder = os.path.join(project, "cylinder.mitcad"), os.path.join(project, "holder.mitcad")
    script = read(os.path.join(designs, "iso6432-cylinder.json"))
    cli.run("before", without_materials(script), project, save=part)
    insert = {"cmd": "insert_component", "path": "cylinder.mitcad",
              "parameters": {"Bore": "16", "Stroke": "50 mm"}}
    unchanged = [ask("instances", properties=True), ask("mount_frames", occurrence="Untouched:1"),
                 ask("mount_frames", occurrence="Painted:1"), ask("joints")]
    bodies, *before = cli.run("insert", [
        {**insert, "name": "Untouched"},
        {**insert, "name": "Painted", "parameters": {"Bore": "20", "Stroke": "50 mm"},
         "transform": {"translation": [200, 0, 0]}},
        ask("bodies")] + unchanged, project, save=holder)
    if any(b.get("material") for b in bodies):
        fail(f"the designs as they were have materials: {bodies}")
    # The cylinder and the body, a number after a name taken left out.
    names = {i["body"]: (i["occurrence"].split(":")[0], i["name"].split(" ")[0]) for i in before[0]}
    if sorted(names.values()) != sorted((c, b) for c in ("Untouched", "Painted") for b in ("Barrel", "Nut", "Rod")):
        fail(f"the two inserted cylinders have the bodies {sorted(names.values())}, not three each")
    uids = {name: uid for uid, name in names.items()}
    # By hand: the painted cylinder's Rod in copper's look, its Nut of brass
    # with its look kept.
    cli.run("by-hand", [
        {"cmd": "set_body_appearance", "uid": uids["Painted", "Rod"], "appearance": "copper"},
        {"cmd": "set_body_material", "uid": uids["Painted", "Nut"], "material": "brass", "appearance": "keep"}],
        project, opened=holder, save=holder)

    cli.run("after", script, project, save=part)
    bodies, properties, *after = cli.run("update", [
        {"cmd": "update_links", "base": project}, ask("bodies"), ask("properties")] + unchanged, project,
        opened=holder)
    materials = {names[b["uid"]]: b.get("material_name") for b in properties["bodies"]}
    looks = {names[b["uid"]]: b.get("appearance") for b in bodies}
    for cylinder in ("Untouched", "Painted"):
        for name, (material, _) in EXPECTED["iso6432-cylinder"].items():
            wanted = "Brass" if (cylinder, name) == ("Painted", "Nut") else material
            if materials[cylinder, name] != wanted:
                fail(f"updated, {cylinder}'s {name} is made of {materials[cylinder, name]}, not {wanted}")
            look = {"Barrel": "steel_satin", "Nut": "steel_satin", "Rod": "steel_polished"}[name]
            wanted = "copper" if (cylinder, name) == ("Painted", "Rod") else look
            if looks[cylinder, name] != wanted:
                fail(f"updated, {cylinder}'s {name} looks {looks[cylinder, name]}, not {wanted}")
    for query, old, new in zip(unchanged, before, after):
        if not same(old, new):
            fail(f"the update changed {json.dumps(query)}:\n{json.dumps(old)[:1500]}\n{json.dumps(new)[:1500]}")
    print("ok   Update Link: the materials come, what was set by hand stays, nothing else changes")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--library", required=True, help="the library built from the designs")
    parser.add_argument("--designs", required=True, help="tools/libraries/pneumatic-cylinders")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work, library, designs = (os.path.abspath(p) for p in (args.work, args.library, args.designs))
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli, work)
    manifest = read(os.path.join(library, "mitcad-library.json"))
    check_designs(cli, library, manifest)
    check_version(manifest, designs)
    check_masses(cli, library, manifest)
    check_update(cli, designs, work)
    print("pneumatic cylinder materials: passed")


if __name__ == "__main__":
    main()

# SPDX-License-Identifier: MIT
"""The reported row of slots along an arc (mitcad#3525, GitHub
mitcad/Mitcad#1170), on the reporter's design with the real kernel.

The reporter's archive is in `github-1174/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), and the
design in it by its own; both are unpacked into the work folder, nothing is
written beside the reported files. Skipped without the folder or the
archive.

The design's Sketch5 (F13) holds one upright slot (its sides c63 and c65,
its upper cap c64 about p68, its lower cap c66 about p67) whose lower cap
center lies on the arc c60 (a coincident; the arc's radius is the
parameter d24, 60 mm, about the projected point p49), and Extrude5 (F14)
cuts the slot. The reporter's screenshot shows five upright slots at even
horizontal intervals, their upper cap centers level and their lower cap
centers on the arc. Each step is a `mitcad-cli run` on the opened design:

1. As it is: Extrude5 ok; its bodies' volume.
2. A Rectangular Pattern of the slot's four curves along x, five instances
   PITCH apart (the slot at x -28, the copies to x 28, symmetric about the
   part's middle), one row, the arc as Guide Curve and the lower cap center
   as Guided Point: every copy's upper cap center is the original's moved by
   the pitch, its lower cap center lies on the arc straight below it, its
   caps keep their radius and its sides stay upright; Sketch5 and Extrude5
   ok. Sketch5's regions: each slot is closed (its regions, which the arc
   splits, add up to the slot's area: two half circles and the rectangle
   between their centers).
3. Extrude5 edited to cut every slot's regions: ok, and the body has the
   volume measured with all five slots cut (CUT_VOLUME).
4. The arc's radius 58 mm (d24): the copies' lower cap centers on the new
   arc, their upper ones as the original's; Extrude5 still ok. Saved.
5. The saved design opened again and recomputed: the same pattern and
   places.

  python3 sketch-pattern-guide-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import zipfile

SKIP = "sketch pattern guide reported: skipped"
FOLDER = "github-1174"
ARCHIVE = "03b3408f"  # the reporter's archive
DESIGN = "bd1d1d62"  # the design in it

SKETCH = "F13"
CUT = "F14"
SLOT = ["c63", "c64", "c65", "c66"]  # sides and caps
GUIDE = "c60"
LOWER = "p67"  # the lower cap center, on the arc
UPPER = "p68"  # the upper cap center
LOWER_CAP = "c66"
UPPER_CAP = "c64"
RADIUS = "d24"
PITCH = 14.0
COUNT = 5
# mm3, measured on this design with the five slots cut (18741.909081): its
# 19406.785622 as reported less the four copies' areas (443.251027 mm2 by
# their cap centers) times Extrude5's 1.5 mm.
CUT_VOLUME = 18741.909081
VOLUME_TOLERANCE = 1e-6  # relative
TOLERANCE = 1e-6  # mm, solved places
# Relative, a slot's regions' area against its exact area: the regions'
# area is measured on the loops' sampled points.
AREA_TOLERANCE = 2e-2
CURVE = re.compile(r"c\d+")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design(work):
    """The reporter's design unpacked into `work`, or None after the skip
    line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    archive = next((os.path.join(folder, name) for name in sorted(os.listdir(folder))
                    if name.lower().endswith(".zip") and content_id(os.path.join(folder, name)) == ARCHIVE),
                   None)
    if archive is None:
        print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
        return None
    if os.path.isdir(work):
        shutil.rmtree(work)
    unpacked = os.path.join(work, "unpacked")
    os.makedirs(unpacked)
    with zipfile.ZipFile(archive) as z:
        z.extractall(unpacked)
    for root, _, names in os.walk(unpacked):
        for name in names:
            path = os.path.join(root, name)
            if name.endswith(".mitcad") and content_id(path) == DESIGN:
                design = os.path.join(work, "reported.mitcad")
                shutil.copyfile(path, design)
                return design
    fail(f"the archive {ARCHIVE} holds no design {DESIGN}")
    return None


def run(cli, work, case, steps, design, save=None, query=None):
    """mitcad-cli run of `steps` on `design`; with `query` its answer, or
    with a list of queries the list of their answers."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    command = [cli, "run", script, "--json", "--open", design]
    if save:
        command += ["--save", save]
    queries = query if isinstance(query, list) else [query] if query is not None else []
    answers = []
    for k, asked in enumerate(queries):
        request = os.path.join(work, f"{case}-query-{k}.json")
        answers.append(os.path.join(work, f"{case}-answer-{k}.json"))
        with open(request, "w", encoding="utf-8") as f:
            json.dump(asked, f)
        command += ["--query", request, answers[-1]]
    done = subprocess.run(command, cwd=work, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    found = []
    for path in answers:
        with open(path, encoding="utf-8") as f:
            found.append(json.load(f))
    return found if isinstance(query, list) else (found or [None])[0]


def ok(*features):
    return [{"expect": {"feature": f, "status": "ok"}} for f in features]


def entity(sketch, uid):
    for e in sketch["entities"]:
        if e["id"] == uid:
            return e
    fail(f"{uid} is not in Sketch5")
    return None


def at(sketch, uid):
    return entity(sketch, uid)["at"]


def near(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1]) <= TOLERANCE


def copies(sketch):
    """The pattern's copies: {instance index i: {original: copy}}."""
    patterns = sketch.get("patterns") or []
    check(len(patterns) == 1, f"Sketch5 has {len(patterns)} patterns, not one")
    return {c["index"][0]: c["entities"] for c in patterns[0]["copies"]}


def check_slots(sketch, radius):
    """The five slots: the copies' upper cap centers the original's moved by
    the pitch, their lower ones on the arc of `radius` straight below, the
    caps' other points as the original's next to their centers. The slots'
    lengths (upper to lower cap center) by instance."""
    centre = at(sketch, entity(sketch, GUIDE)["center"])
    upper = at(sketch, UPPER)
    lower = at(sketch, LOWER)
    check(abs(math.hypot(lower[0] - centre[0], lower[1] - centre[1]) - radius) <= TOLERANCE,
          f"the original lower cap center {lower} is not on the arc of {radius} mm")
    caps = {}
    for cap, middle in ((UPPER_CAP, UPPER), (LOWER_CAP, LOWER)):
        e = entity(sketch, cap)
        caps[middle] = [e["start"], e["end"]]
    by = copies(sketch)
    check(sorted(by) == list(range(1, COUNT)), f"the copies' instances are {sorted(by)}")
    lengths = {0: upper[1] - lower[1]}
    for i, made in sorted(by.items()):
        x = upper[0] + PITCH * i
        want_upper = [x, upper[1]]
        want_lower = [x, centre[1] + math.sqrt(radius * radius - (x - centre[0]) ** 2)]
        got_upper = at(sketch, made[UPPER])
        got_lower = at(sketch, made[LOWER])
        check(near(got_upper, want_upper), f"copy {i}: its upper cap center at {got_upper}, not {want_upper}")
        check(near(got_lower, want_lower), f"copy {i}: its lower cap center at {got_lower}, not on the arc "
              f"below at {want_lower}")
        for middle, ends in caps.items():
            for end in ends:
                o = at(sketch, end)
                m = at(sketch, middle)
                c = at(sketch, made[middle])
                want = [c[0] + o[0] - m[0], c[1] + o[1] - m[1]]
                check(near(at(sketch, made[end]), want),
                      f"copy {i}: {end}'s copy at {at(sketch, made[end])}, not {want} next to its cap center")
        lengths[i] = got_upper[1] - got_lower[1]
    return lengths


def slot_regions(sketch, profiles):
    """The regions of the slots (their curves and the arc alone), by
    instance: {i: [region]}."""
    owner = {c: 0 for c in SLOT}
    for i, made in copies(sketch).items():
        for c in SLOT:
            owner[made[c]] = i
    by = {}
    for p in profiles:
        curves = set(CURVE.findall(p["region"]))
        if not curves or not curves <= set(owner) | {GUIDE}:
            continue
        instances = {owner[c] for c in curves if c in owner}
        check(len(instances) == 1, f"the region {p['region']} joins slots {sorted(instances)}")
        by.setdefault(instances.pop(), []).append(p)
    return by


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    design = find_design(work)
    if design is None:
        return 0
    bodies = {"query": "bodies", "properties": True}

    # 1. As it is.
    before = run(cli, work, "as-is", [{"cmd": "recompute", "all": True}] + ok(SKETCH, CUT), design,
                 query=bodies)
    volume = sum(b.get("volume", 0.0) for b in before)
    print(f"ok   the reported design: Extrude5 ok, {volume:.3f} mm3")

    # 2. The slot patterned along the arc.
    pattern = [{"comment": "GitHub #1170 (mitcad#3525): the slot in a row along the arc."},
               {"cmd": "sketch.rectangular_pattern", "sketch": SKETCH, "entities": SLOT,
                "direction": [1, 0], "count": [COUNT, 1], "spacing": [PITCH, 10],
                "guide": {"curve": GUIDE, "point": LOWER}}] + ok(SKETCH, CUT)
    sketch, profiles, feature = run(
        cli, work, "pattern", pattern, design,
        query=[{"query": "sketch", "uid": SKETCH},
               {"query": "profiles", "sketch": SKETCH, "measures": True},
               {"query": "feature", "uid": CUT}])
    radius = 60.0
    lengths = check_slots(sketch, radius)
    print("ok   five slots " + f"{PITCH:g} mm apart, their tops level, their lower cap centers on the arc: "
          + ", ".join(f"{lengths[i]:.3f}" for i in sorted(lengths)) + " mm between the cap centers")
    regions = slot_regions(sketch, profiles)
    check(sorted(regions) == list(range(COUNT)), f"the slots with regions: {sorted(regions)}")
    cap = math.hypot(*[a - b for a, b in zip(at(sketch, entity(sketch, LOWER_CAP)["start"]), at(sketch, LOWER))])
    for i, listed in sorted(regions.items()):
        area = sum(r["area"] for r in listed)
        exact = math.pi * cap * cap + 2 * cap * lengths[i]
        check(abs(area - exact) <= AREA_TOLERANCE * exact,
              f"slot {i}: its {len(listed)} regions add up to {area:.3f} mm2, the slot is {exact:.3f} mm2")
    print(f"ok   every slot closed: its regions add up to its area (caps of {cap:.3f} mm)")

    # 3. Extrude5 cuts every slot.
    cut = dict(feature["def"])
    cut["profiles"] = [{"sketch": SKETCH, "region": r["region"]} for i in sorted(regions) for r in regions[i]]
    edited = pattern + [{"cmd": "edit_feature", "uid": CUT, "def": cut}] + ok(SKETCH, CUT)
    after = run(cli, work, "cut", edited, design, query=bodies)
    cut_volume = sum(b.get("volume", 0.0) for b in after)
    check(abs(cut_volume - CUT_VOLUME) <= VOLUME_TOLERANCE * CUT_VOLUME,
          f"Extrude5 of the five slots leaves {cut_volume:.6f} mm3 of {volume:.6f}, not {CUT_VOLUME:.6f}")
    print(f"ok   Extrude5 cuts the five slots: {cut_volume:.3f} mm3")

    # 4. The arc made smaller.
    radius = 58.0
    smaller = edited + [{"cmd": "set_parameter", "name": RADIUS, "expression": f"{radius:g} mm"}] + ok(SKETCH, CUT)
    rebuilt = os.path.join(work, "rebuilt.mitcad")
    sketch = run(cli, work, "smaller", smaller, design, save=rebuilt, query={"query": "sketch", "uid": SKETCH})
    changed = check_slots(sketch, radius)
    check(all(changed[i] > lengths[i] for i in changed),
          f"the slots did not grow toward the smaller arc: {changed} after {lengths}")
    print("ok   the arc of 58 mm: the slots reach it, " + ", ".join(f"{changed[i]:.3f}" for i in sorted(changed))
          + " mm between the cap centers; Extrude5 ok")

    # 5. Opened again.
    again = run(cli, work, "reopened", [{"cmd": "recompute", "all": True}] + ok(SKETCH, CUT), rebuilt,
                query={"query": "sketch", "uid": SKETCH})
    check(again["patterns"] == sketch["patterns"], "the pattern changed when the design was opened again")
    check_slots(again, radius)
    print("ok   the saved design opened again: the same pattern and places")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""How long a large Wing Structure takes (mitcad#7196), with the real kernel.

A wing of both halves with four panels of 600 mm in each, 4.8 m across in
all, chords 400, 360, 300, 220 and 120 mm, NACA 2412 running to 0012 at the
tip. Its structure has a rib at most 45 mm apart: 14 even parts of every
panel, 56 ribs in each half and the one on the root's plane, 113 in all;
and four spars straight in every panel (a rod at 15 %, a tube at 30 %, a
square bar at 50 % and a flat one at 65 % of the chord), 32 members.

One `mitcad-cli run` generates it, changes the ribs' thickness (a value of
the structure alone), makes the ribs four times sparser (33 ribs) and then
changes the wing's root chord. The `cache` query after each tells what was
computed and what each feature took:

- a change of the structure alone takes the wing from the cache and computes
  the structure only; a change of the wing computes both;
- the sampled ribs have the volumes tools/wing-structure-reference.py gives;
- generating it, and the change, take at most `MOST_SECONDS`: not a
  benchmark, the time a quadratic blow-up goes over;
- 113 ribs take at most `MOST_GROWTH` times what 33 take. They are 3.4
  times as many, and the pairs of them 11.7 times. The two are timed in
  the same run, so the share does not depend on the machine's speed. When
  it is over, the run is made once more and the shorter times count.

The times are printed. That a cancel stops it is core.wing_structure_cancel.

  python3 wing-structure-performance-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import importlib.util
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
MOST_SECONDS = 30.0
MOST_GROWTH = 7.0
CHORDS = (400.0, 360.0, 300.0, 220.0, 120.0)
SPAN = 600.0
HERE = os.path.dirname(os.path.abspath(__file__))
# Share of the chord, half the size (a radius, or half of width and height).
SPARS = ((0.15, 2.0), (0.30, 4.0), (0.50, (1.5, 1.5)), (0.65, (1.5, 2.5)))
CLEARANCE = 0.1


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def reference():
    """tools/wing-structure-reference.py as a module."""
    path = os.path.join(os.path.dirname(HERE), "wing-structure-reference.py")
    spec = importlib.util.spec_from_file_location("wing_structure_reference", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def airfoil(camber):
    return {"type": "naca_four_digit", "camber_ratio": 0.02 if camber else 0,
            "camber_position_ratio": 0.4 if camber else 0, "thickness_ratio": 0.12}


def wing():
    sections = [{"id": f"p{i}", "span": SPAN, "chord": chord} for i, chord in enumerate(CHORDS[1:], 1)]
    sections[-1]["profile"] = airfoil(False)
    return {"type": "wing", "plane": "xy", "root_chord": f"RootChord = {CHORDS[0]:g} mm",
            "root_profile": airfoil(True), "sections": sections, "symmetry": "both", "operation": "new_body"}


def structure():
    sections = [{"type": "rod", "diameter": 4}, {"type": "tube", "diameter": 8, "wall": 1},
                {"type": "rectangle", "width": 3, "height": 3}, {"type": "rectangle", "width": 3, "height": 5}]
    spars = [{"id": f"s{i}", "name": f"Spar {i}", "section": section,
              "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": ratio},
              "end": {"panel": "p4", "at_ratio": 1, "chord_ratio": ratio},
              "path": {"type": "per_panel"}, "clearance": CLEARANCE, "cutout": {"type": "hole"}}
             for i, (section, (ratio, _)) in enumerate(zip(sections, SPARS), 1)]
    return {"type": "wing_structure", "source": "F1", "spars": spars,
            "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "RibSpacing = 45 mm"},
                      "root_rib": True, "tip_rib": True, "boundary_ribs": True,
                      "thickness": "RibThickness = 2 mm"}]}


def ribs_expected(ref, thickness):
    """Volumes of three ribs of the first half by their keys' body numbers:
    inside the first and the third panel, and at the tip."""
    made = ref.Wing([(c, "0012" if c == CHORDS[-1] else "2412", 0.0) for c in CHORDS], [(SPAN, 0.0, 0.0)] * 4)
    spars = [(ref.spar(made, ratio, half), CLEARANCE) for ratio, half in SPARS]
    places = {1001007: SPAN * 7 / 14, 1003004: 2 * SPAN + SPAN * 4 / 14, 1000001: 4 * SPAN - thickness / 2}
    return {body: ref.rib(made, ref.Plane(made, z), thickness, spars)["volume"] for body, z in places.items()}


def expectations(ref, thickness):
    # The mirrored half's ribs are as large.
    return [{"expect": {"body": f"F2.b{body + side}", "volume": round(volume, 4), "tolerance": 2e-5}}
            for body, volume in ribs_expected(ref, thickness).items() for side in (0, 500000)]


def counted(ribs):
    return {"expect": {"query": {"query": "wing_structure_info", "uid": "F2"},
                       "result": {"counts": {"ribs": ribs, "spars": 32}, "findings": [], "unresolved": []}}}


def steps(ref):
    """The script, and the steps after which the `cache` query is asked."""
    out, asked = [], {}

    def computed(name):
        out.append({"expect": {"feature": "Wing Structure1", "status": "ok"}})
        asked[name] = len(out)
        out.append({"query": {"query": "cache"}})

    out.append({"cmd": "add_feature", "def": wing()})
    out.append({"cmd": "add_feature", "def": structure()})
    computed("generate")
    out += [counted(113), *expectations(ref, 2.0)]
    out.append({"cmd": "set_parameter", "name": "RibThickness", "value": 2.5})
    computed("edit")
    out += [counted(113), *expectations(ref, 2.5)]
    out.append({"cmd": "set_parameter", "name": "RibSpacing", "value": 180})
    computed("sparse")
    out.append(counted(33))
    out.append({"cmd": "set_parameter", "name": "RootChord", "value": 420})
    computed("wing")
    out.append(counted(33))
    return out, asked


def run(cli, work, script, asked, attempt):
    """The structure's time (s) in each recompute, their sources checked."""
    with open(os.path.join(work, "performance.json"), "w", encoding="utf-8") as f:
        json.dump(script, f, indent=1)
    r = subprocess.run([cli, "run", "performance.json", "--answers", "answers.json"], cwd=work,
                       capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(r.returncode == 0, f"mitcad-cli run ({r.returncode}):\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    with open(os.path.join(work, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    times = {}
    for name, index in asked.items():
        last = answers[index]["last_recompute"]
        features = {row["uid"]: row for row in last["features"]}
        # Adding the structure and changing its values leave the wing be.
        source = "evaluated" if name == "wing" else "cache"
        check((features["F1"]["source"], features["F2"]["source"]) == (source, "evaluated"),
              f"{name}: computed {last['features']}")
        times[name] = features["F2"]["ms"] / 1000.0
    print(f"run {attempt}: 113 ribs and 32 spar members generated in {times['generate']:.2f} s, "
          f"their thickness changed in {times['edit']:.2f} s, 33 ribs in {times['sparse']:.2f} s, "
          f"33 ribs in a changed wing in {times['wing']:.2f} s; "
          f"113 ribs take {times['edit'] / times['sparse']:.2f} times the time of 33", flush=True)
    return times


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    script, asked = steps(reference())
    best = run(args.cli, args.work, script, asked, 1)
    if best["edit"] > MOST_GROWTH * best["sparse"]:
        # Once more: a loaded machine may have slowed one of the two.
        again = run(args.cli, args.work, script, asked, 2)
        best = {name: min(best[name], again[name]) for name in best}
    check(test_time_scale.within(best["generate"], MOST_SECONDS, "generating 113 ribs and four spars"),
          "the structure takes too long to generate")
    check(test_time_scale.within(best["edit"], MOST_SECONDS, "changing the ribs' thickness"),
          "the structure takes too long to change")
    share = best["edit"] / best["sparse"]
    check(share <= MOST_GROWTH, f"113 ribs take {share:.2f} times the time of 33 (at most {MOST_GROWTH:g})")
    print(f"ok   generated in {best['generate']:.2f} s, changed in {best['edit']:.2f} s")


if __name__ == "__main__":
    main()

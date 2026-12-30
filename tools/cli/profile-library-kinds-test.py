# SPDX-License-Identifier: MIT
"""One part of every machine element kind of the parts library
(mitcad#6750: standard_parts.SHAPES), made by make-profile-library.py from
the group file this test writes, then opened: the step of
cli.profile-library that profile-library-test.cmake runs after its own
library.

Checked of each: its features compute, every body is a valid solid (the
`check_geometry` query), the number of bodies, the bounding box, the round
faces of the fitting dimensions (diameter, direction, a point of the axis),
its tapped holes, how many threads of each size it has outside and inside
(mitcad#6716: thread data, and what the generator keeps to show them
modelled in the picture), and that each mount frame lies where the group
file says.
Every kind has a part here. A part whose entry has `checked` gives its
supplier's article number on its row in the manifest, and the supplier is
one of the library's.

    python3 profile-library-kinds-test.py --cli <mitcad-cli> --generator <make-profile-library.py> --work <folder>
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
ALONG_Y = {"z": [0, 1, 0], "x": [1, 0, 0]}
LM8 = {"bore": 8, "outside_diameter": 15, "length": 24, "groove_span": 17.5, "groove_width": 1.1,
       "groove_diameter": 14.3}


def part(name, dimensions, low, high, bodies, round_faces, frames, tapped=None, length=None, threads=None):
    return {"id": f"kind-{name}", "dimensions": dimensions, "low": low, "high": high, "bodies": bodies,
            "round": round_faces, "frames": frames, "tapped": tapped or {}, "length": length, "threads": threads or {}}


def frame(name, kind, origin, z, x=(1, 0, 0)):
    return {"name": name, "kind": kind, "origin": list(origin), "z": list(z), "x": list(x)}


# Each part's `dimensions`, its bounds, its number of bodies, round faces
# (diameter, direction, a point of the axis), frames, tapped holes by
# designation (where each starts) and its number of threads by their major
# diameter and pitch (outside, inside). A bound that is None follows from the shape round the
# fitting dimensions and is not checked.
PARTS = [
    part("bearing", {"shape": "ball_bearing", "bore": 8, "outside_diameter": 22, "width": 7, "corner": 0.3,
                     "place": {"origin": [0, 0, 3.4]}},
         (-11, -11, -0.1), (11, 11, 6.9), 3, [(8, Z, (0, 0, 0)), (22, Z, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 3.4), Z)]),
    part("nut", {"shape": "flange_nut", "across_flats": 13, "flange_diameter": 17.9, "height": 8,
                 "flange_thickness": 1.2, "bore": 6.647, "thread_size": 8, "pitch": 1.25, "place": ALONG_Y},
         (-8.95, 0, -8.95), (8.95, 8, 8.95), 1, [(6.647, Y, (0, 0, 0)), (17.9, Y, (0, 0, 0))],
         [frame("seat", "face", (0, 0, 0), (0, -1, 0))], threads={(8, 1.25): (0, 1)}),
    part("hexagon", {"shape": "hexagon_bar", "across_flats": 19, "length": 50},
         (-10.969655, -9.5, 0), (10.969655, 9.5, 50), 1, [], [], length={}),
    part("bush", {"shape": "flanged_bush", "bore": 8, "outside_diameter": 10, "flange_diameter": 14, "length": 11,
                  "flange_thickness": 1},
         (-7, -7, 0), (7, 7, 11), 1, [(8, Z, (0, 0, 0)), (10, Z, (0, 0, 0)), (14, Z, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 5.5), Z), frame("flange", "face", (0, 0, 1), Z)]),
    # 20 teeth of module 1: 22 mm over the tips.
    part("gear", {"shape": "spur_gear", "module": 1, "teeth": 20, "face_width": 15, "bore": 8, "hub_diameter": 16,
                  "hub_length": 10},
         (-11, -11, 0), (11, 11, 25), 1, [(8, Z, (0, 0, 0)), (16, Z, (0, 0, 0)), (22, Z, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 12.5), Z)]),
    part("rack", {"shape": "gear_rack", "module": 1, "height": 15, "width": 15, "teeth": 10, "length": 40,
                  "holes": {"diameter": 4.5, "first": 10, "distance": 20, "count": 2}, "place": {"origin": [0, 14, 0]}},
         (0, 0, -7.5), (40, 15, 7.5), 1, [(4.5, Z, (10, 7, 0)), (4.5, Z, (30, 7, 0))],
         [frame("rack", "rail", (0, 14, 0), Y)]),
    # The slit of 1 mm takes the outside's middle on its side away.
    part("linear-bearing", {"shape": "linear_bearing", "bore": 10, "outside_diameter": 19, "length": 29,
                            "groove_span": 22, "groove_width": 1.3, "groove_diameter": 18, "slit": 1},
         (-9.5, -9.5, -14.5), (9.486833, 9.5, 14.5), 1,
         [(10, Z, (0, 0, 0)), (19, Z, (0, 0, 0)), (18, Z, (0, 0, 0))], [frame("bore", "bore", (0, 0, 0), Z)]),
    part("plain-bearing", {"shape": "linear_bearing", "bore": 10, "outside_diameter": 19, "length": 29,
                           "groove_span": 21.6, "groove_width": 1.3, "groove_diameter": 17.5, "tracks": 6,
                           "place": ALONG_Y},
         (-9.5, -14.5, -9.5), (9.5, 14.5, 9.5), 1, [(10, Y, (0, 0, 0)), (19, Y, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 0), Y)]),
    part("support", {"shape": "shaft_support", "bore": 10, "axis_height": 20, "width": 42, "length": 14,
                     "height": 32.8, "foot_height": 6, "block_width": 18, "hole_spacing": 32, "hole_diameter": 5.5,
                     "clamp_screw": "M4", "place": {"origin": [0, 20, 7]}},
         (-21, 0, 0), (21, 32.8, 14), 2, [(10, Z, (0, 20, 0)), (5.5, Y, (16, 0, 7)), (5.5, Y, (-16, 0, 7))],
         [frame("bore", "bore", (0, 20, 7), Z), frame("mount", "face", (0, 0, 7), (0, -1, 0), Z)],
         threads={(4, 0.7): (1, 1)}),
    part("shaft-flange", {"shape": "shaft_flange", "bore": 10, "width": 43, "length": 10, "flange_thickness": 5,
                          "height": 24, "flange_height": 20, "hole_spacing": 32, "hole_diameter": 5.5,
                          "clamp_screw": "M4", "place": {"z": [0, 1, 0], "x": [-1, 0, 0]}},
         (-21.5, 0, -10), (21.5, 10, 14), 2, [(10, Y, (0, 0, 0)), (5.5, Y, (16, 0, 0)), (5.5, Y, (-16, 0, 0))],
         [frame("bore", "bore", (0, 5, 0), Y), frame("mount", "face", (0, 0, 0), (0, -1, 0))],
         threads={(4, 0.7): (1, 1)}),
    part("housing", {"shape": "bearing_housing", "axis_height": 11, "width": 34, "length": 30, "height": 22,
                     "block_height": 18, "hole_spacing": [24, 18], "tapped": "M4", "thread_depth": 8,
                     "through_hole": 3.4, "clamp_screw": "M3", "bearing": LM8, "place": {"origin": [0, 0, 15]}},
         (-17, -11, 0), (17, 11, 30), 4,
         [(8, Z, (0, 0, 0)), (15, Z, (0, 0, 0)), (3.4, Y, (12, 0, 24)), (3.4, Y, (-12, 0, 6))],
         [frame("bore", "bore", (0, 0, 15), Z), frame("mount", "face", (0, 11, 15), Y, Z)],
         tapped={"M4x0.7": [(12, 11, 24), (12, 11, 6), (-12, 11, 24), (-12, 11, 6)]},
         threads={(4, 0.7): (0, 4), (3, 0.5): (2, 2)}),
    part("open-housing", {"shape": "bearing_housing", "axis_height": 23, "width": 48, "length": 50, "height": 39,
                          "block_height": 11, "hole_spacing": [35, 35], "tapped": "M6", "thread_depth": 12,
                          "open": True, "bearing": {"bore": 20, "outside_diameter": 32, "length": 42,
                                                    "groove_span": 30.5, "groove_width": 1.6, "groove_diameter": 30.5},
                          "place": {"origin": [0, 27, 0]}},
         (-24, 11, -25), (24, 50, 25), 2, [(20, Z, (0, 27, 0)), (32, Z, (0, 27, 0))],
         [frame("bore", "bore", (0, 27, 0), Z), frame("mount", "face", (0, 50, 0), Y, Z)],
         tapped={"M6x1": [(17.5, 50, 17.5), (17.5, 50, -17.5), (-17.5, 50, 17.5), (-17.5, 50, -17.5)]},
         threads={(6, 1): (0, 4)}),
    # Two pairs of holes at the pitch in 300 mm.
    part("supported-rail", {"shape": "supported_rail", "shaft_diameter": 20, "axis_height": 27, "width": 45,
                            "foot_height": 5, "web_foot": 19, "web_top": 8, "hole_spacing": 30, "hole_diameter": 5.5,
                            "length": 300, "place": {"origin": [0, 8.5, 0]}},
         (-22.5, -18.5, 0), (22.5, 18.5, 300), 1,
         [(20, Z, (0, 8.5, 0)), (5.5, Y, (15, 0, 75)), (5.5, Y, (-15, 0, 225))],
         [frame("rail", "rail", (0, 8.5, 0), Y, Z), frame("base", "face", (0, -18.5, 0), (0, -1, 0), Z)],
         length={"first": "75 mm", "distance": "150 mm"}),
    part("rail", {"shape": "guide_rail", "width": 15, "height": 15, "hole_diameter": 4.5, "head_diameter": 7.5,
                  "head_depth": 5.3, "length": 100},
         (-7.5, -7.5, 0), (7.5, 7.5, 100), 1,
         [(4.5, Y, (0, 0, 20)), (4.5, Y, (0, 0, 80)), (7.5, Y, (0, 0, 20)), (7.5, Y, (0, 0, 80))],
         [frame("rail", "rail", (0, 7.5, 0), Y, Z), frame("base", "face", (0, -7.5, 0), (0, -1, 0), Z)],
         length={"first": "20 mm", "distance": "60 mm"}),
    part("carriage", {"shape": "rail_carriage", "height": 24, "clearance": 3.3, "width": 47, "length": 55.5,
                      "block_length": 40.3, "rail_width": 15, "rail_height": 15, "hole_spacing": [38, 30],
                      "tapped": "M5", "thread_depth": 7, "flange": 7, "place": {"z": [0, 1, 0], "x": [0, 0, 1]}},
         (-23.5, -20.7, -27.75), (23.5, 0, 27.75), 3, [],
         [frame("rail", "rail", (0, -9, 0), (0, -1, 0), Z), frame("top", "face", (0, 0, 0), Y, Z)],
         tapped={"M5x0.8": [(19, 0, 15), (19, 0, -15), (-19, 0, 15), (-19, 0, -15)]}, threads={(5, 0.8): (0, 4)}),
    part("pillow-block", {"shape": "pillow_block", "bore": 10, "axis_height": 18, "length": 67, "height": 35,
                          "width": 16, "foot_height": 6, "hole_spacing": 53, "hole_diameter": 7, "ring_length": 14},
         (-33.5, -18, -8), (33.5, 17, 8.4), 2, [(10, Z, (0, 0, 0)), (7, Y, (26.5, 0, 0)), (7, Y, (-26.5, 0, 0))],
         [frame("bore", "bore", (0, 0, 0), Z), frame("mount", "face", (0, -18, 0), (0, -1, 0), Z)]),
    part("flange-bearing", {"shape": "flange_bearing", "bore": 10, "length": 60, "width": 36, "flange_thickness": 5.5,
                            "height": 11.5, "ring_height": 15, "hole_spacing": 45, "hole_diameter": 7},
         (-30, -18, 0), (30, 18, 15), 2, [(10, Z, (0, 0, 0)), (7, Z, (22.5, 0, 0)), (7, Z, (-22.5, 0, 0))],
         [frame("bore", "bore", (0, 0, 7.5), Z), frame("mount", "face", (0, 0, 0), (0, 0, -1))]),
    # A closed belt of 10 teeth, and a piece of one sold by the metre.
    part("belt", {"shape": "timing_belt", "belt": "gt2_2mm", "width": 6, "teeth": 10},
         (-3, -0.69, 0), (3, 0.69, 20), 1, [(1.11, X, (0, -0.135, 1)), (1.11, X, (0, -0.135, 19))],
         [frame("end", "end", (0, 0, 0), (0, 0, -1))]),
    part("belt-piece", {"shape": "timing_belt", "belt": "htd_5m", "width": 15, "length": 50},
         (-7.5, -2.93, 0), (7.5, 0.87, 50), 1, [(2.98, X, (0, -1.44, 2.5))], [], length={}),
    part("pulley", {"shape": "toothed_pulley", "belt": "gt2_2mm", "teeth": 20, "toothed_width": 7, "bore": 5,
                    "flange_diameter": 16, "flange_thickness": 1, "hub_diameter": 14, "hub_length": 7,
                    "set_screw": "M3", "place": ALONG_Y},
         (-8, 0, -8), (8, 16, 8), 1, [(5, Y, (0, 0, 0)), (16, Y, (0, 0, 0)), (14, Y, (0, 0, 0))],
         [frame("bore", "bore", (0, 8, 0), Y)], threads={(3, 0.5): (0, 2)}),
    part("twin-pulley", {"shape": "toothed_pulley", "belt": "gt2_2mm", "teeth": 20, "toothed_width": 7, "bore": 5,
                         "flange_diameter": 16, "flange_thickness": 1, "hub_diameter": 14, "hub_length": 10,
                         "set_screw": "M3", "twin": True},
         (-8, -8, 0), (8, 8, 28), 1, [(5, Z, (0, 0, 0)), (16, Z, (0, 0, 0)), (14, Z, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 14), Z)], threads={(3, 0.5): (0, 2)}),
    # Fewer teeth than MitCad's pulley feature takes.
    part("small-pulley", {"shape": "toothed_pulley", "belt": "htd_5m", "teeth": 10, "toothed_width": 16, "bore": 5,
                          "flange_diameter": 20, "flange_thickness": 2.25, "hub_diameter": 13, "hub_length": 5.5,
                          "set_screw": "M4"},
         (-10, -10, 0), (10, 10, 26), 1, [(5, Z, (0, 0, 0)), (20, Z, (0, 0, 0)), (13, Z, (0, 0, 0))],
         [frame("bore", "bore", (0, 0, 13), Z)], threads={(4, 0.7): (0, 2)}),
    part("toothed-bar", {"shape": "toothed_bar", "teeth": 15, "outside_diameter": 45.9, "groove_width": 6.1,
                         "groove_depth": 2.5, "length": 30},
         (None, None, 0), (None, None, 30), 1, [(45.9, Z, (0, 0, 0))], [], length={}),
]


def load(generator):
    spec = importlib.util.spec_from_file_location("make_profile_library", generator)
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, os.path.dirname(generator))
    spec.loader.exec_module(module)
    return module


def entry_of(wanted):
    """The group file's entry of a part."""
    frames, build = list(wanted["frames"]), {"role": "linear", "linear": {"kind": "bearing"}}
    if wanted["length"] is not None:
        length = wanted["dimensions"]["length"]
        build["length"] = {"parameter": "L", "min": "10 mm", "max": "300 mm", "stock": [f"{length} mm"]}
        if wanted["length"]:
            build["length"]["pitch"] = wanted["length"]
        frames = [frame("end_a", "end", (0, 0, 0), (0, 0, -1)), frame("end_b", "end", (0, 0, "L"), Z)] + frames
    entry = {"id": wanted["id"], "name": wanted["id"], "category": "linear", "make": "model",
             "designation": "{name}", "dimensions": wanted["dimensions"], "data_source": "this test's dimensions",
             "build": build, "frames": frames}
    if wanted["id"] == "kind-bearing":
        entry.update({"standard": "ISO 15", "supplier": "Motedis", "part_number": "T-608", "checked": "2026-12-24",
                      "rows": [{"name": "8x22x7", "values": {"Bore": "8 mm"}, "part_number": "T-608"}]})
    else:
        entry["no_standard"] = "a part of a test"
    return entry


def check_part(generator, mcp, wanted, failures):
    def check(condition, text):
        if not condition:
            failures.append(f"{wanted['id']}: {text}")

    document = mcp.open(f"linear/{wanted['id']}.mitcad")
    try:
        features = mcp.query(document, {"query": "timeline"})["features"]
        errors = [f"{f['name']}: {f.get('error')}" for f in features if f.get("status") == "error"]
        check(not errors, "; ".join(errors))
        bodies = mcp.query(document, {"query": "bodies", "properties": True})
        check(len(bodies) == wanted["bodies"], f"{len(bodies)} bodies, not {wanted['bodies']}")
        checked = mcp.query(document, {"query": "check_geometry", "bodies": [b["uid"] for b in bodies],
                                       "intersections": False})
        for body in checked["bodies"]:
            check(body["valid"] and body["kind"] == "solid", f"the body {body['name']} is no valid solid")
        check(not checked["findings"], f"findings: {[f['kind'] for f in checked['findings']]}")
        low = [min(b["bbox"]["min"][i] for b in bodies) for i in range(3)]
        high = [max(b["bbox"]["max"][i] for b in bodies) for i in range(3)]
        for what, found, bound in (("from", low, wanted["low"]), ("to", high, wanted["high"])):
            check(all(b is None or abs(a - b) < 1e-4 for a, b in zip(found, bound)),
                  f"its bounds go {what} {found}, not {bound}")

        faces = [face for body in bodies
                 for face in mcp.query(document, {"query": "faces", "body": body["uid"], "geometry": True,
                                                  "most": 100000})
                 if face["surface"] == "cylinder"]
        for diameter, axis, point in wanted["round"]:
            on = any(abs(2 * face["radius"] - diameter) < 1e-6
                     and abs(abs(generator.dot(face["axis"], axis)) - 1) < 1e-9
                     and all(abs(c) < 1e-5 for c in
                             generator.cross([a - b for a, b in zip(face["origin"], point)], axis))
                     for face in faces)
            check(on, f"no round face of {diameter} mm along {axis} through {point}")

        threads = mcp.query(document, {"query": "threads"})
        for designation, points in wanted["tapped"].items():
            found = sorted([round(c, 4) + 0.0 for c in t["start"]] for t in threads if t["designation"] == designation)
            check(found == sorted([float(c) for c in point] for point in points),
                  f"the holes tapped {designation} start at {found}, not {points}")
        # Each is thread data, by its size: how many outside and inside.
        counted = {}
        for t in threads:
            of_size = counted.setdefault((round(t["major_diameter"], 3), round(t["pitch"], 3)), [0, 0])
            of_size[bool(t["internal"])] += 1
        check({size: tuple(n) for size, n in counted.items()} == wanted["threads"]
              and not any(t["modeled"] for t in threads),
              f"its threads (size: outside, inside) are {counted}, not {wanted['threads']}")
        check(bool(threads) == bool(generator.has_thread(entry_of(wanted))),
              f"{len(threads)} threads, has_thread says {generator.has_thread(entry_of(wanted))}")

        uids = {f["name"]: f["uid"] for f in features}
        for one in entry_of(wanted)["frames"]:
            name, origin = f"mount:{one['name']}", list(one["origin"])
            if origin[2] == "L":
                origin[2] = wanted["dimensions"]["length"]
            if name not in uids:
                check(False, f"no frame {name}")
                continue
            datum = mcp.query(document, {"query": "datum", "uid": uids[name]})
            check(all(abs(a - b) < 1e-6 for a, b in zip(datum["origin"] + datum["normal"], origin + one["z"])),
                  f"the frame {name} is at {datum['origin']} along {datum['normal']}, not {origin} along {one['z']}")
    finally:
        mcp.close(document)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--generator", required=True, help="make-profile-library.py")
    parser.add_argument("--work", required=True, help="an empty folder")
    args = parser.parse_args()
    generator = load(os.path.abspath(args.generator))
    failures = []
    drawn = {wanted["dimensions"]["shape"] for wanted in PARTS}
    missing = sorted(set(generator.standard_parts.SHAPES) - drawn)
    if missing:
        failures.append(f"no part here of the kinds {', '.join(missing)}")

    work = os.path.abspath(args.work)
    groups, source = os.path.join(work, "groups"), os.path.join(work, "supplier")
    os.makedirs(groups, exist_ok=True)
    os.makedirs(source, exist_ok=True)
    with open(os.path.join(groups, "kinds.json"), "w", encoding="utf-8") as f:
        json.dump([entry_of(wanted) for wanted in PARTS], f, indent=2)
    # Three libraries made at the same time, a third of the parts each.
    runs = []
    for n in range(3):
        mine, out, scratch = PARTS[n::3], os.path.join(work, f"library{n}"), os.path.join(work, f"work{n}")
        os.makedirs(scratch, exist_ok=True)
        with open(os.path.join(work, f"generator{n}.log"), "wb") as log:
            process = subprocess.Popen(
                [sys.executable, os.path.abspath(args.generator), "--cli", args.cli, "--source", source, "--out", out,
                 "--groups", groups, "--work", scratch, "--no-render", "--only", ",".join(p["id"] for p in mine)],
                stdout=log, stderr=subprocess.STDOUT)
        runs.append((mine, out, process, log.name))
    for mine, out, process, log in runs:
        status = process.wait()
        with open(log, encoding="utf-8", errors="replace") as f:
            text = f.read()
        if status != 0 or "left out" in text or "without a thread feature" in text:
            failures.append(f"the generator (exit {status}):\n{text}")
            continue
        with open(os.path.join(out, "mitcad-library.json"), encoding="utf-8") as f:
            manifest = json.load(f)
        components = {c["id"]: c for c in manifest["components"]}
        mcp = generator.Mcp(args.cli, out)
        try:
            for wanted in mine:
                try:
                    check_part(generator, mcp, wanted, failures)
                except generator.PartError as e:
                    failures.append(f"{wanted['id']}: {e}")
        finally:
            mcp.finish()
        if "kind-bearing" in components:
            bearing = components["kind-bearing"]
            article = {"supplier": "motedis", "part_number": "T-608", "checked": "2026-12-24"}
            if bearing.get("rows") != {"8x22x7": {"supplier_parts": [article]}}:
                failures.append(f"kind-bearing: its rows are {bearing.get('rows')}")
            if [s["id"] for s in manifest.get("suppliers") or []] != ["motedis"]:
                failures.append(f"the library's suppliers are {manifest.get('suppliers')}")
            if bearing.get("standard") != "ISO 15" or "description" in bearing:
                failures.append(f"kind-bearing: {bearing}")
    if failures:
        print(f"profile-library-kinds-test: {len(failures)} failures")
        for text in failures:
            print(f"- {text}")
        sys.exit(1)
    print(f"profile-library-kinds-test: {len(PARTS)} parts of {len(drawn)} kinds")


if __name__ == "__main__":
    main()

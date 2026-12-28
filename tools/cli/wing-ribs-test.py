# SPDX-License-Identifier: MIT
"""The ribs of a Wing Structure (mitcad#7196) with the real kernel.

First tests/wing_ribs.json (distributions, exceptions, leaning ribs, room for
a skin, conforming ribs and both halves on panels with an even chord), then
what it does not have:

- `arc`: ribs and a spar in a wing of a panel with one chord and an outer one
  whose chord goes along an ellipse: flat ribs at even places, conforming
  ones 20 mm thick close to the tip, where the outline bends the most, and
  ribs with room for a skin.

The expected numbers are wing_shapes.py's, from the airfoils' formulas and
docs/wings.md's definitions: a flat rib is the wing's section in its middle
times its thickness, less the ellipses of a round opening that goes through
askew; a conforming one is what lies between its two faces.

  python3 wing-ribs-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math
import os

from reported_designs import check, timed_run
from wing_shapes import NARROWS, Panel, Station, Steps, Wing, askew, check_near, check_sound, naca, run_cases, simpson

HERE = os.path.dirname(os.path.abspath(__file__))


def script(cli, work):
    """tests/wing_ribs.json as it is."""
    done = timed_run("wing_ribs.json", [cli, "run", os.path.join(HERE, "tests", "wing_ribs.json")], cwd=work)
    check(done.returncode == 0, f"wing_ribs.json ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")


def arc(cli, work):
    """300 mm of one chord, then 400 mm from 240 to 90 mm along an ellipse."""
    wing = Wing([Station(240, "2412"), Station(240, "2412"), Station(90, "0010")],
                [Panel(300), Panel(400, 6, 3, NARROWS)])
    s = Steps()
    s.add({"type": "wing", "plane": "xy", "root_chord": 240, "root_profile": naca("2412"), "operation": "new_body",
           "sections": [{"id": "p1", "span": 300, "chord": 240},
                        {"id": "p2", "span": 400, "chord": 90, "sweep_angle": "6 deg", "dihedral_angle": "3 deg",
                         "profile": naca("0010"), "chord_distribution": {"type": "elliptical"}}]})
    s.good("F1")

    # A tube from 40 to 360 mm out in the outer panel, straight between two
    # points in the middle of the wing; its places along the chord are shares
    # of the elliptical chord there.
    ends = [wing.middle(z, 0.30) for z in (340.0, 660.0)]
    long = math.dist(*ends)
    axis = [(b - a) / long for a, b in zip(*ends)]
    s.add({"type": "wing_structure", "source": "F1",
           "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": 100}, "thickness": 2}],
           "spars": [{"id": "s1", "section": {"type": "tube", "diameter": 6, "wall": 1}, "clearance": 0.15,
                      "start": {"panel": "p2", "at_ratio": "10 %", "chord_ratio": "30 %"},
                      "end": {"panel": "p2", "at_ratio": "90 %", "chord_ratio": "30 %"}}]})
    s.good("F2")
    s.volume("F2.b1000", math.pi * (9 - 4) * long, 1e-5)
    s.expect(body="F2.b1000", center=[round((a + b) / 2, 4) for a, b in zip(*ends)], tolerance=0.002)
    # The first and the last rib lie inside the wing, the others about their
    # places.
    ribs = [("1000000", 1), ("1001001", 100), ("1001002", 200), ("1001000", 300),
            ("1002001", 400), ("1002002", 500), ("1002003", 600), ("1000001", 699)]
    for number, z in ribs:
        hole = askew(3.15, axis, 2) if 340 < z < 660 else 0.0
        s.volume(f"F2.b{number}", 2 * (wing.area(z) - hole), 1e-4)
        s.expect(body=f"F2.b{number}", min=[None, None, z - 1], max=[None, None, z + 1], tolerance=1e-5)
        if hole:
            s.query(f"clearance {z}", "minimum_distance", first=[{"body": "F2.b1000"}],
                    second=[{"body": f"F2.b{number}"}])
    s.query("flat", "wing_structure_info", uid="F2")

    # Across 20 mm the chord bends by up to 0.4 mm at 660 mm: a rib with
    # straight sides between its faces would be 0.4 % too small.
    places = (400.0, 500.0, 660.0)
    follows = {"id": "r1", "mode": "conforming", "thickness": 20, "distribution": {"type": "positions", "positions": [
        {"id": f"x{n}", "distance": z} for n, z in enumerate(places, 1)]}}
    s.add({"type": "wing_structure", "source": "F1", "ribs": [follows]})
    s.good("F3")
    for n, z in enumerate(places, 1):
        rib = f"F3.b100001{n}"
        s.volume(rib, simpson(wing.area, z - 10, z + 10, 8), 2e-4)
        for name, where in (("inner", z - 10), ("outer", z + 10)):
            s.expect(query={"query": "faces", "body": rib}, tolerance=1e-4,
                     some={"names": [f"F3:{name}(100001{n})"], "area": round(wing.area(where), 4)})
    s.query("conforming", "wing_structure_info", uid="F3")

    s.add({"type": "wing_structure", "source": "F1", "ribs": [follows],
           "skin": {"upper_allowance": 1.5, "lower_allowance": 1}})
    s.good("F4")
    for n, z in enumerate(places, 1):
        for name in ("upper", "lower"):
            s.query(f"{name} {z}", "minimum_distance", first=[{"body": "F1.b0", "face": f"F1:{name}(p2)"}],
                    second=[{"body": f"F4.b100001{n}", "face": f"F4:{name}(100001{n})"}])
    s.query("skin", "wing_structure_info", uid="F4")
    s.sound("checked", ["F2.b1002002", "F2.b1000001", "F3.b1000013", "F4.b1000013"])

    a = s.run(cli, work, "arc-ribs")
    for name in ("flat", "conforming", "skin"):
        check(a[name]["findings"] == [], f"{name} ribs: {a[name]['findings']}")
    check([(r["at"], len(r["openings"])) for r in a["flat"]["ribs"]]
          == [(z, 1 if 340 < z < 660 else 0) for z in range(0, 701, 100)], f"the ribs: {a['flat']['ribs']}")
    for z in (400, 500, 600):
        check_near(a[f"clearance {z}"]["distance"], 0.15, 1e-4, f"the tube's clearance in the rib at {z} mm")
    for z in places:
        check_near(a[f"upper {z}"]["distance"], 1.5, 0.002, f"the room above the rib at {z} mm")
        check_near(a[f"lower {z}"]["distance"], 1.0, 0.002, f"the room below the rib at {z} mm")
    check_sound(a["checked"], 4, "ribs in an elliptical panel")


CASES = (script, arc)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()

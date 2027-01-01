# SPDX-License-Identifier: MIT
"""Aircraft Load (mitcad#8144) with the real kernel, mesher and solver: a
rectangular half wing held at its root under the air of its aircraft study.

- `half_wing`: what the support holds is the sum of the strips of the
  aircraft study on the modeled half, force and moment, in the solved flight
  and in one of the load's own; the tailplane, which the strength study has no
  body of, gives nothing. Another incidence of the wing puts the results out of
  date, and the next solve calculates the aircraft study first. Then the wing
  is made of a Wing Structure and the study linked to it: its spar alone holds
  the same force and moment as the whole wing did. A range over the load's
  angle from the command line has the lift of each angle.

  python3 simulation-aircraft-load-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os

from reported_designs import check, timed_run
from wing_shapes import Steps, check_near, naca, run_cases

AIR, SOLID, SPAR = "Aircraft1", "Solid", "Spar"
# One half: 500 mm of a chord of 120 mm along -Y, the nose to -X and up to +Z.
PLANE = {"origin": [0, 0, 0], "normal": [0, -1, 0], "x_axis": [1, 0, 0]}
OWN = {"speed": 12, "angle": 1}
CASES = ("Solved", "Own")
# What the ticket asks: 0.1 % of the sum.
WITHIN = 1e-3


def surfaces(link):
    return {"surfaces": [{"name": "Wing", "role": "wing", "wing": link, "mirror": True},
                         {"name": "Tailplane", "role": "tailplane", "wing": "F2"}],
            "speed": 10, "mass": 0.3, "center_of_gravity": [10, 0, 0]}


def strength(s, name, body, face, size):
    s.cmd("add_simulation_study", name=name, bodies=[body], materials=[{"body": body, "material": "stiff"}],
          supports=[{"name": "Root", "faces": [face], "type": "fixed"}],
          loads=[{"name": "Solved", "type": "aircraft", "study": AIR},
                 {"name": "Own", "type": "aircraft", "study": AIR, **OWN}],
          load_cases=[{"name": case, "loads": [[case, 1]]} for case in CASES],
          mesh={"max_size": size, "min_size": size / 4, "curvature": 1})


def look(s, key, study):
    """The strength study's results and the aircraft study's strips in the
    flights of its two loads."""
    s.query(f"{key} results", "simulation_results", study=study)
    s.query(f"{key} Solved", "simulation_air_forces", study=AIR)
    s.query(f"{key} Own", "simulation_air_forces", study=AIR, **OWN)


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def strips_sum(air):
    """The force (N) and its moment about the origin (N mm) of the strips on the
    modeled half of the wing."""
    rows = [row for row in air["strips"] if row["surface"] == "Wing" and row["at"][1] < 0]
    count = sum(row["surface"] == "Wing" for row in air["strips"])
    check(rows and 2 * len(rows) == count, f"{len(rows)} strips of {count} on the modeled half")
    force, moment = [0.0] * 3, [0.0] * 3
    for row in rows:
        arm = cross(row["at"], row["force"])
        for k in range(3):
            force[k] += row["force"][k]
            moment[k] += arm[k] + 1000 * row["turning"][k]
    return force, moment


def check_opposite(held, wanted, what):
    """The support holds against `wanted`, within a share of its size."""
    check_near(math.dist(held, [-v for v in wanted]) / math.hypot(*wanted), 0.0, WITHIN,
               f"{what}: held {held} against {wanted}")


def check_held(answers, key):
    """The supports hold the strips' sums; gives them by the load case."""
    results, found = answers[f"{key} results"], {}
    check(results["current"], f"{key}: the results are out of date")
    for case in CASES:
        held = next(c for c in results["cases"] if c["name"] == case)["reactions_sum"]
        force, moment = strips_sum(answers[f"{key} {case}"])
        check(force[2] > 0.5, f"{key}, {case}: the wing's half lifts {force[2]} N")
        check_opposite(held["force"], force, f"{key}, {case}: the force")
        check_opposite(held["moment"], moment, f"{key}, {case}: the moment")
        load = next(a for a in results["air_loads"] if a["load"] == case)
        check(load["surfaces"] == ["Wing"], f"{key}, {case}: the surfaces {load['surfaces']}")
        found[case] = held
    return found


def half_wing(cli, work):
    s = Steps()
    s.add({"type": "wing", "plane": PLANE, "root_chord": 120, "incidence_angle": "Incidence = 2 deg",
           "root_profile": naca("3410"), "symmetry": "half", "operation": "new_body",
           "sections": [{"id": "p1", "span": 500, "chord": 120, "profile": naca("3410")}]})
    s.add({"type": "wing", "plane": PLANE, "center": [430, 0], "root_chord": 75, "root_profile": naca("0008"),
           "symmetry": "both", "operation": "new_body",
           "sections": [{"id": "p1", "span": 170, "chord": 75, "profile": naca("0008")}]})
    s.good("F1")
    s.good("F2")
    s.cmd("create_material", id="stiff", name="Stiff", density=0.2, **{"class": "plastic"},
          properties={"youngs_modulus": 5000, "poissons_ratio": 0.3})
    s.cmd("add_simulation_study", name=AIR, kind="aerodynamics", bodies=["F1.b0", "F2.b0"],
          aerodynamics=surfaces("F1"))
    strength(s, SOLID, "F1.b0", "F1:root", 20)
    s.query("check", "simulation_check", study=SOLID)
    # The aircraft study is not solved: this solve calculates it first.
    s.cmd("solve_simulation_study", name=SOLID)
    look(s, "first", SOLID)
    s.cmd("set_parameter", name="Incidence", expression="4 deg")
    s.query("turned", "simulation_results", study=SOLID)
    s.cmd("solve_simulation_study", name=SOLID)
    look(s, "again", SOLID)
    # The same wing made of a structure of one spar.
    s.add({"type": "wing_structure", "source": "F1", "ribs": [],
           "spars": [{"id": "s1", "section": {"type": "rectangle", "width": 8, "height": 8},
                      "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": "30 %"},
                      "end": {"panel": "p1", "at_ratio": 1, "chord_ratio": "30 %"}, "clearance": 0.1}]})
    s.good("F3")
    s.cmd("edit_simulation_study", name=AIR, aerodynamics=surfaces("F3"))
    strength(s, SPAR, "F3.b1000", "F3:start(1000)", 8)
    s.cmd("solve_simulation_study", name=SPAR)
    look(s, "spar", SPAR)
    for angle in (0, 3):
        s.query(f"at {angle}", "simulation_air_forces", study=AIR, angle=angle)
    design = os.path.join(work, "aircraft-load.mitcad")
    answers = s.run(cli, work, "half-wing", save=design)

    check(answers["check"]["ready"], f"the study is not ready: {answers['check']['problems']}")
    first = check_held(answers, "first")
    check(not answers["turned"]["current"], "another incidence leaves the results current")
    again = check_held(answers, "again")
    check(again["Own"]["force"][2] < 1.1 * first["Own"]["force"][2] < 0,
          f"2 degrees more lift no more: {first['Own']} and {again['Own']}")
    alone = check_held(answers, "spar")
    for case in CASES:
        for key in ("force", "moment"):
            check_opposite(alone[case][key], [-v for v in again[case][key]], f"the spar alone, {case}: the {key}")

    done = timed_run("range", [cli, "simulate", design, SPAR, "--range", "Solved.angle=0:3:2"], cwd=work)
    if done.returncode != 0:
        raise RuntimeError(f"range ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
    table = json.loads(done.stdout)
    check([row["failure"] for row in table["rows"]] == [None, None], f"the range's rows: {table['rows']}")
    lifts = next(n["values"] for n in table["numbers"] if n["name"] == "Solved.lift")
    for angle, lift in zip((0, 3), lifts):
        wanted = answers[f"at {angle}"]["forces"]["lift"]
        check_near(lift, wanted, WITHIN * abs(wanted), f"the lift at {angle} degrees in the range")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one")
    run_cases((half_wing,), parser.parse_args())


if __name__ == "__main__":
    main()

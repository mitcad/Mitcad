# SPDX-License-Identifier: MIT
"""Shell on the reporter's planter (mitcad#7190, MitCad Cloud report #2555;
the design is never committed), with the real kernel.

The design lies in `cloud-2555/` under MITCAD_MITCAD_REPORTED, found by its
content id. Its body F2.b0 is a cylinder whose side is six rows of hollows cut
with balls, 14 round it, scaled 1, 1.35 and 1.35 (Scale1: B-spline faces),
then all its 252 edges rounded 1 mm (Fillet1: the ridges between the hollows
and the edges of the top and the bottom), 506 faces. The report's Shell was
tried after Fillet1: the top removed, 2 mm inside, Sharp; a 4 mm floor was
asked for. What the design holds after Fillet1 is left out: a copy of the file
is opened with its timeline marker where the shell goes, so that nothing past
it is computed.

`--part rounded`, the shell after Fillet1, Tangent Chain off: one valid solid,
its wall's volume (WALL), with the warning that the 1 mm roundings close up in
the 2 mm wall.
`--part refused`, the shells after Fillet1 that cannot be built:
- Tangent Chain on (the panel's default): the roundings join the top to most
  other faces, and the shell is refused in words that name Tangent Chain, sooner
  than Fillet1 took in the same run (it ran for minutes, with no words);
- the bottom at its own 4 mm, Tangent Chain off: refused, the words saying
  that it meets faces of another thickness smoothly.
`--part sharp`, the shell between Scale1 and Fillet1:
- the bottom at its own 4 mm: one valid solid, its wall's volume.

Skipped when the folder or the design is not there.

  python3 shell-honeycomb-planter-reported-test.py --cli <mitcad-cli> --work <folder> --part rounded|refused|sharp
"""

import argparse
import json
import os
import re

from reported_designs import check, feature, find_design, load, timed_run

FOLDER = "cloud-2555"
DESIGN_IDS = ("c9613b82",)
SKIP = "shell honeycomb planter reported: skipped"

BODY = "F2.b0"
TOP = "F2:end(r{c2})"
BOTTOM = "F2:start(r{c2})"
FILLET = "F18"
CHAINED = "F900"
FLOOR = "F901"
SHELL = "F902"

# The warning of a shell whose wall is thicker than the body's roundings
# (`note_missing_walls`, geometry/src/shell_cavity.cpp).
CLOSES_UP = "closes up at this wall thickness"

# The lines of standard error printed as they come: the shell's whole trace (which
# faces the chain left, why each way failed, the kernel's steps) and each
# feature's evaluation.
ECHOED = ("shell trace: ", "Timing evaluate ")
EVALUATED = re.compile(r"^Timing evaluate (\S+) .*: ([0-9.]+) ms$")


def shell(**more):
    return {"type": "shell", "body": BODY, "faces": [TOP], "inside": 2.0, "rounded": False,
            "tangent_chain": False, **more}


def rolled_back(work, design, after):
    """A copy of the design with its timeline marker right after `after`."""
    saved = load(design)
    names = [f.get("name") for f in saved["features"]]
    feature(saved, after)
    saved["marker"] = names.index(after) + 1
    path = os.path.join(work, f"after-{after}.mitcad")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(saved, f)
    return path


def run_steps(cli, work, case, design, steps, queries):
    """The script run on the design with the shell's trace on: the queries'
    answers and how long each feature took, in seconds. A failure prints what
    the command said, so that the check's log names the step that failed. The shell's
    trace and the features are printed as they come: a run that is killed shows
    where it was."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{case}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        answers.append(os.path.join(work, f"{case}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    done = timed_run(case, arguments, env=dict(os.environ, MITCAD_SHELL_TRACE="1"), echo=ECHOED)
    said = "".join(line for line in done.stderr.splitlines(keepends=True) if not line.startswith(ECHOED))
    check(done.returncode == 0,
          f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout[-3000:]}{said[-3000:]}")
    seconds = {}
    for line in done.timing.splitlines():
        m = EVALUATED.match(line)
        if m:
            seconds[m.group(1)] = max(seconds.get(m.group(1), 0.0), float(m.group(2)) / 1000.0)
    return [load(answer) for answer in answers], seconds


def check_wall(answers, what):
    checked, bodies = answers
    results = checked.get("bodies") or []
    check(len(results) == 1 and results[0].get("kind") == "solid" and results[0].get("valid"),
          f"{what}: not one valid solid: {json.dumps(checked)[:600]}")
    volume = next((b.get("volume") for b in bodies or [] if b.get("uid") == BODY), None)
    check(volume is not None, f"{what}: no volume of the body")
    print(f"   {what}: volume {volume:.3f} mm3")
    low, high = WALL[what]
    check(low <= volume <= high, f"{what}: the wall's volume {volume:.3f} is not between {low} and {high}")


# The walls' volumes, mm3. Integrated without the geometry kernel (the points of the
# body at least 2 mm from every ellipsoid, and 4 mm above its bottom): 154018 and
# 172567 for the sharp body within some 150; the roundings take about 400 off.
WALL = {"rounded": (153300.0, 153950.0), "sharp": (172200.0, 172950.0)}

QUERIES = [{"query": "check_geometry", "bodies": [BODY], "intersections": False},
           {"query": "bodies", "volumes": True}]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=("rounded", "refused", "sharp"))
    options = parser.parse_args()
    work = os.path.join(os.path.abspath(options.work), options.part)
    design = find_design(work, FOLDER, SKIP, ids=DESIGN_IDS)
    if design is None:
        return
    floor = [{"faces": [BOTTOM], "inside": 4.0}]

    if options.part == "sharp":
        steps = [{"cmd": "add_feature", "uid": SHELL, "def": shell(face_thicknesses=floor)},
                 {"expect": {"feature": SHELL, "status": "ok"}}]
        answers, _ = run_steps(options.cli, work, "sharp", rolled_back(work, design, "Scale1"), steps, QUERIES)
        check_wall(answers, "sharp")
        print("ok   before its edges are rounded the planter shells 2 mm with a floor of 4 mm")
        return

    if options.part == "rounded":
        steps = [{"expect": {"feature": FILLET, "status": "ok"}},
                 {"cmd": "add_feature", "uid": SHELL, "def": shell()},
                 {"expect": {"feature": SHELL, "status": "warning", "error_contains": CLOSES_UP}}]
        answers, _ = run_steps(options.cli, work, "rounded", rolled_back(work, design, "Fillet1"), steps,
                               QUERIES + [{"query": "feature", "uid": SHELL}])
        for warning in answers[-1].get("warnings") or []:
            print(f"   rounded: warning: {warning}")
        check_wall(answers[:-1], "rounded")
        print("ok   the planter with rounded edges shells 2 mm")
        return

    steps = [
        {"expect": {"feature": FILLET, "status": "ok"}},
        {"cmd": "add_feature", "uid": CHAINED, "def": shell(tangent_chain=True)},
        {"expect": {"feature": CHAINED, "status": "error", "error_contains": "Tangent Chain"}},
        {"cmd": "suppress_feature", "uid": CHAINED, "suppressed": True},
        {"cmd": "add_feature", "uid": FLOOR, "def": shell(face_thicknesses=floor)},
        {"expect": {"feature": FLOOR, "status": "error",
                    "error_contains": "meets a face of another thickness smoothly"}},
        {"cmd": "suppress_feature", "uid": FLOOR, "suppressed": True},
    ]
    _, seconds = run_steps(options.cli, work, "refused", rolled_back(work, design, "Fillet1"), steps, [])
    for uid in (CHAINED, FLOOR):
        check(seconds[uid] < seconds[FILLET],
              f"the refusal of {uid} took {seconds[uid]:.1f} s, longer than Fillet1's {seconds[FILLET]:.1f} s")
    print("ok   with Tangent Chain on, or with a floor of its own thickness, the planter with rounded edges is "
          "refused in words at once")


if __name__ == "__main__":
    main()

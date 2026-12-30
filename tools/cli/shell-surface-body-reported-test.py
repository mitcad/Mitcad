# SPDX-License-Identifier: MIT
"""Shell of a reporter's body stitched from surfaces (mitcad#6761, GitHub
mitcad/Mitcad#1939: "Shell completed but inside faces are messed up without
warning"; the design is never committed), with the real kernel.

The design is the reporter's `.mitcad` in the report's zip in `github-1939/`
under MITCAD_MITCAD_REPORTED, found by its content id or its zip's. Its body
F2.b0 is a solid of plates, blends, boundary surfaces and a neck, stitched
and closed by patches; Shell1 (F30) removes the patch over the neck, Inside,
Sharp, Tangent Chain on, and its thickness is the parameter d23. The
reporter had it at 1, 3 and 2 mm: each time it was built and kept without a
warning, with inside faces that the 3D view could not draw.

One case a run (`--wall`, `--rounded` for the other shell type): the design
with that thickness and the marker right after Shell1 is opened, so that the
shell is built once. Shell1 is built (mitcad#7333, both types): one valid
solid on which Check Geometry finds no faces crossing each other (and could
finish looking), every face of it one the 3D view can draw, so without the
warning of faces that cannot be. (A warning that the shell's own check, which
has five seconds, did not finish may stand: Check Geometry looks here.) A
refusal is printed with its notice and fails the test.

What it held before mitcad#7333: the boundary surfaces of the shoulders meet
the plates' half-round tops at an angle that fades out where the corner's
blend begins, over the last 0.19 mm turned round by the stitching's
tolerance. The kernel lost the section of the two offsets there: Sharp, edges
up to 4.4 mm off their curves and faces without triangles; Rounded, no closed
offset at all.

What Check Geometry finds on a built wall, the lines of the shell's trace
that say which faces cross or cannot be drawn and why a way failed, and the
names of the shapes dumped (the kernel's input for the OCCT lab, in the work
folder; written by its first run only) are printed.

Skipped when the folder or the design is not there.

  python3 shell-surface-body-reported-test.py --cli <mitcad-cli> --work <folder> --wall 1|2|3 [--rounded]
"""

import argparse
import json
import os
import re
import sys

from reported_designs import check, check_ended, feature, find_design, load, timed_run

FOLDER = "github-1939"
# The design's own content id and its zip's.
DESIGN_IDS = ("387f43e4", "6b71b599")
SKIP = "shell surface body reported: skipped"

BODY = "F2.b0"
SHELL = "Shell1"
THICKNESS = "d23"
# The lines of the shell's trace that say what was wrong with a wall.
CAUSES = re.compile(r"shell trace: (the wall's faces: .*|.*(?:failed|raised|refused|invalid|crosses).*)")
MOST_CAUSES = 40
WIDTH = 600  # characters of each
# The warning of a wall with faces that cannot be drawn, one or several.
UNDRAWN = "broken, so "


def prepared(design, work, wall, rounded):
    """The design with Shell1 at `wall` and the marker right after it."""
    data = load(design)
    shell = feature(data, SHELL)
    check(shell.get("inside") == THICKNESS, f"{SHELL}'s thickness is {shell.get('inside')}, not {THICKNESS}")
    if rounded:
        shell["rounded"] = True
    parameters = [p for p in data["parameters"] if p["name"] == THICKNESS]
    check(len(parameters) == 1, f"the design has {len(parameters)} parameters {THICKNESS}, not 1")
    parameters[0]["expression"] = f"{wall} mm"
    parameters[0]["value"] = float(wall)
    data["marker"] = data["features"].index(shell) + 1
    path = os.path.join(work, "prepared.mitcad")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f)
    return path, shell["uid"]


def main():
    # (Each line as it comes: a run cut by its time limit still shows how
    # far it got.)
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--wall", required=True, type=int, choices=(1, 2, 3))
    parser.add_argument("--rounded", action="store_true")
    args = parser.parse_args()
    reported = find_design(args.work, FOLDER, SKIP, ids=DESIGN_IDS)
    if reported is None:
        return
    case = f"{'Rounded' if args.rounded else 'Sharp'} {args.wall} mm"
    design, uid = prepared(reported, args.work, args.wall, args.rounded)

    script = os.path.join(args.work, "script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#6761: {case}."}], f)
    arguments = [args.cli, "run", script, "--open", design]
    answers = []
    for name, query in (("feature", {"query": "feature", "uid": uid}),
                        ("check", {"query": "check_geometry", "bodies": [BODY], "intersections": True})):
        asked = os.path.join(args.work, f"{name}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        answers.append(os.path.join(args.work, f"{name}-answer.json"))
        # (No answer of an earlier run read as this one's.)
        with open(answers[-1], "w", encoding="utf-8") as f:
            f.write("null\n")
        arguments += ["--query", asked, answers[-1]]
    dump = os.path.join(args.work, "dump")
    os.makedirs(dump, exist_ok=True)
    env = dict(os.environ, MITCAD_SHELL_TRACE="1")
    if not os.listdir(dump):
        env["MITCAD_SHELL_DUMP"] = dump
    done = timed_run(case, arguments, env=env)
    causes = [m.group(1) for m in map(CAUSES.match, done.stderr.splitlines()) if m]
    for line in causes[:MOST_CAUSES]:
        print(f"   {line[:WIDTH]}")
    print(f"   shapes in {dump}: {sorted(os.listdir(dump))[:20]}")
    made, checked = (load(path) for path in answers)
    check(isinstance(made, dict), f"{case}: the feature query answered {json.dumps(made)[:600]} "
                                  f"(exit {done.returncode}): {done.stderr[-1500:]}")

    # (Refused or built, the program ends with 0: a crash is neither.)
    check_ended(case, done.returncode, done.stderr)

    # (Built with warnings is built.)
    if made.get("status") not in ("ok", "warning"):
        notices = [n for n in made.get("notices") or [] if n.get("level") == "error"]
        notice = made.get("error_notice") or (notices[0] if notices else {})
        check(False, f"{case}: refused: {json.dumps(notice or made)[:1500]}")

    check(isinstance(checked, dict) and checked.get("bodies"),
          f"{case}: check_geometry answered {json.dumps(checked)[:600]}")
    body = checked["bodies"][0]
    print(f"   {case}: built; Check Geometry: {json.dumps(body)[:600]}")
    print(f"   {case}: status {made.get('status')}: {json.dumps(made.get('notices'))[:900]}")
    # (Its trace's line where such a wall is kept, and the warning's words.)
    undrawn = [n for n in made.get("notices") or [] if UNDRAWN in (n.get("message") or "")]
    check(not undrawn and "the wall is kept, with faces that cannot be drawn" not in done.stderr,
          f"{case}: faces of the wall cannot be drawn: {json.dumps(undrawn)[:900]}")
    crossing = [f for f in checked.get("findings") or [] if f.get("kind") == "intersecting_faces"]
    for finding in crossing[:20]:
        print(f"   crossing: faces {finding.get('faces')} edges {finding.get('edges')} at {finding.get('at')}")
    check(body.get("kind") == "solid" and body.get("valid"), f"{case}: not one valid solid: {json.dumps(body)[:600]}")
    check(not body.get("intersections_failed"), f"{case}: the check for crossing faces did not finish")
    check(not crossing, f"{case}: a wall was built and kept whose faces cross each other ({len(crossing)} findings)")
    print(f"ok   {case}: one valid solid, every face drawn, none crossing another")


if __name__ == "__main__":
    main()

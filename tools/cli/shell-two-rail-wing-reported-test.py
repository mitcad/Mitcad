# SPDX-License-Identifier: MIT
"""Shell of a reporter's wing section (mitcad#7296, GitHub mitcad/Mitcad#2021:
"It is not possible to create a 2 mm shell oriented inward"; the design is
never committed), with the real kernel.

The design is the reporter's `.mitcad` in the report's zip in `github-2021/`
under MITCAD_MITCAD_REPORTED, found by its content id or its zip's. Its body
F8.b0 is a loft along two rails from a profile of three fitted splines, blunt
at its trailing edge, to one of two, sharp there. The panel ran for 300 s at
2 mm Inside, Sharp, Tangent Chain on, with the blunt end removed, and gave
up; the reporter names 1 and 0.8 mm as failing too. The loft's two narrow
sides along the trailing edge run on smoothly from the large ones at the far
end (geometry.shell_loft_blunt_to_sharp_edge).

The wall asked for is previewed in the reporter's design as the panel
previews it and committed as OK does (no uid given, so that the commit takes
the preview's result; a shell takes most of a minute):
- its preview and its commit are ok, and it is one valid solid, no face
  crossing another;
- its volume lies within VOLUME_BAND of the kept faces' area times the wall;
- every face the body had but the removed one is there with its area, and in
  the removed one's plane only the wall's end is left;
- with --reopen, the saved design opened again has the same body.
Undo then gives the body back as it was. The shell's steps are traced
(MITCAD_SHELL_TRACE).

Skipped when the folder or the design is not there.

  python3 shell-two-rail-wing-reported-test.py --cli <mitcad-cli> --work <folder> --wall <mm> [--reopen]
"""

import argparse
import json
import os
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "github-2021"
# The design's own content id and its zip's.
DESIGN_IDS = ("f1db4a7e", "f2eb6dbf")
SKIP = "shell two-rail wing reported: skipped"

BODY = "F8.b0"
REMOVED = "F8:start(r{c2[c11,c20],c11[c2,c20],c20[c2,c11]})"
NEW = "WingShell"  # the shell's name
VOLUME_BAND = (0.9, 1.01)  # of the kept faces' area times the wall
SAME = 1e-6  # relative: volumes and areas of one body
KEPT = 1e-4  # relative: the outside's areas, whose edges the shell trims
PLANE = 1e-6  # mm, and the normal's components: a face in the plane x = 0 of the removed one


def session(cli, work, case, design, steps, save=None):
    """One mitcad-cli run of `steps`, (label, step) each: the labelled steps'
    answers by their label."""
    script = os.path.join(work, f"{case}-script.json")
    answers = os.path.join(work, f"{case}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([step for _, step in steps], f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(case, arguments, env=dict(os.environ, MITCAD_SHELL_TRACE="1"), echo="shell trace: ")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr[-4000:]}")
    given = load(answers)
    check(len(given) == len(steps), f"{case}: {len(given)} answers to {len(steps)} steps")
    return {label: answer for (label, _), answer in zip(steps, given) if label is not None}


def asked(case, crossings=True):
    """The queries that describe the body after a step, labelled by `case`."""
    return [((case, "valid"), {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": crossings}}),
            ((case, "bodies"), {"query": {"query": "bodies", "volumes": True}}),
            ((case, "faces"), {"query": {"query": "faces", "body": BODY, "geometry": True}})]


def items(answer, key):
    return answer.get(key) or [] if isinstance(answer, dict) else answer or []


def volume_of(case, bodies):
    found = [b.get("volume") for b in items(bodies, "bodies") if b.get("uid") == BODY]
    check(len(found) == 1 and found[0], f"{case}: no volume of {BODY}: {str(bodies)[:400]}")
    return found[0]


def in_opening(face):
    """Whether the face lies in the removed face's plane, x = 0."""
    origin, normal = face.get("origin"), face.get("normal")
    return (face.get("surface") == "plane" and bool(origin) and bool(normal)
            and abs(origin[0]) <= PLANE and max(abs(normal[1]), abs(normal[2])) <= PLANE)


def near(a, b, relative):
    return abs(a - b) <= relative * max(1.0, abs(b))


def check_wall(case, wall, before, answers):
    """The checks of a committed wall (see the top); its volume."""
    valid = items(answers[(case, "valid")], "bodies")
    check(len(valid) == 1 and valid[0].get("kind") == "solid" and valid[0].get("valid")
          and not valid[0].get("intersections_failed"),
          f"{case}: not one valid solid: {str(valid)[:600]}")
    crossing = [f for f in items(answers[(case, "valid")], "findings")
                if f.get("kind") in ("intersecting_faces", "self_intersecting_face")]
    check(not crossing, f"{case}: faces cross: {str(crossing)[:600]}")
    faces = items(answers[(case, "faces")], "faces")
    kept_area = 0.0
    for old in before:
        if REMOVED in old["names"]:
            left = sum(f["area"] for f in faces if in_opening(f))
            check(0.0 < left < 0.5 * old["area"],
                  f"{case}: {left:.3f} mm2 left in the plane of the removed face of {old['area']:.3f}")
            continue
        kept_area += old["area"]
        same = [f["area"] for f in faces if old["names"][0] in (f.get("names") or [])]
        check(any(near(area, old["area"], KEPT) for area in same),
              f"{case}: the outside's face {old['names'][0]} of {old['area']:.4f} mm2 is not there: {same}")
    volume = volume_of(case, answers[(case, "bodies")])
    share = volume / (kept_area * wall)
    print(f"     {case}: volume {volume:.4f} mm3, {share:.4f} of the kept faces' area times the wall, "
          f"{len(faces)} faces")
    check(VOLUME_BAND[0] <= share <= VOLUME_BAND[1],
          f"{case}: the wall's volume is {share:.4f} times the kept faces' area times the wall")
    return volume


def main():
    # (Each line as it comes: a run cut by its time limit still shows how
    # far it got.)
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--wall", type=float, required=True, help="the inside thickness (mm)")
    parser.add_argument("--reopen", action="store_true", help="save the shelled design and open it again")
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=DESIGN_IDS)
    if design is None:
        return

    wall = args.wall
    case = f"{wall:g} mm"
    command = {"cmd": "add_feature", "name": NEW,
               "def": {"type": "shell", "body": BODY, "faces": [REMOVED], "inside": wall,
                       "tangent_chain": True, "rounded": False}}
    body_faces = {"query": {"query": "faces", "body": BODY, "geometry": True}}
    steps = [(("before", "faces"), body_faces), ((case, "preview"), {"preview": command}), (None, command),
             (None, {"expect": {"feature": NEW, "status": "ok"}})] + asked(case)
    saved = os.path.join(args.work, "shelled.mitcad") if args.reopen else None
    if saved is None:
        steps += [(None, {"cmd": "undo"}), (("undone", "faces"), body_faces)]
    answers = session(args.cli, args.work, "shelled", design, steps, save=saved)

    before = items(answers[("before", "faces")], "faces")
    check(len(before) == 6 and sum(REMOVED in f["names"] for f in before) == 1,
          f"the body has not six faces with the picked end: {[f.get('names') for f in before]}")
    shown = [b for b in items(answers[(case, "preview")], "bodies") if b.get("uid") == BODY]
    check(len(shown) == 1 and shown[0].get("changed"), f"{case}: the preview did not change {BODY}: {str(shown)[:400]}")
    volume = check_wall(case, wall, before, answers)
    print(f"ok   {case} Inside, Sharp: previewed and committed, one valid solid, the picked end open")

    if saved is None:
        undone = items(answers[("undone", "faces")], "faces")
        check([f["names"] for f in undone] == [f["names"] for f in before]
              and all(near(f["area"], old["area"], SAME) for f, old in zip(undone, before)),
              f"{case}: undone, the body is not as it was: {[f.get('names') for f in undone]}")
        print("ok   undone, the body is as it was")
        return
    again = session(args.cli, args.work, "reopened", saved,
                    [(None, {"expect": {"feature": NEW, "status": "ok"}})] + asked("reopened", crossings=False))
    volume_again = check_wall("reopened", wall, before, again)
    check(near(volume_again, volume, SAME),
          f"opened again the body has {volume_again} mm3, {volume} before it was saved")
    print("ok   the saved design opened again has the same body")


if __name__ == "__main__":
    main()

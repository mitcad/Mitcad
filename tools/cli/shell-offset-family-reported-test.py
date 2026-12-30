# SPDX-License-Identifier: MIT
"""The Sharp walls of a reporter's combined body that the port patches of the
offsets with sharp joins build (6531 and those after it; mitcad#6531), with
the real kernel. The design is never committed.

The design is `v5` (0274fbc8) of shell-combined-joint-reported-test.py, which
has its Rounded walls: a plate 2 thick lofted to a circle of radius 19.05, a
half ball and a cylinder joined onto it, a tube end extruded from the
cylinder's end. The half ball stands a fraction of a millimetre off the
circle, so the joined body keeps two crescent-shaped slivers of that circle's
flat face, narrower than the wall.

The report's Shell removes the plate's bottom and the tube's round end,
Inside 1 and 2 mm, Sharp, Tangent Chain on. Until port patch 6531 both were
refused; the kernel's Sharp offset of that body closes up since. Each must be
previewed and committed: one valid solid, both openings clear (the faces left
in each removed face's plane hold less than half its area: the wall's end
only), of its volume, with the shell's warnings in words and the faces they
paint (WALLS).

The 2 mm wall, once refused only after some 50 s, is previewed with the
shell's trace on: each step of a second or more is printed, what the kernel's
offsets spent their time on, and which of the cavity's ways was tried on
which faces and why its offset was not used. The bodies the shell gives the
kernel are written into sharp-2-dump of the work folder, for the OCCT lab
(mitcad#6807).

Skipped when the folder or the design is not there.

  python3 shell-offset-family-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import sys

from reported_designs import check, check_ended, find_design, run, timed_run

FOLDER = "cloud-2038"
DESIGN = "0274fbc8"
SKIP = "shell offset family reported: skipped"

BODY = "F30.b0"
NEW = "F900"  # the shell's uid (the design's own end below F120)
TUBE_RADIUS = 19.05
PLATE = "F30:start("
SAME_AREA = 1e-3  # relative
PLANE = 1e-4  # mm: a face in a removed face's plane

# By the wall (mm), the volume (mm3) and the shell's warnings with the faces
# painted. Both walls run past the two crescent slivers only, and are as thick
# as asked everywhere else. (mitcad#6807: until then the 2 mm wall was built
# on the body without the plate's sides too, 13190.123 mm3, and warned that it
# was thinner than 2 mm beside 7 faces, down to 1.08 mm. The volume of the wall
# now is the OCCT lab's, on the bodies the shell gives the kernel: 13144.8 by
# the kernel's adaptive integration, which gives the wall before as MitCad
# does, and 13145.7 on a mesh.)
SLIVERS = ["F99:end(r{c2})#0", "F99:end(r{c2})#1"]
RUNS_PAST = ("the inside of the wall runs past {} faces, which are too small or too tightly curved for it "
             "to follow")
WALLS = {
    1.0: (6747.852, [(RUNS_PAST.format(2), SLIVERS)]),
    2.0: (13144.8, [(RUNS_PAST.format(2), SLIVERS)]),
}
SAME_VOLUME = 1e-3  # relative (the offset of the loft's surface is integrated roughly)
TRACED = 2.0  # mm, the wall previewed with the shell's trace on

# The shell's trace of what it kept (mitcad#6070).
KEPT = re.compile(r"shell trace: kept in this shell: (\d+) bodies without faces \((\d+) asked for again\), "
                  r"(\d+) moved corners \((\d+) asked for again\)")
# The last line the shell's trace writes of each of the kernel's offsets, with
# the steps that took longest.
OFFSET_STEPS = "; its steps by time"
OFFSET_STEPS_WIDTH = 700  # characters of each
# The trace's lines of the cavity's ways (mitcad#6807).
CAVITY_LINE = "shell trace: cavity: "
CAVITY_LINE_WIDTH = 500  # characters of each


def centre(face):
    box = face["bbox"]
    return [0.5 * (box["min"][i] + box["max"][i]) for i in range(3)]


def removed_faces(faces):
    """The plate's bottom and the tube's round end, the planar face of the
    area of a circle of TUBE_RADIUS farthest from it."""
    bottoms = [f for f in faces if any(n.startswith(PLATE) for n in f.get("names") or [])]
    check(len(bottoms) == 1, f"{len(bottoms)} faces named {PLATE}...), not 1: {[f.get('names') for f in bottoms]}")
    disk = math.pi * TUBE_RADIUS * TUBE_RADIUS
    ends = [f for f in faces if f.get("surface") == "plane" and f is not bottoms[0] and f.get("names")
            and abs(f.get("area", 0.0) - disk) <= SAME_AREA * disk]
    check(ends, f"no planar face of {disk:.3f} mm2: "
                f"{[(f.get('surface'), round(f.get('area', 0.0), 3)) for f in faces]}")
    return bottoms[0], max(ends, key=lambda f: math.dist(centre(f), centre(bottoms[0])))


def same_plane(a, b):
    if not all(f.get(key) for f in (a, b) for key in ("normal", "origin")):
        return False
    if sum(x * y for x, y in zip(a["normal"], b["normal"])) < 1.0 - 1e-9:
        return False
    return abs(sum((p - q) * n for p, q, n in zip(a["origin"], b["origin"], a["normal"]))) <= PLANE


def traced_preview(cli, work, design, case, command):
    """`command` previewed with the shell's trace on, its steps of a second or
    more printed (timed_run), the kernel's offsets' (OFFSET_STEPS) and the
    cavity's ways (CAVITY_LINE). The bodies given to the kernel go into
    <case>-dump of the work folder."""
    dump = os.path.join(work, f"{case}-dump")
    os.makedirs(dump, exist_ok=True)
    paths = {name: os.path.join(work, f"{case}-traced-{name}.json") for name in ("script", "asked", "answer")}
    for name, content in (("script", []), ("asked", command), ("answer", None)):
        with open(paths[name], "w", encoding="utf-8") as f:
            json.dump(content, f)
    done = timed_run(f"{case}-traced", [cli, "run", paths["script"], "--open", design, "--preview", paths["asked"],
                                        paths["answer"]], env=dict(os.environ, MITCAD_SHELL_TRACE="1",
                                                                  MITCAD_SHELL_DUMP=dump))
    check_ended(case, done.returncode, f"{done.stdout}{done.stderr}")
    for line in done.stderr.splitlines():
        if OFFSET_STEPS in line:
            print(f"   {line[:OFFSET_STEPS_WIDTH]}")
        elif line.startswith(CAVITY_LINE):
            print(f"   {line[:CAVITY_LINE_WIDTH]}")
    kept = KEPT.search(done.stderr)
    check(kept, f"{case}: the shell's trace does not say what it kept")
    print(f"   {case}: {kept.group(0)}")
    check(int(kept.group(4)) > 0, f"{case}: no moved corner was known when asked for again: {kept.group(0)}")
    with open(paths["answer"], encoding="utf-8") as f:
        return json.load(f)


def committed(cli, work, design, case, command, opened, volume, warnings):
    """The committed shell's checks (see the top); a list of what failed."""
    _, answers = run(cli, work, case, design, [dict(command, uid=NEW)],
                     query=[{"query": "feature", "uid": NEW},
                            {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                            {"query": "bodies", "volumes": True},
                            {"query": "faces", "body": BODY, "geometry": True}])
    feature, checked, bodies, faces = answers
    if not isinstance(feature, dict) or feature.get("status") != "warning":
        return [f"the committed shell's status: {json.dumps(feature)[:600]}"]
    failed = []
    said = [(n.get("message"), sorted(p.get("name") or "" for p in n.get("places") or []))
            for n in feature.get("notices") or []]
    if said != [(words, sorted(names)) for words, names in warnings]:
        failed.append(f"other warnings than before: {json.dumps(said)[:1500]}")
    results = (checked.get("bodies") or []) if isinstance(checked, dict) else []
    if not results or results[0].get("kind") != "solid" or not results[0].get("valid"):
        failed.append(f"not one valid solid: {json.dumps(checked)[:600]}")
    found = next((b.get("volume") for b in bodies or [] if b.get("uid") == BODY), None)
    print(f"   {case}: volume {found}")
    if found is None or abs(found - volume) > SAME_VOLUME * volume:
        failed.append(f"the wall's volume {found} is not {volume:.3f}")
    for face in opened:
        left = sum(f.get("area", 0.0) for f in faces or [] if f.get("surface") == "plane" and same_plane(f, face))
        if left >= 0.5 * face["area"]:
            failed.append(f"the opening of {face['names'][0]} is closed: {left:.3f} of its {face['area']:.3f} mm2 "
                          "left in its plane")
    return failed


def main():
    # (Each line as it comes: a run cut by its time limit still shows how
    # far it got.)
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return

    _, faces = run(args.cli, args.work, "opened", design, [], query={"query": "faces", "body": BODY, "geometry": True})
    check(isinstance(faces, list) and faces, f"the faces query answered {str(faces)[:400]}")
    opened = removed_faces(faces)

    failures = []
    for wall, (volume, warnings) in WALLS.items():
        case = f"sharp-{wall:g}"
        command = {"cmd": "add_feature",
                   "def": {"type": "shell", "body": BODY, "faces": [f["names"][0] for f in opened], "inside": wall,
                           "tangent_chain": True, "rounded": False}}
        if wall == TRACED:
            preview = traced_preview(args.cli, args.work, design, case, command)
        else:
            preview, _ = run(args.cli, args.work, f"{case}-preview", design, [], preview=command)
        if not isinstance(preview, dict) or preview.get("status") != "ok":
            failures.append(f"Sharp {wall:g} mm: refused, but it must build (port patch 6531): "
                            f"{json.dumps(preview)[:900]}")
            continue
        failed = committed(args.cli, args.work, design, case, command, opened, volume, warnings)
        if failed:
            failures.append(f"Sharp {wall:g} mm: " + "; ".join(failed))
        else:
            print(f"ok   Sharp {wall:g} mm: built, one valid solid, both openings clear")
    check(not failures, "\n".join(failures))


if __name__ == "__main__":
    main()

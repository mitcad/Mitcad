# SPDX-License-Identifier: MIT
"""Shell of the reporter's notched cup (mitcad#5467, GitHub mitcad/Mitcad#1750:
"Shelling fails on a cylinder with a cut. Never stops spinning."; the design
is never committed), with the real kernel.

The design is the reporter's `.mitcad` in the report's zip in `github-1750/`
under MITCAD_MITCAD_REPORTED, found by its content id or its zip's. Its one
body, F2.b0, is a cup: a cylinder of radius 65.863 and 109 high with a
pocket of radius 34.613 cut 74 deep from its top, and a V-shaped notch cut
through the cup's wall from z = 42 up through the top (a round of radius
5.9 at its bottom, tangent to the two sides, faces on cylinders of radius
306 and 452 whose axes run along Y as the round's does).

Each case shells the body 2 mm inside, as the Shell command builds it from
its defaults (Tangent Chain on, Sharp) or with Rounded: the top removed,
Sharp and Rounded; the notch's round removed with Tangent Chain (the
removal carried over the two sides), Sharp and Rounded; the round alone
removed, Sharp; closed (the body picked, no face removed), Sharp and
Rounded; the pocket's floor removed, Sharp; the bottom removed, Sharp.
Each is previewed and then committed (added as a feature), one
mitcad-cli run each, and each run must
end within RUN_LIMIT seconds (times MITCAD_TEST_TIME_SCALE); the Sharp
walls that keep the notch's sides took 45 to 75 s before OCCT port patch
5467 (the kernel's offset with sharp joins). A run that
stalls fails the test at once (hang_watch.py, after STALL_LIMIT seconds)
with the shell's steps begun and not ended, the trace's last lines and a
stack sample; the shell's trace is on (MITCAD_SHELL_TRACE) and the kernel's
input is dumped into the case's folder (MITCAD_SHELL_DUMP) for the OCCT lab.

A shell that builds must be one valid solid, its volume between half and
1.3 times the kept faces' area times the wall, and each removed face open
(the faces left on its surface hold less than half its area: the wall's
end only); the committed feature must have built too. Every case must
build (mitcad#6287) but the notch's round removed with Tangent Chain,
Rounded, which may say why not in words (no names, ids or coordinates, no
names of the kernel's classes), in the preview and in the committed feature
alike.

Skipped when the folder or the design is not there.

  python3 shell-notched-cup-reported-test.py --cli <mitcad-cli> --work <folder> [--case <slug>]
"""

import argparse
import json
import os
import re
import sys
import time

import test_time_scale
from hang_watch import watched_run
from reported_designs import check, find_design, load, off_line, run

FOLDER = "github-1750"
# The design's own content id and its zip's.
DESIGN_IDS = ("1f13602c", "d8c2714b")
SKIP = "shell notched cup reported: skipped"

BODY = "F2.b0"
NEW = "F900"  # the shell's uid (the design's own end at F6)
WALL = 2.0
RUN_LIMIT = 30.0  # seconds a run (open, recompute, shell) may take
STALL_LIMIT = 120  # seconds after which a run is stopped as stalled
# (mitcad#5467) Every Sharp wall that keeps the notch's sides took 45 to
# 75 s a run before OCCT port patch 5467 (allowed 240 s then): the
# kernel's offset with sharp joins (13 to 39 s on this 8-face body, a wall
# closed over the opening) and the cavity as long again, refused in words.
# With the patch the kernel's offset ends within a second there, with patch
# 6287 in the wall itself (mitcad#6287), and each case is held to RUN_LIMIT
# like the others.
WALL_BAND = (0.5, 1.3)  # the wall's volume over the kept area times the wall
SAME = 1e-4  # mm: a face on a removed face's surface

# (slug, what, removed, Rounded, Tangent Chain); `removed` names the faces
# picked: "top", "round" (the notch's), "floor" (the pocket's), "bottom" or None
# (closed).
# Each must build but those of MAY_REFUSE: the Sharp walls that keep the
# notch's sides were refused before OCCT port patch 6287 (mitcad#6287).
CASES = [
    ("top-sharp", "the top removed, Sharp", "top", False, True),
    ("top-rounded", "the top removed, Rounded", "top", True, True),
    ("round-chain-sharp", "the notch's round removed with Tangent Chain, Sharp", "round", False, True),
    ("round-chain-rounded", "the notch's round removed with Tangent Chain, Rounded", "round", True, True),
    ("round-alone-sharp", "the notch's round alone removed, Sharp", "round", False, False),
    ("closed-sharp", "closed, Sharp", None, False, True),
    ("closed-rounded", "closed, Rounded", None, True, True),
    ("floor-sharp", "the pocket's floor removed, Sharp", "floor", False, True),
    ("bottom-sharp", "the bottom removed, Sharp", "bottom", False, True),
]

# The cases that may still be refused, in words.
MAY_REFUSE = ("round-chain-rounded",)


def along_y(face):
    axis = face.get("axis") or [0.0, 0.0, 0.0]
    return face.get("surface") == "cylinder" and abs(abs(axis[1]) - 1.0) < 1e-9


def facing_up(face):
    normal = face.get("normal") or [0.0, 0.0, 0.0]
    return face.get("surface") == "plane" and normal[2] > 1.0 - 1e-9


def picked_faces(faces):
    """The top, the pocket's floor, the bottom, the notch's round and its
    two sides."""
    up = sorted((f for f in faces if facing_up(f)), key=lambda f: f["origin"][2])
    check(len(up) == 2, f"{len(up)} planar faces facing up, not 2 (the floor and the top): "
                        f"{[(f.get('names'), f.get('origin')) for f in up]}")
    notch = sorted((f for f in faces if along_y(f)), key=lambda f: f["radius"])
    check(len(notch) == 3, f"{len(notch)} faces on cylinders along Y, not 3 (the notch's round and sides): "
                           f"{[(f.get('names'), f.get('radius')) for f in notch]}")
    down = [f for f in faces if f.get("surface") == "plane" and (f.get("normal") or [0.0] * 3)[2] < -1.0 + 1e-9]
    check(len(down) == 1, f"{len(down)} planar faces facing down, not 1 (the bottom)")
    floor, top = up
    return {"top": top, "floor": floor, "bottom": down[0], "round": notch[0], "sides": notch[1:]}


def same_surface(a, b):
    """Whether faces `a` and `b` lie on one plane (facing the same way) or
    one cylinder."""
    if a.get("surface") != b.get("surface"):
        return False
    if a["surface"] == "plane":
        na, nb = a.get("normal"), b.get("normal")
        if not na or not nb or sum(na[i] * nb[i] for i in range(3)) < 1.0 - 1e-9:
            return False
        return abs(sum((a["origin"][i] - b["origin"][i]) * na[i] for i in range(3))) <= SAME
    if a["surface"] == "cylinder":
        aa, ab = a.get("axis"), b.get("axis")
        if not aa or not ab or abs(sum(aa[i] * ab[i] for i in range(3))) < 1.0 - 1e-9:
            return False
        return abs(a["radius"] - b["radius"]) <= SAME and off_line(b["origin"], a["origin"], aa) <= SAME
    return False


def definition(picked, removed, rounded, chain):
    shell = {"type": "shell", "body": BODY, "inside": WALL, "tangent_chain": chain, "rounded": rounded}
    if removed is not None:
        shell["faces"] = [picked[removed]["names"][0]]
    return shell


def error_notice(preview):
    """A preview's refusal (mitcad#4915: an error among its notices)."""
    return preview.get("error_notice") or next(
        (n for n in preview.get("notices") or [] if n.get("level") == "error"), {})


def in_words(message):
    return bool(message) and not re.search(r"E\{|F\d+[:.]|\d+\.\d{3}|BRep|Standard_|TopoDS|::", message)


def timed_cli(cli, work, design, case, steps, preview=None, queries=(), stall=STALL_LIMIT):
    """mitcad-cli run of `steps` on the design (see the top), watched for a
    stall; the seconds it took, the preview's answer and the queries'."""
    dump = os.path.join(work, f"{case}-dump")
    os.makedirs(dump, exist_ok=True)
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5467: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for key, request in ([("preview", preview)] if preview is not None else []) + \
            [(f"query{i}", q) for i, q in enumerate(queries)]:
        asked = os.path.join(work, f"{case}-{key}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(request, f, indent=1)
        answers.append(os.path.join(work, f"{case}-{key}-answer.json"))
        # (No answer of an earlier run read as this one's.)
        with open(answers[-1], "w", encoding="utf-8") as f:
            f.write("null\n")
        arguments += [f"--{key.rstrip('0123456789')}", asked, answers[-1]]
    env = dict(os.environ, MITCAD_SHELL_TRACE="1", MITCAD_SHELL_DUMP=dump)
    started = time.monotonic()
    done = watched_run(case, arguments, test_time_scale.limit(stall), env=env)
    took = time.monotonic() - started
    read = [load(path) if os.path.exists(path) else None for path in answers]
    return took, done, read


def built_checks(faces, picked, removed, chain, answers):
    """The committed wall's checks (see the top); a list of what failed."""
    feature, checked, bodies, after = answers
    failed = []
    if not isinstance(feature, dict) or feature.get("status") != "ok":
        return [f"the preview built, the committed shell did not: {json.dumps(feature)[:600]}"]
    results = (checked.get("bodies") or []) if isinstance(checked, dict) else []
    if len(results) != 1 or results[0].get("kind") != "solid" or not results[0].get("valid"):
        failed.append(f"not one valid solid: {json.dumps(checked)[:600]}")
    opened = []
    if removed is not None:
        opened = [picked[removed]] + (picked["sides"] if removed == "round" and chain else [])
    kept_area = sum(f.get("area", 0.0) for f in faces) - sum(f["area"] for f in opened)
    volume = next((b.get("volume") for b in bodies or [] if b.get("uid") == BODY), None)
    if volume is None:
        failed.append("no volume of the body")
    else:
        ratio = volume / (kept_area * WALL)
        print(f"   volume {volume:.3f}, {ratio:.3f} times the kept area times the wall")
        if not WALL_BAND[0] <= ratio <= WALL_BAND[1]:
            failed.append(f"the wall's volume {volume:.3f} is {ratio:.3f} times the kept area times the wall")
    for face in opened:
        left = sum(f.get("area", 0.0) for f in after or [] if same_surface(f, face))
        if left >= 0.5 * face["area"]:
            failed.append(f"the opening of {face['names'][0]} is closed: {left:.3f} of its {face['area']:.3f} mm2 "
                          f"left on its surface")
    return failed


def main():
    # (Each line as it comes: a run cut by its time limit still shows how
    # far it got.)
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", choices=[c[0] for c in CASES])
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=DESIGN_IDS)
    if design is None:
        return

    _, faces = run(args.cli, args.work, "opened", design, [],
                   query={"query": "faces", "body": BODY, "geometry": True})
    check(isinstance(faces, list) and faces, f"the faces query answered {str(faces)[:400]}")
    picked = picked_faces(faces)
    print(f"ok   opened: {len(faces)} faces; the top {picked['top']['names'][0]}, the floor "
          f"{picked['floor']['names'][0]}, the notch's round {picked['round']['names'][0]} "
          f"(radius {picked['round']['radius']:.3f})")

    failures = []
    outcomes = []
    for slug, what, removed, rounded, chain in CASES:
        if args.case and args.case != slug:
            continue
        shell = definition(picked, removed, rounded, chain)
        took, _, (preview,) = timed_cli(args.cli, args.work, design, f"{slug}-preview", [],
                                        preview={"cmd": "add_feature", "def": shell}, stall=STALL_LIMIT)
        if not test_time_scale.within(took, RUN_LIMIT, f"{what}: the preview"):
            failures.append(f"{what}: the preview took {took:.1f} s")
        built = isinstance(preview, dict) and preview.get("status") == "ok"
        took, done, answers = timed_cli(
            args.cli, args.work, design, f"{slug}-commit", [{"cmd": "add_feature", "uid": NEW, "def": shell}],
            queries=[{"query": "feature", "uid": NEW},
                     {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                     {"query": "bodies", "volumes": True},
                     {"query": "faces", "body": BODY, "geometry": True}], stall=STALL_LIMIT)
        if not test_time_scale.within(took, RUN_LIMIT, f"{what}: the commit"):
            failures.append(f"{what}: the commit took {took:.1f} s")
        if built:
            if done.returncode != 0:
                failures.append(f"{what}: the commit's run failed ({done.returncode}): {done.stderr[-800:]}")
                continue
            failed = built_checks(faces, picked, removed, chain, answers)
            if failed:
                failures.append(f"{what}: " + "; ".join(failed))
            else:
                print(f"ok   {what}: built, one valid solid, the removed faces open")
                outcomes.append(f"{what}: built")
            continue
        notice = error_notice(preview) if isinstance(preview, dict) else {}
        message = notice.get("message") or ""
        print(f"   {what}: refused: {message or json.dumps(preview)[:600]}")
        feature = answers[0] if answers else None
        if isinstance(feature, dict) and feature.get("status") == "ok":
            failures.append(f"{what}: the preview refused, the committed shell built")
        elif not in_words(message):
            failures.append(f"{what}: refused without saying why in words: {message or json.dumps(notice)[:800]}")
        elif slug not in MAY_REFUSE:
            failures.append(f"{what}: refused, a wall is expected: {message}")
        else:
            print(f"ok   {what}: not built; refused in words")
            outcomes.append(f"{what}: refused")
    check(not failures, "\n".join(failures))
    print("ok   the reported Shell of the notched cup ends: " + "; ".join(outcomes))


if __name__ == "__main__":
    main()

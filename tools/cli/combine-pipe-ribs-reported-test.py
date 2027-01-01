# SPDX-License-Identifier: MIT
"""Twelve pipe ribs joined to two half-round pipe rails by two Combines, on the
reporter's design (mitcad#8088, MitCad Cloud report 2779; never committed),
with the real kernel.

The design is in `cloud-2779/` under MITCAD_MITCAD_REPORTED, found by its
archive's content id. Combine1 (F10) joins the first rail (F4.b0) with the
twelve ribs, F7.b10 down to F7.b0 and F6.b0; Combine2 (F11) joins the second
rail (F5.b0) with that body. The first and the last rib start and end on the
rails' end faces.

One mitcad-cli run opens the design, evaluates every feature anew, saves it and
asks the same again after each of these; a second opens the saved copy. Each
time: no feature failed, after each Combine its body is the only one left of
those it joins and one valid closed solid, it holds the bodies' volumes but for
what they share where the ribs run into the rails, and its mesh at the view's
deviation and angle (an STL export, which fails on a face it cannot mesh) is
closed. At last the view's own options mesh each joined body of the saved design
(mesh-compare): every face is covered.

Skipped when the folder or the design is not there.

  python3 combine-pipe-ribs-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import collections
import math
import os
import re
import struct
import sys

from reported_designs import check, find_design, load, run, timed_run

FOLDER = "cloud-2779"
ARCHIVE = "a0244696"
SKIP = "combine pipe ribs reported: skipped"

RAILS = ["F4.b0", "F5.b0"]
RIBS = [f"F7.b{k}" for k in range(10, -1, -1)] + ["F6.b0"]
FIRST, SECOND = "F10", "F11"

BODIES = {"query": {"query": "bodies", "properties": True}}
TIMELINE = {"query": {"query": "timeline"}}
# What the bodies share at most (mm3): each of the twelve ribs, of diameter 0.10,
# runs from a rail's path out of the rail, half its diameter of 0.15; twice that
# length is the bound, so that a rib lost, or lost but for its stubs, shows.
MOST_SHARED = 12 * math.pi * 0.05 ** 2 * 0.15
RAIL_RADIUS, RIB_RADIUS = 0.075, 0.05  # mm, of the pipes
# The deviation (mm) and the angle of the view's final tier for bodies this small
# (app/view/ViewTessellation.hpp), and how much of the solid's volume such a mesh
# may miss: a rib is 8 % of the first Combine's body.
VIEW_MESH = {"deviation": 0.01, "angle": math.radians(12)}
MESH_VOLUME = 0.05
# How far a face's triangles may be off its area, as in geometry.combine_pipe_ribs,
# and what no view shows (mm2).
FACE_AREA, LEAST_AREA = 0.1, 1e-5
TRACE_LINES = 200  # of the unions, printed when the test fails


def geometry(*uids):
    return {"query": {"query": "check_geometry", "bodies": list(uids), "intersections": len(uids) == 1}}


def layout(bodies):
    """The paths of the pipes from their volumes and diameters, for a test on
    generated geometry of the same layout: the radii of the rails' half circles,
    the ribs' length, and how far apart the middles of the first and the last
    rib are (the sum of the two radii where the ribs lie in planes through the
    axis)."""
    held = {b["uid"]: b for b in (bodies.get("bodies", []) if isinstance(bodies, dict) else bodies)}
    radii = [held[uid]["volume"] / (math.pi * RAIL_RADIUS) ** 2 for uid in RAILS]
    length = held[RIBS[-1]]["volume"] / (math.pi * RIB_RADIUS ** 2)
    middles = {uid: held[uid]["center"] for uid in RIBS if held[uid].get("center")}
    across = math.dist(middles[RIBS[0]], middles[RIBS[-1]]) if len(middles) == len(RIBS) else math.nan
    return f"R {radii[0]:.7g} {radii[1]:.7g} L {length:.7g} across {across:.7g}", middles, length


def in_short(answer, middles, length):
    """The findings that are no warnings: of each the kind's initials, the
    diagonal of its box (mm), the rib whose middle is nearest and how much
    farther than half the rib's length it is from there; then the names of the
    edges and faces they are about."""
    found = [f for f in answer.get("findings") or [] if f.get("severity") != "warning"]
    places, names = [], []
    for f in found:
        size = math.dist(f["min"], f["max"]) if f.get("min") and f.get("max") else 0.0
        near = min(((math.dist(f["at"], middle), uid) for uid, middle in middles.items() if f.get("at")), default=None)
        places.append("".join(word[0] for word in f["kind"].split("_")) + f" {size:.4f}"
                      + (f" {near[1]}{near[0] - length / 2:+.4f}" if near else ""))
        names += [n for n in (f.get("edges") or []) + (f.get("faces") or []) if n not in names]
    return ", ".join(places) + (": " + " ".join(names) if names else "")


def ways(trace):
    """How the last unions of the trace were taken: exact, as made, or the fuzzy
    value; `unmerged` where the union with its faces merged was not taken."""
    found = re.findall(r"the (exact) union is taken|the exact union stands (as made)|the union at fuzzy (\S+) is taken"
                       r"|(unmerged|the merged union is not taken)", trace)
    return ",".join(next(w for w in way if w).replace("the merged union is not taken", "unmerged") for way in found[-6:])


def volumes(answer):
    listed = answer.get("bodies", []) if isinstance(answer, dict) else answer
    return {b["uid"]: b.get("volume") for b in listed}


def mesh_name(work, case, combine):
    return os.path.join(work, f"{case}-{combine}.stl")


def check_mesh(path, volume):
    """What is wrong with the mesh of a solid of `volume` in the binary STL file
    `path`, or None: a face left out or covered in part leaves edges that no
    triangle of a neighbour meets the other way round."""
    with open(path, "rb") as f:
        data = f.read()
    count = struct.unpack_from("<I", data, 80)[0] if len(data) >= 84 else 0
    if count == 0 or len(data) != 84 + 50 * count:
        return f"{len(data)} bytes are no binary STL file with triangles"
    met, held = collections.Counter(), 0.0
    for values in struct.iter_unpack("<12fH", data[84:]):
        a, b, c = values[3:6], values[6:9], values[9:12]
        for start, end in ((a, b), (b, c), (c, a)):
            if start != end:  # (else collapsed in the file's floats)
                met[(start, end) if start < end else (end, start)] += 1 if start < end else -1
        held += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                 + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    bare = [edge for edge, n in met.items() if n != 0]
    if bare or abs(held - volume) > MESH_VOLUME * volume:
        return (f"its mesh of {count} triangles has {len(bare)} edges without a neighbour {bare[:3]} "
                f"and holds {held:.6f} mm3 of {volume:.6f}")
    return None


def check_view(cli, work, combine, uid, design):
    """What is wrong with the body's mesh made with the options of the view's
    final tier (mesh-compare's variant "checked") on opening `design`."""
    report = os.path.join(work, f"view-{combine}.json")
    done = timed_run(f"view {combine}", [cli, "mesh-compare", design, "--a", "checked", "--report", report])
    check(done.returncode == 0, f"mesh-compare after {combine} failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    answer = load(report)
    if uid not in answer["bodies"]:
        return [f"view: {uid} is not among the bodies {answer['bodies']} after {combine}"]
    body = answer["bodies"].index(uid)
    faces = [face for face in (dict(zip(answer["columns"], row)) for row in answer["faces"]) if face["body"] == body]
    bad = [f"face {f['face']} ({f['surface']}): {f['area_a']:.6f} of {f['area']:.6f} mm2" for f in faces
           if not f["triangulated_a"] or abs(f["area_a"] - f["area"]) > FACE_AREA * f["area"] + LEAST_AREA]
    if bad or not faces:
        return [f"view: after {combine} {len(bad)} of {len(faces)} faces of {uid} are not covered: {'; '.join(bad[:8])}"]
    print(f"view: after {combine} each of the {len(faces)} faces of {uid} is covered")
    return []


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0
    stored = load(design)
    order = [f["uid"] for f in stored["features"]]

    def at(uid, after):
        return {"cmd": "set_marker", "position": order.index(uid) + (1 if after else 0)}

    def asked(case):
        def mesh(combine, uid):
            path = mesh_name(work, case, combine)
            if os.path.exists(path):
                os.remove(path)
            return {"cmd": "export", "path": path, "bodies": [uid], "refinement": VIEW_MESH}

        return [TIMELINE, at(FIRST, False), BODIES, geometry(*RAILS, *RIBS),
                at(FIRST, True), BODIES, geometry(RAILS[0]), mesh(FIRST, RAILS[0]),
                at(SECOND, True), BODIES, geometry(RAILS[1]), mesh(SECOND, RAILS[1])]

    saved, saved_first = os.path.join(work, "saved.mitcad"), os.path.join(work, "saved-first.mitcad")
    said = []
    opened, recomputed = asked("opened"), asked("recomputed")
    answers = run(cli, work, "opened", design, opened + [{"cmd": "recompute", "all": True}] + recomputed, save=saved,
                  env={"MITCAD_UNION_TRACE": "1"}, said=said, answers=True)[2]
    rounds = [("opened", answers[:len(opened)]), ("recomputed", answers[len(opened) + 1:])]
    # (Saved once more with the marker after the first Combine, for its body in the view.)
    reopened = asked("reopened")
    rounds.append(("reopened", run(cli, work, "reopened", saved, reopened + [at(FIRST, True)], save=saved_first,
                                   answers=True)[2][:len(reopened)]))
    wrong = []
    for case, (timeline, _, before, _, _, first, first_check, _, _, second, second_check, _) in rounds:
        before, first, second = volumes(before), volumes(first), volumes(second)
        for f in timeline["features"]:
            if f["status"] != "ok" or f.get("notices"):
                wrong.append(f"{case}: {f['uid']} is {f['status']}: {f.get('error')} {f.get('notices')}")
        for uid, found in ((RAILS[0], first_check), (RAILS[1], second_check)):
            body = (found.get("bodies") or [{}])[0]
            bad = [f for f in found.get("findings") or [] if f.get("severity") == "invalid" or f.get("kind") == "opening"]
            if body.get("kind") != "solid" or body.get("valid") is not True or bad:
                wrong.append(f"{case}: {uid} is not one valid closed solid: {body} {str(bad)[:800]}")
        if set(before) - set(first) != set(RIBS) or set(first) - set(second) != {RAILS[0]}:
            wrong.append(f"{case}: the bodies are {sorted(first)} after {FIRST} and {sorted(second)} after {SECOND}")
            continue
        for combine, uid, joined, parts in (
                (FIRST, RAILS[0], first[RAILS[0]], [before[u] for u in [RAILS[0]] + RIBS]),
                (SECOND, RAILS[1], second[RAILS[1]], [first[u] for u in RAILS])):
            shared = sum(parts) - joined
            print(f"{case}: after {combine} {uid} holds {joined:.6f} mm3, {shared:.6f} less than its bodies")
            if not 0.0 < shared < MOST_SHARED:
                wrong.append(f"{case}: {combine} leaves {joined} mm3 of {sum(parts)}, at most {MOST_SHARED} shared")
            fault = check_mesh(mesh_name(work, case, combine), joined)
            if fault:
                wrong.append(f"{case}: after {combine} {uid} is not covered by its mesh: {fault}")
        kept = [uid for uid in second if uid not in RAILS and abs((second[uid] or 0.0) - (before[uid] or 0.0)) > 1e-9]
        if kept:
            wrong.append(f"{case}: the Combines changed {kept}, which they do not join")
    wrong += check_view(cli, work, FIRST, RAILS[0], saved_first) + check_view(cli, work, SECOND, RAILS[1], saved)
    if wrong:
        # (The start of the message is what a reader of the failure sees first.)
        case, answers_then = next(((c, a) for c, a in rounds if any(w.startswith(f"{c}:") for w in wrong)), rounds[0])
        made, middles, length = layout(answers_then[2])
        after = " / ".join(f"{uid} {in_short(answers_then[k], middles, length) or 'sound'}"
                           for uid, k in ((RAILS[0], 6), (RAILS[1], 10)))
        wrong.insert(0, f"{case}: {made}; {after}; unions {ways(said[0])}")
        for line in [t for t in said[0].splitlines() if t.startswith(("union-trace", "Timing evaluate"))][:TRACE_LINES]:
            print(f"  {line[:300]}")
    check(not wrong, "\n".join(wrong))
    print(f"ok   {FIRST} and {SECOND} each leave one valid closed solid with every rib in it and a whole mesh")
    return 0


if __name__ == "__main__":
    sys.exit(main())

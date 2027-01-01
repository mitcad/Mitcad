# SPDX-License-Identifier: MIT
"""Radii that narrow along a tapered aileron's face (mitcad#8064, GitHub
mitcad/Mitcad#2131; never committed). Its constant 0.95 mm is in
cli.fillet_face_constant_reported.

The report's archive lies in `github-2131/` under MITCAD_MITCAD_REPORTED, found
by its content id. SplitBody4 of its design leaves the body F42.b1, a thin
wedge. The reporter's Fillet of one face of it was refused, and a second one
of one of its edges with a variable radius too.

The first mitcad-cli run opens the design and evaluates it, its results kept in
a result store; the later runs take them from there and evaluate the fillet
alone. The cases, each the panel's preview, then the same command committed:

- `edge`: the edge alone, Variable from 1.3 to 0.01 mm, as reported, the 0.01
  at the trailing edge, whose bend has a radius of 0.02;
- `face`: the face, Variable from TAPER at a corner of its thick end to the
  other end, the 0.01 at the trailing edge on both sides.

In both the feature is ok, the body is one valid closed solid without crossing faces,
every edge asked for has its rounding, every other body has the volume it had,
and the design saved and opened again, its fillet computed again, has the same
body. Along a taper the area taken from cuts across the edge has to decrease. The
radius at the thin end is read from how far from its corner the rounding ends, the
one at the front from cuts beside it (two walls that lean cut that end, in no arc).

The kernel left the wedge's side face open at the trailing edge: port patches 8519
(one edge) and 8548 (its wide front, and the contour of both edges) repaired it.

Every case runs, also after one that failed. A failed case is
diagnosed (`diagnose`): what the geometry kernel was given and where it stopped.

Skipped when the folder or the design is not there.

  python3 fillet-tapered-face-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import base64
import json
import math
import os
import re
import shutil
import sys
import zlib

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "github-2131"
ARCHIVE = "25c0c5d8"
SKIP = "fillet tapered face reported: skipped"

BODY = "F42.b1"
FACE = "F24:split(F24:side(c17))#9#1#2"
EDGE = "E{F23:side(c18)#1#9#0#1|F24:split(F24:side(c17))#9#1#2}"
FILLET = "F8064"
EDGE_RADII = (1.3, 0.01)
TAPER = (0.95, 0.01)  # (the outline bends with 0.02 at the thin end)
CASES = ("edge", "face")
DIAGNOSED = "F9000"  # the fillet's feature in a diagnosis
# The kernel's lines of a diagnosis: its trace, its tries, the files of its
# builds and the ways an edge can end where it runs on.
TOLD = ("dressup-trace:", "dressup-tries:", "dressup-dump:", "runout:", "fillet ")
TOLD_LINES = 240  # printed of one case at most
WALK_LINES = 80  # and of the kernel's walk ("fillet walk: ...") at its first builds, and at its last
TOLD_WIDTH = 420
SHOWN_WIDTH = 280  # of a line a failed test is shown with
# What a case's line says, each by the last such line: where the sides of the
# face rounded apart stopped, why a flat end was not built, the corner.
SHOWN = ("sides rounded apart: rejected", "alone:", "flat end:", "the kernel's message")
TRACE = {"MITCAD_DRESSUP_TRACE": "contours", "MITCAD_DRESSUP_TRIES": "1", "MITCAD_DEBUG_RUNOUT": "1",
         "MITCAD_TRACE_FILLET_WALK": "1"}
BODY_TEXT = 120000  # characters of the body printed at most, packed
SAME = 1e-6  # relative: volumes of one body
AT = 1e-6  # mm: two ends at one corner
ENDS = 2e-3  # mm: a radius at an end of a taper
CUTS = (0.1, 0.3, 0.5, 0.7, 0.9)  # of an edge's length: where a taper is cut across
# And where the radius it starts with is measured: clear of the walls at that end, and on
# the face of the short sides' roundings too, which reach 0.95 mm in.
FRONT = {"edge": (0.01, 0.02), "face": (0.05, 0.1)}
ARC = 0.5  # radians: a cut across a rounding turns by more, a side it runs along by less


def items(answer, key):
    return answer.get(key) or [] if isinstance(answer, dict) else answer or []


def session(cli, work, name, design, steps, save=None, env=None):
    """One mitcad-cli run: its steps' answers, None where it failed (its last
    lines are printed), and its whole standard error."""
    script = os.path.join(work, f"{name}-script.json")
    answers = os.path.join(work, f"{name}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers,
                 "--result-store", os.path.join(work, "store"), "--persist-min-ms", "0"]
    if save is not None:
        arguments += ["--save", save]
    done = timed_run(name, arguments, env=dict(os.environ, **(env or {})))
    for line in done.stdout.splitlines():
        if line.startswith("Result store:"):
            print(f"  {line}")
    if done.returncode != 0:
        print("\n".join(line for line in (done.stdout + done.stderr).splitlines()[-30:] if not line.startswith(TOLD)))
        return None, done.stdout + done.timing
    return load(answers), done.timing


def near(a, b, limit):
    return math.dist(a, b) <= limit


def ends(edge):
    where = edge.get("geometry") or edge
    return where["start"], where["end"]


def corners(edges):
    """The corners of the face's edges, each its point and the edges there."""
    found = []
    for edge in edges:
        for at in ends(edge):
            for corner in found:
                if near(corner[0], at, AT):
                    corner[1].append(edge)
                    break
            else:
                found.append((at, [edge]))
    return found


def vertex_name(at, edges):
    """The name of the body's vertex at a point: the faces of its edges."""
    faces = set()
    for edge in edges:
        if any(near(end, at, AT) for end in ends(edge)):
            inner = re.fullmatch(r"E\{(.*)\}(#\d+)?", edge["name"])
            check(inner is not None, f"an edge's name reads otherwise: {edge['name']}")
            depth, part = 0, ""
            for c in inner.group(1) + "|":
                if c == "|" and depth == 0:
                    faces.add(part)
                    part = ""
                    continue
                depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0)
                part += c
    return "V{" + "|".join(sorted(faces)) + "}"


def queries():
    return [{"query": {"query": "bodies", "volumes": True}},
            {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": True}},
            {"query": {"query": "faces", "body": BODY, "geometry": True}},
            {"query": {"query": "edges", "body": BODY, "geometry": True}}]


def volumes(answer):
    return {b["uid"]: b.get("volume") for b in items(answer, "bodies")}


def arc_radius(edge):
    """The radius of a rounding's end arc, None for another edge."""
    where = edge.get("geometry") or edge
    return where.get("radius")


def fillet_of(chosen, uid=None):
    """The command that adds the fillet of one set; a preview's has no uid,
    the feature is not made yet."""
    command = {"cmd": "add_feature", "name": uid or FILLET,
               "def": {"type": "fillet", "body": BODY, "rolling_ball_corners": True,
                       "sets": [dict(chosen, tangent_chain=False)]}}
    return dict(command, uid=uid) if uid else command


def reason(said):
    """What a failed mitcad-cli run said last: its own error, or its last line."""
    lines = [line for line in said.splitlines() if line.strip() and not line.startswith(TOLD + ("Timing ",))]
    own = [line for line in lines if line.startswith("mitcad-cli:")]
    return (own or lines or ["it said nothing"])[-1]


class Findings:
    """What failed cases found, printed at the end as lines that begin with
    FAIL: of those the first ten of a test are shown, each cut at 300
    characters, the cases' own three among them. So the shape comes first, as
    many edges and faces to a line as fit, then a line for each case: how far
    its fillet got. The body's faces have short names in them, f1, f2 ..., in
    the order of the `faces` query."""

    def __init__(self, faces):
        self.shape = []
        self.cases = []
        self.faces = {f"f{n}": face for n, face in enumerate(faces, 1)}
        self.names = sorted(((name, short) for short, face in self.faces.items() for name in face.get("names") or []),
                            key=lambda pair: -len(pair[0]))

    def short(self, text):
        for name, short in self.names:
            text = text.replace(name, short)
        return " ".join(text.split())

    def add_case(self, case, state, told):
        """How the case ended and what the kernel said last, by SHOWN."""
        said = []
        for words in SHOWN:
            found = [line for line in told if words in line]
            said += found[-1:]
        warned = state.get("error") or state.get("warnings") or ""
        text = " / ".join([f"{state.get('status')} {str(warned)[:60]}"] + [line.split(": ", 1)[-1] for line in said])
        self.cases.append(self.short(f"{case}: {text}")[:SHOWN_WIDTH])

    def add_shape(self, sides, edges):
        """The picked face's corners with every edge there, and the faces of
        those edges: the shape the kernel had to round. The points are from
        the first corner."""
        origin = corners(sides)[0][0]
        at_corners = [e for e in edges if any(near(end, at, AT) for end in ends(e) for at, _ in corners(sides))]
        entries = []
        for edge in at_corners:
            points = [[p - o for p, o in zip(end, origin)] for end in ends(edge)]
            radius = arc_radius(edge)
            entries.append(f"{self.short(edge['name'])} {edge.get('curve')} {rounded_text(edge.get('length'))} "
                           f"{rounded_text(points)}" + (f" r{rounded_text(radius)}" if radius else ""))
        words = " ".join(self.short(e["name"]) for e in at_corners)
        for short, face in self.faces.items():
            if re.search(rf"\b{short}\b", words):
                where = {**face, **(face.get("geometry") or {})}
                entries.append(f"{short} " + rounded_text([where.get(k) for k in ("surface", "kind", "type", "normal",
                                                                                   "radius") if where.get(k)]))
        line = ""
        for entry in entries:
            if line and len(line) + len(entry) + 2 > SHOWN_WIDTH:
                self.shape.append(line)
                line = ""
            line += ("; " if line else "") + entry
        self.shape.append(line[:SHOWN_WIDTH])

    def show(self):
        # (The cases' lines before the shape's third: at most seven are shown.)
        for line in self.shape[:3] + self.cases + self.shape[3:]:
            print(f"FAIL: {line}")


def rounded_text(value):
    """Numbers in a query's answer with five decimals, as short text."""
    if isinstance(value, float):
        return f"{value:.5f}".rstrip("0").rstrip(".")
    if isinstance(value, dict):
        return ", ".join(f"{k} {rounded_text(v)}" for k, v in value.items())
    if isinstance(value, (list, tuple)):
        return "(" + " ".join(rounded_text(v) for v in value) + ")"
    return str(value)


def diagnose(cli, work, design, case, chosen, findings):
    """The case's fillet once more with the kernel's trace. The whole of what
    was said is kept in `<case>-kernel.txt`, the body and each kernel build
    (`.brep`, with a DRAW script) in `<case>-builds/`; how far it got goes into
    `findings`, which the failed test is shown with."""
    builds = os.path.join(work, f"{case}-builds")
    shutil.rmtree(builds, ignore_errors=True)
    os.makedirs(builds)
    uid = DIAGNOSED
    steps = [{"cmd": "export", "path": os.path.join(builds, "body.brep"), "bodies": [BODY]},
             fillet_of(chosen, uid), {"query": {"query": "feature", "uid": uid}}]
    answers, said = session(cli, work, f"{case}-diagnosis", design, steps, env=dict(
        TRACE, MITCAD_DRESSUP_DUMP=builds, MITCAD_DRESSUP_DUMP_BUILDS="0.000001"))
    told = [line for line in said.splitlines() if line.startswith(TOLD)]
    with open(os.path.join(work, f"{case}-kernel.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(told) + "\n")
    print(f"  {case}: {len(told)} lines of the kernel's trace in {case}-kernel.txt, the builds in {case}-builds/")
    state = answers[2] if answers is not None else {"status": "no diagnosis", "error": reason(said)}
    print(f"  {case}: {state.get('status')}: {state.get('error')} {state.get('warnings')}")
    # (The lines of the fillet itself: the design's own before it are its other features'.)
    begin = next((n for n, line in enumerate(told) if uid in line), 0)
    own = [line for line in told[begin:] if uid in line or not line.startswith("dressup-trace: fillet F")]
    findings.add_case(case, state, own)
    walk = [line for line in own if line.startswith("fillet ")]
    for line in walk if len(walk) <= 2 * WALK_LINES else walk[:WALK_LINES] + ["..."] + walk[-WALK_LINES:]:
        print(f"    {line[:TOLD_WIDTH]}")
    for line in [line for line in own if not line.startswith("fillet ")][-TOLD_LINES:]:
        print(f"    {line[:TOLD_WIDTH]}")


def print_body(work):
    """The body as the kernel has it, packed (zlib, base64), so that the case
    can be built with the kernel alone: once, from the first diagnosis."""
    for case in CASES:
        path = os.path.join(work, f"{case}-builds", "body.brep")
        if os.path.exists(path):
            with open(path, "rb") as f:
                packed = base64.b64encode(zlib.compress(f.read(), 9)).decode("ascii")
            print(f"  the body, packed, {len(packed)} characters:")
            if len(packed) <= BODY_TEXT:
                for at in range(0, len(packed), TOLD_WIDTH):
                    print(f"    body: {packed[at:at + TOLD_WIDTH]}")
            return


def cuts_across(along, places):
    """Section queries of the body at `places` of the way between two points, each
    plane at right angles to the way."""
    a, b = along
    way = [q - p for p, q in zip(a, b)]
    return [{"query": {"query": "section", "bodies": [BODY],
                       "plane": {"origin": [p + t * w for p, w in zip(a, way)], "normal": way}}} for t in places]


def check_taper(case, before, after, from_start):
    """A rounding takes from a cut across its edge an area that grows with its
    radius: along a taper less in each cut than in the one before. Which end of
    an edge the radius starts at is the kernel's choice where no vertex is
    named (`from_start` false)."""
    taken = [old["area"] - new["area"] for old, new in zip(before, after)]
    print(f"  the areas the rounding takes from cuts at {CUTS} of the way: {taken}")
    if not from_start and taken[0] < taken[-1]:
        taken.reverse()
    check(taken[-1] > 0 and all(b < a for a, b in zip(taken, taken[1:])),
          f"{case}: the rounding does not narrow from cut to cut: {taken}")


def check_front(case, before, after, first, last):
    """The radius a taper starts with, from the cuts at FRONT. A circle of radius r
    that rounds the corner of two straight lines takes r * r * k of the area and
    2 * r * k of the outline's length, k by the corner's angle alone: r is twice
    the area over the length, for both sides of the face together as for one. At a
    place t of the way the radius has fallen by no more than t of the whole."""
    for t, old, new in zip(FRONT[case], before, after):
        area, length = old["area"] - new["area"], old["length"] - new["length"]
        check(area > 0 and length > 0, f"{case}: at {t} of the way the rounding takes {area} mm2 and {length} mm")
        r = 2 * area / length
        print(f"  the radius at {t} of the way is {r:.5f} mm")
        check(first - t * (first - last) - ENDS <= r <= first + ENDS,
              f"{case}: at {t} of the way the radius is {r:.5f} mm, the start's is {first}")



def check_body(when, given, before, rounded):
    """The rounded body and the others against `before`, both the answers of
    `queries`: one valid closed solid, a rounding for each edge of `rounded`.
    Gives its volume."""
    valid = items(given[1], "bodies")
    check(len(valid) == 1 and valid[0].get("kind") == "solid" and valid[0].get("valid"),
          f"{when}: not one valid solid: {str(valid)[:600]}")
    crossing = [f for f in items(given[1], "findings")
                if f.get("kind") in ("intersecting_faces", "self_intersecting_face")]
    check(not crossing, f"{when}: faces cross: {str(crossing)[:600]}")
    old, new = volumes(before[0]), volumes(given[0])
    check(old.keys() == new.keys(), f"{when}: the bodies are {sorted(new)}, not {sorted(old)}")
    for uid, volume in old.items():
        if uid != BODY and volume is not None:
            check(abs(new[uid] - volume) <= SAME * max(1.0, abs(volume)), f"{when}: {uid} changed")
    check(new[BODY] < old[BODY], f"{when}: the rounding takes no material: {old[BODY]} to {new[BODY]}")
    names = [n for f in items(given[2], "faces") for n in f.get("names") or []]
    for edge in rounded:
        check(any(n.startswith(f"{FILLET}:fillet({edge['name']})") for n in names),
              f"{when}: {edge['name']} has no rounding")
    return new[BODY]



def check_thin_end(case, edges, far, last):
    """The radius at the thin end. The ball there touches the picked face and the
    wing's side, which stand within 5 degrees of square to each other, as far
    from the corner as its radius: so far from the corner the rounding's own
    corners lie. (One edge's rounding is built on half the wing, and the halves
    joined again: the trailing edge does not stay one edge there.)"""
    ends_near = [(math.dist(end, far), e["name"]) for e in edges for end in ends(e)
                 if near(end, far, 2 * TAPER[0])]
    for away, name in sorted(ends_near):
        print(f"  {away:.5f} mm from the thin end's corner: an end of {name[:TOLD_WIDTH]}")
    away = sorted(d for d, name in ends_near if f"{FILLET}:fillet(" in name)
    check(away, f"{case}: the rounding does not come to the thin end")
    check(all(abs(d - last) <= ENDS for d in away),
          f"{case}: the rounding ends {away} mm from the thin end's corner, not {last}")


def run_case(cli, work, design, case, chosen, rounded, before, along):
    """The case previewed, committed, saved and opened again, cut across at
    places between the two points `along`, before and after."""
    cuts = cuts_across(along, CUTS + FRONT[case])
    n = len(cuts)
    first, last = EDGE_RADII if case == "edge" else TAPER
    saved = os.path.join(work, f"{case}.mitcad")
    built = [{"expect": {"feature": FILLET, "status": "ok"}}] + queries()
    answers, said = session(cli, work, case, design,
                         cuts + [{"preview": fillet_of(chosen)}, fillet_of(chosen, FILLET)] + built + cuts, save=saved)
    if answers is None:
        fail(f"{case}: the fillet is not built: {reason(said)[:200]}")
    shown = [b["uid"] for b in items(answers[n], "bodies") if b.get("changed")]
    check(shown == [BODY], f"{case}: the preview changes {shown}, not {BODY} alone")

    volume = check_body(case, answers[n + 3:], before, rounded)
    old, new = answers[:n], answers[n + 7:]
    check_taper(case, old[:len(CUTS)], new[:len(CUTS)], "start_vertex" in chosen["size"])
    check_front(case, old[len(CUTS):], new[len(CUTS):], first, last)
    check_thin_end(case, items(answers[n + 6], "edges"), along[1], last)
    # The arcs where a rounding ends across its edge. (Its line along a short side of the
    # face is an arc as well, of the side's own bend of some 4 m.)
    radii = sorted({round(r, 4) for e in items(answers[n + 6], "edges") for r in [arc_radius(e)]
                    if r is not None and f"{FILLET}:fillet(" in e["name"] and e["length"] > ARC * r})
    print(f"  the radii of the roundings' round edges: {radii}")
    faces = [(f.get("geometry") or f).get("radius") for f in items(answers[n + 5], "faces")
             if any(name.startswith(f"{FILLET}:fillet(") for name in f.get("names") or [])]
    faces = sorted({round(r, 4) for r in faces if r})
    print(f"  the radii of the roundings' round faces: {faces}")
    check(all(last - ENDS <= r <= first + ENDS for r in radii + faces),
          f"{case}: a radius lies outside {last} to {first} mm: {radii}, faces {faces}")
    # (The result store has the design's own results and not the fillet's, which
    # a script adds: the fillet is computed again.)
    again, _ = session(cli, work, f"{case}-reopened", saved, built)
    check(again is not None, f"{case}: the saved design does not open again with its fillet")
    volume_again = check_body(f"{case}, opened again", again[1:], before, rounded)
    check(abs(volume_again - volume) <= SAME * volume,
          f"{case}: opened again the body has {volume_again} mm3, not {volume}")
    print(f"ok   {case}: previewed, committed and opened again: one valid solid of {volume} mm3")


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return
    shutil.rmtree(os.path.join(work, "store"), ignore_errors=True)

    before, _ = session(args.cli, work, "as-saved", design, queries())
    check(before is not None, "the design as it was saved does not open")
    for face in items(before[2], "faces"):
        print(f"  face {json.dumps(face)[:TOLD_WIDTH]}")
    edges = items(before[3], "edges")
    sides = [e for e in edges if FACE in e["name"]]
    check(len(sides) >= 3, f"the picked face has {len(sides)} edges")
    print(f"the picked face's {len(sides)} edges and their corners:")
    for edge in sides:
        print(f"  {edge['name']}: {edge.get('length')} mm, {edge.get('curve')}, {ends(edge)}")
    for at, _ in corners(sides):
        print(f"  corner {at}: " + "; ".join(f"{e['name']} {e.get('length')} mm" for e in edges
                                              if any(near(end, at, AT) for end in ends(e))))
    reported = [e for e in sides if e["name"] == EDGE]
    check(len(reported) == 1, "the reported edge is not one edge of the face")

    # The thick end: the face's shortest side, one of the two that meet there
    # at an angle (the two long sides run into each other smoothly at the
    # trailing edge). Of its two corners the one with the longer other side; the thin
    # end is the corner farthest from it.
    shortest = min(sides, key=lambda e: e["length"])

    def other_side(at):
        return max((e["length"] for e in sides if e is not shortest and any(near(end, at, AT) for end in ends(e))),
                   default=0.0)

    start = max(ends(shortest), key=other_side)
    far = max((at for at, _ in corners(sides)), key=lambda at: math.dist(at, start))
    name = vertex_name(start, edges)
    print(f"the taper starts at {start}: {name}, and ends at {far}")
    edge_start = max(ends(reported[0]), key=lambda at: math.dist(at, far))

    # Each case's set, the edges it is to round and the way along its taper.
    asked = {
        "edge": ({"edges": [EDGE], "size": {"type": "variable", "start": EDGE_RADII[0], "end": EDGE_RADII[1],
                                            "start_vertex": vertex_name(edge_start, edges)}},
                 reported, (edge_start, far)),
        "face": ({"faces": [FACE], "size": {"type": "variable", "start": TAPER[0], "end": TAPER[1],
                                            "start_vertex": name}}, sides, (start, far))}
    failed = []
    findings = Findings(items(before[2], "faces"))
    for case in CASES:
        chosen, rounded, along = asked[case]
        try:
            run_case(args.cli, work, design, case, chosen, rounded, before, along)
        except SystemExit:
            diagnose(args.cli, work, design, case, chosen, findings)
            failed.append(case)
    if failed:
        print_body(work)
        findings.add_shape(sides, edges)
        findings.show()
    check(not failed, f"not as asked: {', '.join(failed)} (each one's reason and diagnosis are above)")


if __name__ == "__main__":
    main()

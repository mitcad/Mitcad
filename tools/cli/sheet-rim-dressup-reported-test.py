# SPDX-License-Identifier: MIT
"""Chamfer and Fillet on the rim of the refolded sheet part of GitHub
mitcad/Mitcad#1300 (mitcad#3743; never committed).

The report's archive is in `github-1300/` under MITCAD_MITCAD_REPORTED,
found by its content id (or the design in it by its own), copied into the
work folder. The design is a stand bent from one 2 mm sheet (bend radius
4 mm, K 0.44): SheetContour1 (a base, a wall sloping up at 80 degrees, a
panel going back down at 40 degrees to it, a lip), SheetUnfold1, two Sheet
Cuts drawn on the flat pattern and SheetRefold1, then two Corner Rounds.
The first Sheet Cut trims the wall's sides slightly slanted in the flat
pattern (a side that runs at about 1.5 degrees to the bend lines), from
the base's end over the bend below the wall, the wall, the upper bend and
the panel beyond it to the next bend. The two bends' side faces there are
truly free-form: a slanted line wrapped round each bend.

The report: two edges of Body1 picked, the outer rim of the sloping wall
and of its upper bend, Chamfer with Equal Distance 0.5 mm, Tangent Chain
on, Corner Type Chamfer, failed ("the chamfer is wider than the face beside
its edge and would take that face away, but cannot meet the face beyond
it, at its corner with the bevel of 1 more edge: the face beside its edge
is a free-form surface, which cannot be continued past its far edge");
Fillet would not build either. The rim's tangent chain runs from the
base's end over the lower bend, the wall and the upper bend to the panel's
end at the next bend; there the side turns by 1.5 degrees (by 10 at the
base), so the chain stops, while the cap runs on tangentially into the
next bend's cap. The kernel could not end the dressup there, and the
chain end, with two faces beyond it, was no end plane. Now it ends on the
plane through the bend line and the side's edge across the thickness
(dressup.cpp's crease_end, mitcad#3743).

The rim edges are found by their geometry and faces, not by name: the
bend caps' cylinder axis is the sheet's width direction; the picked edges
are those on the + side between the wall's cap (and the upper bend's cap)
on the bend's outer, larger-radius side and a side face; of the two such
pieces each (the second Sheet Cut notches the side near the panel), the
wall's longest and the bend's one meeting it. Each case is the
panel's preview by `mitcad-cli run --preview`, then the same command
committed, saved into the work folder and reopened:

- Chamfer 0.5 mm, Equal Distance, Tangent Chain on, Corner Type Chamfer, the
  two edges (the reported case): ok in the preview, after the commit and
  after save and reopen; every edge of the picked edges' tangent chain is
  gone from the body (bevelled), the body smaller;
- Fillet 0.5 mm constant, Tangent Chain on, the same: likewise;
- Chamfer and Fillet 0.5 mm with Tangent Chain off, the two edges only: ok,
  the two edges gone and every other edge of their tangent chain still
  there (the explicit picks respected), the body smaller;
- Fillet 10 mm on the 2 mm sheet's rim (Tangent Chain on): refused, the
  person's message in words (no names or coordinates) with its places on
  the body (the limiting edge or face).

On a failure the test prints the rim's edges with their faces' surface
types and the whole answer; on a refused preview also the dressup's traces
(the preview run once more with MITCAD_DEBUG_RUNOUT and
MITCAD_TRACE_END_PLANES). Skipped when the folder or the design is not
there.

Each opening of the design recomputes the refolded sheet, so the rim's
queries (faces, edges, tangent chains, the volume) are asked of one
opening, and a reopened design's edges and volume of its reopening
(mitcad#4858: 23 openings one after another took over five minutes).
`--part chain|chamfer-picks|fillet-picks|too-big` (repeatable) runs only
Tangent Chain on, the Chamfer or the Fillet with Tangent Chain off, or the
refused rounding: each is a ctest of its own
(cli.sheet_rim_dressup_reported.<part>; mitcad#4915: the Chamfer and the
Fillet with Tangent Chain off, independent of each other, took up to 327 s
as one). `--part picks` runs both of them. Each mitcad-cli run prints its
time and the features that took a second or more.

  python3 sheet-rim-dressup-reported-test.py --cli <mitcad-cli> --work <folder>
                                             [--part chain|picks|chamfer-picks|fillet-picks|too-big]...
"""

import argparse
import json
import os
import re
import subprocess
import sys

from reported_designs import check, find_design, load, run

FOLDER = "github-1300"
ARCHIVE = "52225cab"  # the reporter's archive
DESIGN = "190663ed"  # the design in it
SKIP = "sheet rim dressup reported: skipped"
BODY = "F3.b0"  # Body1
WALL = "F3:sheet_{side}(3)"  # the sloping wall's caps
BEND = "F3:sheet_bend_{side}(2)"  # the upper bend's caps
SIZE = 0.5  # mm
TOO_BIG = 10.0  # mm, on a 2 mm sheet
# --part (mitcad#4858): Tangent Chain on, Tangent Chain off, the refusal;
# Tangent Chain off's Chamfer and Fillet each alone (mitcad#4915).
PARTS = ("chain", "picks", "too-big", "chamfer-picks", "fillet-picks")

RIM = []  # lines describing the rim, printed on a failure


def explain(message):
    """Fails with the rim's description first."""
    print("The rim on the + side (edge: length, its faces and their surfaces):")
    for line in RIM:
        print("  " + line)
    check(False, message)


def traces(cli, work, case, design):
    """The dressup's traces of the preview `case` (its script and request
    as run() wrote them), run once more with MITCAD_DEBUG_RUNOUT and
    MITCAD_TRACE_END_PLANES set: printed on a refused preview, so that the
    log shows where the dressup gave up."""
    script = os.path.join(work, f"{case}-script.json")
    asked = os.path.join(work, f"{case}-preview.json")
    answer = os.path.join(work, f"{case}-traced-answer.json")
    env = dict(os.environ, MITCAD_DEBUG_RUNOUT="1", MITCAD_TRACE_END_PLANES="1")
    done = subprocess.run([cli, "run", script, "--open", design, "--preview", asked, answer],
                          capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
    lines = [line for line in done.stderr.splitlines() if line.startswith(("runout:", "end planes:"))]
    print(f"The dressup's traces of {case} ({len(lines)} lines):")
    for line in lines[:300]:
        print("  " + line)
    if len(lines) > 300:
        print(f"  ... {len(lines) - 300} more")


def split_edge(name):
    """The two face names of an edge name `E{A|B}` (at the bar outside any
    brackets)."""
    if not (name.startswith("E{") and name.endswith("}")):
        return []
    inner = name[2:-1]
    depth = 0
    for i, c in enumerate(inner):
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "|" and depth == 0:
            return [inner[:i], inner[i + 1:]]
    return []


def base_name(name):
    return name.split("#")[0]


def is_cap(name):
    return re.match(r"^F3:sheet_(bend_)?(front|back)\(\d+\)", name) is not None


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


VOLUMES = {"query": "bodies", "volumes": True}


def rim_of(cli, work, design):
    """The picked edges (the wall's and the upper bend's outer rim on the +
    side), the tangent chain they lie in and the body's volume, asked of
    one opening of the design (mitcad#4858: each opening recomputes the
    refolded sheet)."""
    _, (faces, edges, chains, bodies) = run(cli, work, "rim", design, [], query=[
        {"query": "faces", "body": BODY, "geometry": True},
        {"query": "edges", "body": BODY, "geometry": True},
        {"query": "tangent_chains", "body": BODY},
        VOLUMES])
    surface = {}
    for f in faces:
        kind = f.get("surface", "?")
        if "radius" in f:
            kind += f" r{f['radius']:.6g}"
        for n in f.get("names", []):
            surface[n] = kind
            surface.setdefault(base_name(n), kind)
    # The width direction: the upper bend's caps' axis; its outer side the
    # cap of the larger radius.
    axis = None
    outer = None
    largest = -1.0
    for side in ("front", "back"):
        for f in faces:
            if any(base_name(n) == BEND.format(side=side) for n in f.get("names", [])):
                if f.get("surface") == "cylinder":
                    axis = axis or f["axis"]
                    if f["radius"] > largest:
                        largest, outer = f["radius"], side
    check(axis is not None and outer is not None,
          f"the upper bend's caps are no cylinders: {[f for f in faces if any('sheet_bend_' in n for n in f.get('names', []))]}")
    picked = {"wall": [], "bend": []}
    ends = {}
    for e in edges:
        name = e.get("name", "")
        pair = split_edge(name)
        if len(pair) != 2 or "start" not in e or "end" not in e:
            continue
        if min(dot(e["start"], axis), dot(e["end"], axis)) <= 1.0:
            continue
        types = ", ".join(surface.get(p, surface.get(base_name(p), "?")) for p in pair)
        RIM.append(f"{name}: {e.get('length', 0.0):.4f} mm, {e.get('curve')} [{types}]")
        for key, cap in (("wall", WALL.format(side=outer)), ("bend", BEND.format(side=outer))):
            caps = [p for p in pair if base_name(p) == cap]
            others = [p for p in pair if base_name(p) != cap]
            if caps and others and not is_cap(others[0]):
                picked[key].append(name)
                ends[name] = (e["start"], e["end"], e.get("length", 0.0))
    # The second Sheet Cut notches the side near the panel, so the wall's
    # and the bend's rim on that side come in two pieces each: the long
    # slanted one of the first cut (the reported rim, its bend side faces
    # free-form) and a short one past the notch. The wall's is the longest;
    # the bend's is the one meeting it at the bend line.
    wall = max(picked["wall"], key=lambda n: ends[n][2], default=None)
    bend = []
    if wall is not None:
        bend = [n for n in picked["bend"]
                if any(dot([a[i] - b[i] for i in range(3)], [a[i] - b[i] for i in range(3)]) < 1e-6
                       for a in ends[wall][:2] for b in ends[n][:2])]
    if wall is None or len(bend) != 1:
        explain(f"not the wall's longest outer rim edge on the {outer} side and one edge of the upper bend "
                f"meeting it: {picked}")
    chosen = [wall, bend[0]]
    chain = set(chosen)
    for group in chains.get("chains", []):
        if chosen[0] in group or chosen[1] in group:
            chain |= set(group)
    print(f"the picked edges: {chosen[0]} and {chosen[1]} (the {outer} side), "
          f"their tangent chain {len(chain)} edges")
    return chosen, chain, volume_of("rim", bodies)


def chamfer(edges, size, chain):
    return {"type": "chamfer", "body": BODY, "sets": [
        {"edges": edges, "size": {"type": "equal_distance", "distance": size}, "tangent_chain": chain}],
        "corner": "chamfer"}


def fillet(edges, size, chain):
    return {"type": "fillet", "body": BODY, "sets": [
        {"edges": edges, "size": {"type": "constant", "radius": size}, "tangent_chain": chain}]}


def volume_of(case, bodies):
    """The body's volume in the answer of the bodies query."""
    for b in bodies if isinstance(bodies, list) else bodies.get("bodies", []):
        if b.get("uid") == BODY:
            check(isinstance(b.get("volume"), (int, float)), f"{case}: {BODY} has no volume: {b}")
            return b["volume"]
    check(False, f"{case}: no body {BODY} in the bodies: {str(bodies)[:400]}")


def builds(cli, work, design, case, definition, name, gone, kept, before):
    """The preview of `definition` ok, then committed (`name` ok), saved and
    reopened ok: the edges `gone` are no longer in the body, those `kept`
    still are, and the body is smaller than `before`. The reopened design's
    edges and the body's volume are asked of that reopening (one run,
    mitcad#4858)."""
    command = {"cmd": "add_feature", "def": definition}
    preview, _ = run(cli, work, case, design, [], preview=command)
    if preview.get("status") != "ok":
        traces(cli, work, case, design)
        explain(f"{case}: the preview is {preview.get('status')}: "
                f"{json.dumps({k: preview.get(k) for k in ('error', 'error_notice', 'warnings')})}")
    saved = os.path.join(work, f"{case}.mitcad")
    run(cli, work, f"{case}-commit", design, [command, {"expect": {"feature": name, "status": "ok"}}], save=saved)
    _, (edges, bodies) = run(cli, work, f"{case}-reopen", saved, [{"expect": {"feature": name, "status": "ok"}}],
                             query=[{"query": "edges", "body": BODY}, VOLUMES])
    after = {e.get("name") for e in edges}
    left = sorted(e for e in gone if e in after)
    if left:
        explain(f"{case}: edges not dressed: {left}")
    lost = sorted(e for e in kept if e not in after)
    if lost:
        explain(f"{case}: edges dressed that were not picked (Tangent Chain off): {lost}")
    after = volume_of(case, bodies)
    check(after < before, f"{case}: the body's volume {after} is not below {before}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=PARTS, action="append",
                        help="only these parts (each a ctest of its own, mitcad#4858); all without it")
    options = parser.parse_args()
    parts = options.part or list(PARTS)
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE, DESIGN))
    if design is None:
        return 0
    stored = load(design)
    names = [f.get("name") for f in stored.get("features", [])]
    check("SheetRefold1" in names and "SheetCornerRound2" in names, f"the design's features are {names}")
    picked, chain, before = rim_of(cli, work, design)

    if "chain" in parts:
        for case, make, name in (("chamfer-chain", chamfer, "Chamfer1"), ("fillet-chain", fillet, "Fillet1")):
            builds(cli, work, design, case, make(picked, SIZE, True), name, chain, set(), before)
            print(f"ok   {name} {SIZE} mm with Tangent Chain on: the {len(chain)} rim edges dressed, "
                  f"previewed, committed, saved and reopened")
    for case, make, name in (("chamfer-picks", chamfer, "Chamfer1"), ("fillet-picks", fillet, "Fillet1")):
        # (`picks` both, each also a part of its own, mitcad#4915.)
        if "picks" in parts or case in parts:
            builds(cli, work, design, case, make(picked, SIZE, False), name, set(picked), chain - set(picked),
                   before)
            print(f"ok   {name} {SIZE} mm with Tangent Chain off: the two picked edges dressed, "
                  f"the {len(chain) - 2} other edges of their chain kept")
    if "too-big" not in parts:
        return 0

    # Too big for the 2 mm sheet: refused in words, with its places.
    case = "fillet-too-big"
    preview, _ = run(cli, work, case, design, [],
                     preview={"cmd": "add_feature", "def": fillet(picked, TOO_BIG, True)})
    check(preview.get("status") != "ok", f"{case}: a {TOO_BIG} mm rounding of a 2 mm sheet's rim built")
    # (A preview's answer gives the refusal as an error among its
    # "notices"; a command's result as its "error_notice".)
    notice = preview.get("error_notice") or next(
        (n for n in preview.get("notices") or [] if n.get("level") == "error"), {})
    message = notice.get("message") or ""
    check(message, f"{case}: no error notice: {json.dumps(preview)}")
    check(re.search(r"E\{|F\d+:|\d+\.\d{3}", message) is None,
          f"{case}: the message names items or coordinates: {message}")
    places = [p for p in notice.get("places", [])
              if p.get("kind") in ("edge", "face") and p.get("body", BODY) == BODY]
    check(places, f"{case}: the error places no edge or face of the body: {json.dumps(notice)}")
    print(f"ok   a {TOO_BIG} mm rounding refused in words, placed on {len(places)} edges and faces: {message}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

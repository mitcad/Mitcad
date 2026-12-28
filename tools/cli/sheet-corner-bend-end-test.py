# SPDX-License-Identifier: MIT
"""Corner Round and Corner Chamfer at the end of a bend whose face's side
runs on along the bend line (mitcad#5653, GitHub report #1781), built by
the real kernel. Everything is made by `mitcad-cli run` in the work folder.

The sheet is the At Edge case of sheet_tear_relief_flange.json: rules t = 2,
r = 3, K = 0.3, the reference side the front; a 60 x 20 Face (x 0..60,
y 0..20, the chart's coordinates are the sketch's) and a 90 degree Flange at
Edge on its edge y = 20 with Start and End Offset 10 (x 10..50), Tangent
Length 15 and a Tear bend relief: the face is not cut back, and beside each
end of the bend the Tear is the clearance's square c x c (c = 0.00001 mm)
behind the edge, so the face's side y = 20 runs on along the bend line past
the bend's end, the slit between them. Its body is
3600 + 160 pi - 4 c^2 mm3, its Flat Pattern has two tears c long.

The reported corner is the thickness edge where the face's side meets the
bend's side at the bend's end x = 50: in the flat outline an inside corner
of 90 degrees between the face's side (y = 20, x > 50) and the bend's side
(x = 50, y > 20). Picked in the view it is the corner of the face at the
slit (the face's side and the slit's side); before mitcad#5653 a 1 mm
Corner Round there failed with `sheet corner exceeds its adjacent material
boundaries` (the slit's side is c long).

The checks, the corner found in the sheet state as the view picks it:

- Corner Round 1 mm fills the corner as a Sheet Cut across the bend with a
  rounded corner leaves it: the bend gains 1 - pi/4 mm2 of developed area
  beyond its end, of volume (1 - pi/4) t (r + t/2) / (r + K t) (the bend's
  material per developed area), and the slit there closes (2 c^2 mm3); the
  Flat Pattern's area grows by 1 - pi/4, it has one tear left and its DXF
  an arc of radius 1; the sheet stays valid. Unfold and Refold keep it, and
  so does reopening the saved design;
- Corner Chamfer 1 x 1: the bend gains 0.5 mm2;
- an ordinary Fillet of 1 and Chamfer of 1 on that thickness edge (the edge
  `sheet_corner_edges` gives for the corner, which `sheet_reference` names
  as the same corner) do the same, with the warning of a corner beside a
  bend;
- a round larger than the bend's side (6 mm, the bend's developed width is
  1.8 pi = 5.65 mm) is refused in words;
- on a Flange over the whole edge, the corner at the edge's end, whose side
  x = 60 runs on straight into the bend's side, has no corner in the flat
  outline: refused in words.

  python3 sheet-corner-bend-end-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)
BODY = "F3.b0"
FACE = {"feature": "F3", "slot": 0}
BEND = {"feature": "F4", "slot": 0}
T, R, K = 2.0, 3.0, 0.3
C = 0.00001  # mm, the Tear's clearance
NEAR = 1e-3  # mm, the slit's corners are the corner at the bend's end
AREA = 1e-6  # mm2
VOLUME = 1e-7  # relative (4e-4 mm3), the sheet before the corner
# mm3: the filled corner's walls run along curves on the bend's cylinder, which
# the kernel may approximate (a 1 mm round fills 0.4769 mm3 there, the bevel
# 1.1111). An expectation's tolerance is relative: FILLED over the volume.
FILLED = 2e-3
BASE_VOLUME = 3600.0 + 160.0 * math.pi - 4.0 * C * C
BEND_VOLUME = T * (R + T / 2.0) / (R + K * T)  # mm3 per mm2 of the bend's developed area
ROUND = 1.0 - math.pi / 4.0  # the area a 1 mm round fills at a square inside corner
BEVEL = 0.5


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def design(offsets=True):
    """The face and the flange at Edge on y = 20, over x 10..50 (or the
    whole edge), with a Tear relief."""
    flange = {"type": "sheet_flange", "body": BODY,
              "boundary": {"panel": FACE,
                           "curve": {"type": "sketch", "sketch": "F2", "segment": "c3[c2,c4]"}},
              "angle": math.pi / 2.0, "length": {"mode": "tangent", "value": 15},
              "position": "edge", "relief": {"type": "slit", "width": 0, "depth": 0}}
    if offsets:
        flange["offsets"] = {"start": 10, "end": 10}
    return [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "flange_corner_relief": False, "thickness": T,
            "bend_radius": R, "allowance": {"type": "k_factor", "k": K},
            "reference_side": "front", "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
            "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 60, "height": 20},
        {"cmd": "add_feature", "def": {
            "type": "sheet_face", "rules": "F1",
            "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
        {"cmd": "add_feature", "def": flange},
        {"expect": {"feature": "F4", "status": "ok", "bodies": 1}},
        {"cmd": "set_flat_pattern", "body": BODY},
    ]


def run(cli, work, case, steps, queries=(), opened=None, save=None):
    """mitcad-cli run of `steps` (on the design `opened`), the answers of
    `queries` asked after them; with `save` the design is written there."""
    script = os.path.join(work, f"{case}-script.json")
    write(script, [{"comment": f"mitcad#5653: {case}."}] + steps)
    arguments = [cli, "run", script]
    if opened is not None:
        arguments += ["--open", opened]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{case}-query{i}.json")
        write(asked, query)
        answers.append(os.path.join(work, f"{case}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    if save is not None:
        arguments += ["--save", save]
    done = subprocess.run(arguments, cwd=work, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=TIMEOUT, check=False)
    check(done.returncode == 0,
          f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return [read(answer) for answer in answers]


def point(edge, t):
    """A chart edge's point at its parameter `t` (a line's runs from 0 at
    its start to 1 at its end)."""
    g = edge["curve"]["geometry"]
    check(g["type"] == "line", f"a curved edge where a straight one was expected: {g}")
    return [g["start"][i] + t * (g["end"][i] - g["start"][i]) for i in range(2)]


def ends(edge):
    span = edge["curve"]["range"]
    return point(edge, span["first"]), point(edge, span["last"])


def straight(edge):
    return edge["curve"]["geometry"]["type"] == "line"


def corner_at_bend_end(state):
    """The face's corner at the slit beside the bend's end x = 50 as the
    view picks it: the face's side y = 20 beyond the bend and the slit's
    side, with the pieces where a curve has several (as `sheet_reference`
    gives them)."""
    panel = {"kind": "panel", "id": FACE}
    bend = {"kind": "bend", "id": BEND}
    chart = next((c for c in state.get("charts", []) if c["domain"] == panel), None)
    check(chart is not None, f"the face has no chart: {json.dumps(state)[:2000]}")
    loops = [lp["edges"] for region in chart["regions"] for lp in region["loops"]]
    edges = [e for lp in loops for e in lp]
    ports = []
    for port in state.get("joins", []):
        for own, other in ((port["first"], port["second"]), (port["second"], port["first"])):
            if own["boundary"]["domain"] == panel and other["boundary"]["domain"] == bend:
                ports.append(own)
    check(len(ports) == 1, f"the face has {len(ports)} seams to the bend")
    side = ports[0]
    span = sorted([side["span"]["first"], side["span"]["last"]])
    held = [e for e in edges if e["piece"] == side["boundary"]["piece"] and straight(e)
            and min(e["curve"]["range"]["first"], e["curve"]["range"]["last"]) <= span[0] + 1e-9
            and max(e["curve"]["range"]["first"], e["curve"]["range"]["last"]) >= span[1] - 1e-9]
    check(len(held) == 1, f"{len(held)} edges of the face hold its seam to the bend")
    port_edge = held[0]
    end = max((point(port_edge, side["span"]["first"]), point(port_edge, side["span"]["last"])),
              key=lambda p: p[0])
    check(abs(end[0] - 50.0) <= NEAR and abs(end[1] - 20.0) <= NEAR,
          f"the bend ends at {end}, not at (50, 20)")
    length = lambda e: math.dist(*ends(e))
    found = []
    for lp in loops:
        for i, e in enumerate(lp):
            after = lp[(i + 1) % len(lp)]
            if not (straight(e) and straight(after)) or math.dist(ends(e)[1], end) > NEAR:
                continue
            pair = sorted((e, after), key=length)
            if pair[1] is not port_edge and length(pair[1]) > 1.0 and length(pair[0]) < NEAR:
                found.append((e, after))
    check(len(found) == 1, f"{len(found)} corners of the face at the slit beside the bend's end")
    incoming, outgoing = found[0]
    count = lambda curve: sum(1 for e in edges if e["piece"]["curve"] == curve)
    corner = {"panel": FACE, "incoming": incoming["piece"]["curve"],
              "outgoing": outgoing["piece"]["curve"]}
    if count(incoming["piece"]["curve"]) > 1:
        corner["incoming_piece"] = incoming["piece"]["piece"]
    if count(outgoing["piece"]["curve"]) > 1:
        corner["outgoing_piece"] = outgoing["piece"]["piece"]
    return corner


def dxf_arcs(path):
    """The radii of the ARC entities of a DXF file."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f]
    pairs = list(zip(lines[0::2], lines[1::2]))
    radii = []
    entity = None
    for code, value in pairs:
        if code == "0":
            entity = value
        elif code == "40" and entity == "ARC":
            radii.append(float(value))
    return radii


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    steps = design()
    state, flat = run(cli, work, "sheet", steps + [
        {"expect": {"body": BODY, "volume": BASE_VOLUME, "tolerance": VOLUME}}],
        queries=[{"query": "sheet_state", "body": BODY},
                 {"query": "flat_pattern", "body": BODY}])
    check(state.get("status") == "valid", f"the sheet is {state.get('status')}")
    check(flat.get("status") == "valid", f"the Flat Pattern is {flat.get('status')}")
    area = flat["area"]
    tears = len(flat.get("tears", []))
    corner = corner_at_bend_end(state)
    print(f"ok   the corner at the bend's end: {json.dumps(corner)}")

    # The thickness edge of the corner, and the corner it names.
    edges = run(cli, work, "edge", steps, queries=[
        {"query": "sheet_corner_edges", "body": BODY, "corners": [corner]}])[0]
    name = (edges.get("edges") or [None])[0]
    check(isinstance(name, str), f"the corner has no thickness edge: {edges}")
    picked = run(cli, work, "pick", steps,
                 queries=[{"query": "sheet_reference", "body": BODY, "edge": name}])[0]
    check(picked.get("corner") == corner,
          f"the thickness edge {name} names {picked.get('corner')}, not the corner {corner}")
    print(f"ok   the thickness edge {name} names the corner")

    def flat_after(case, added, gained, warned=None):
        """The feature `added` (F5) on the sheet: it keeps the sheet, its
        body gains `gained` mm2 of the bend's developed area and the slit's
        2 c^2 mm3, and the Flat Pattern `gained` mm2 with one tear less."""
        expect = {"feature": "F5", "status": "warning" if warned else "ok", "bodies": 1}
        if warned:
            expect["error_contains"] = warned
        body = BASE_VOLUME + gained * BEND_VOLUME + 2.0 * C * C * T
        state, after = run(cli, work, case, steps + [
            {"cmd": "add_feature", "def": added}, {"expect": expect},
            {"expect": {"body": BODY, "volume": body, "tolerance": FILLED / body}}],
            queries=[{"query": "sheet_state", "body": BODY},
                     {"query": "flat_pattern", "body": BODY}])
        check(state.get("status") == "valid", f"{case}: the sheet is {state.get('status')}")
        check(after.get("status") == "valid", f"{case}: the Flat Pattern is {after.get('status')}")
        check(abs(after["area"] - (area + gained)) <= AREA,
              f"{case}: the Flat Pattern's area is {after['area']}, not {area + gained}")
        check(len(after.get("tears", [])) == tears - 1,
              f"{case}: the Flat Pattern has {len(after.get('tears', []))} tears, not {tears - 1}")
        print(f"ok   {case}: the bend gains {gained:.6f} mm2, the slit closes")
        return after

    rounded = {"type": "sheet_corner_round", "body": BODY, "corners": [corner], "radius": 1}
    flat_after("round", rounded, ROUND)
    bevelled = {"type": "sheet_corner_chamfer", "body": BODY, "corners": [corner],
                "distances": {"first": 1, "second": 1}}
    flat_after("chamfer", bevelled, BEVEL)
    flat_after("fillet", {"type": "fillet", "body": BODY, "edges": [name], "radius": 1}, ROUND,
               warned="beside a bend")
    flat_after("ordinary-chamfer", {"type": "chamfer", "body": BODY, "edges": [name],
                                    "size": {"type": "equal_distance", "distance": 1},
                                    "flip": False}, BEVEL, warned="beside a bend")

    # The rounded outline in the DXF; Unfold and Refold keep it; so does
    # reopening the saved design.
    dxf = os.path.join(work, "round-flat.dxf")
    saved = os.path.join(work, "round.mitcad")
    run(cli, work, "round-dxf", steps + [
        {"cmd": "add_feature", "def": rounded},
        {"expect": {"feature": "F5", "status": "ok"}},
        {"cmd": "export_flat_pattern_dxf", "body": BODY, "path": dxf}], save=saved)
    radii = dxf_arcs(dxf)
    check(any(abs(r - 1.0) <= 1e-6 for r in radii),
          f"the Flat Pattern's DXF has no arc of radius 1 (its arcs: {radii})")
    print("ok   the Flat Pattern's DXF has the round")
    rounded_volume = BASE_VOLUME + ROUND * BEND_VOLUME + 2.0 * C * C * T
    after = run(cli, work, "refold", steps + [
        {"cmd": "add_feature", "def": rounded},
        {"cmd": "add_feature", "def": {"type": "sheet_unfold", "body": BODY, "stationary": FACE,
                                       "bends": [BEND]}},
        {"expect": {"feature": "F6", "status": "ok", "bodies": 1}},
        {"cmd": "add_feature", "def": {"type": "sheet_refold", "body": BODY, "unfold": "F6"}},
        {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
        {"expect": {"body": BODY, "volume": rounded_volume, "tolerance": FILLED / rounded_volume}}],
        queries=[{"query": "flat_pattern", "body": BODY}])[0]
    check(after.get("status") == "valid" and abs(after["area"] - (area + ROUND)) <= AREA,
          f"Unfold and Refold: the Flat Pattern is {after.get('status')}, {after.get('area')}")
    print("ok   Unfold and Refold keep the round")
    state, after = run(cli, work, "reopen", [
        {"expect": {"feature": "F5", "status": "ok"}},
        {"expect": {"body": BODY, "volume": rounded_volume, "tolerance": FILLED / rounded_volume}}],
        opened=saved, queries=[{"query": "sheet_state", "body": BODY},
                               {"query": "flat_pattern", "body": BODY}])
    check(state.get("status") == "valid", f"reopened: the sheet is {state.get('status')}")
    check(after.get("status") == "valid" and abs(after["area"] - (area + ROUND)) <= AREA,
          f"reopened: the Flat Pattern is {after.get('status')}, {after.get('area')}")
    print("ok   the reopened design keeps the round")

    # Larger than the bend's side: refused in words.
    larger = dict(rounded, radius=6)
    run(cli, work, "larger", steps + [
        {"cmd": "add_feature", "def": larger},
        {"expect": {"feature": "F5", "status": "error",
                    "error_contains": "larger than the bend's straight side allows"}}])
    print("ok   a round larger than the bend's side is refused in words")

    # A side square to the bend line: no corner in the flat outline.
    square = {"panel": FACE,
              "incoming": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"},
              "outgoing": {"type": "sketch", "sketch": "F2", "segment": "c3[c2,c4]"}}
    run(cli, work, "square", design(offsets=False) + [
        {"cmd": "add_feature", "def": dict(rounded, corners=[square])},
        {"expect": {"feature": "F5", "status": "error",
                    "error_contains": "runs on straight into the bend's side"}}])
    print("ok   a side square to the bend line is refused in words")


if __name__ == "__main__":
    main()

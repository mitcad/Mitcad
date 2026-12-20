# SPDX-License-Identifier: MIT
"""Corner Round and Corner Chamfer on the reporter's own corner at a bend's
end, compared with the design's own Sheet Cut corner (mitcad#5734, the
follow-up of mitcad#5653, GitHub report #1781; the design is never
committed).

The report's archive is in `github-1781/` under MITCAD_MITCAD_REPORTED,
found by its content id (or the design in it by its own), copied into the
work folder. The design has two bodies of one sheet rule (thickness 4.75,
bend radius 8, K 0.42) that make the same bracket two ways:

- Body1 (F3.b0): a Contour Flange (a leg, a 90 degree bend, a wall over
  the whole width) and a Sheet Cut Across Bends drawn on the leg's plane
  from the bend line out over the bend and the wall, over part of the
  width; its rectangle's corner on the bend line is rounded in the sketch
  (Sketch2's radius, 5 mm), so the cut leaves a rounded inside corner where
  the leg's side, running on along the bend line, meets the bend's side;
- Body2 (F7.b0): a Face the size of the leg and a 90 degree Flange At Edge
  (Outer length the wall's) over the same part of its edge (Start Offset),
  with a Tear relief: the face's side runs on along the bend line past the
  bend's end, the Tear's slit between them. The report marks the thickness
  edge where the face's side meets the bend's side there: Corner Round
  1 mm failed on it.

The corner is found in Body2's sheet state as the view picks it (the
face's corner at the slit beside the bend's end whose long side lies on
the bend line); its thickness edge is the one `sheet_corner_edges` gives,
which `sheet_reference` names as the same corner. The checks:

- Corner Round 1 mm and Corner Chamfer 1 x 1 fill the corner: the bend
  gains 1 - pi/4 (0.5) mm2 of developed area beyond its end, of volume
  t (r + t/2) / (r + K t) per mm2 (the bend's material per developed area),
  the slit there closes; the Flat Pattern's area grows by as much, it has
  one tear less; an ordinary Fillet 1 mm and Chamfer 1 mm on the thickness
  edge do the same, with the warning of a corner beside a bend;
- Corner Round of the Sheet Cut's radius (5 mm) on Body2 matches Body1's
  Sheet Cut corner: the body's volume and the Flat Pattern's area within
  0.01 %, and in the Flat Pattern the round's arc, its radius, its sweep,
  the distance between its ends, and the distances of its centre and its
  ends from the bend's tangent lines within 0.01 mm;
- the 1 mm round's Flat Pattern DXF has an arc of radius 1; Unfold and
  Refold keep the round, and so does reopening the saved design;
- a round larger than the bend's developed width is refused in words.

Skipped when the folder or the design is not there.

  python3 sheet-corner-bend-end-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "github-1781"
ARCHIVE = "f76cf9f8"  # the reporter's archive
DESIGN = "8908638f"  # the design in it
SKIP = "sheet corner bend end reported: skipped"
CUT_BODY = "F3.b0"  # Body1, the Sheet Cut's corner
BODY = "F7.b0"  # Body2, the reported corner
FACE = {"feature": "F7", "slot": 0}
BEND = {"feature": "F8", "slot": 0}
NEAR = 1e-3  # mm, the slit's corners are the corner at the bend's end
AREA = 1e-6  # mm2, the Flat Pattern's exact outline
# mm3: the filled corner's walls run along curves on the bend's cylinder,
# which the kernel may approximate
FILLED = 2e-3
OUTLINE = 0.01  # mm, the rounded corner against the Sheet Cut's
SHARE = 1e-4  # 0.01 %, the volume and the area against the Sheet Cut's
SIZE = 1.0  # mm, the reported round


def sub(a, b):
    return [a[0] - b[0], a[1] - b[1]]


def cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


def unit(a):
    n = math.hypot(a[0], a[1])
    check(n > 0.0, "a line of no length")
    return [a[0] / n, a[1] / n]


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
    """Body2's face's corner at the slit beside the bend's end as the view
    picks it: the face's side on the bend line beyond the bend and the
    slit's side, with the pieces where a curve has several (as
    `sheet_reference` gives them)."""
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
    bend_ends = (point(port_edge, side["span"]["first"]), point(port_edge, side["span"]["last"]))
    line = unit(sub(bend_ends[1], bend_ends[0]))
    on_line = lambda e: all(abs(cross(line, sub(x, bend_ends[0]))) <= NEAR for x in ends(e))
    length = lambda e: math.dist(*ends(e))
    found = []
    for end in bend_ends:
        for lp in loops:
            for i, e in enumerate(lp):
                after = lp[(i + 1) % len(lp)]
                if not (straight(e) and straight(after)) or math.dist(ends(e)[1], end) > NEAR:
                    continue
                short, long = sorted((e, after), key=length)
                if (long is not port_edge and length(long) > 1.0 and length(short) < NEAR
                        and on_line(long)):
                    found.append((e, after))
    check(len(found) == 1, f"{len(found)} corners of the face at a slit beside the bend's end")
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
    radii = []
    entity = None
    for code, text in zip(lines[0::2], lines[1::2]):
        if code == "0":
            entity = text
        elif code == "40" and entity == "ARC":
            radii.append(float(text))
    return radii


def tangent_lines(flat, what):
    """The distinct lines of the Flat Pattern's bend tangent lines, each
    `(unit normal, offset)`."""
    lines = []
    for bend in flat.get("bends", []):
        for segment in bend.get("tangents", []):
            d = unit(sub(segment["end"], segment["start"]))
            n = [-d[1], d[0]]
            if n[0] < -1e-12 or (abs(n[0]) <= 1e-12 and n[1] < 0.0):
                n = [-n[0], -n[1]]
            offset = n[0] * segment["start"][0] + n[1] * segment["start"][1]
            if not any(abs(cross(n, m)) <= 1e-9 and abs(offset - o) <= 1e-6 for m, o in lines):
                lines.append((n, offset))
    check(len(lines) == 2, f"{what}: the Flat Pattern has {len(lines)} bend tangent lines, not 2")
    return lines


def corner_arc(flat, radius, what):
    """The Flat Pattern's arc of `radius` on its outline (its pieces put
    together), placed against the bend: its radius, its sweep, the distance
    between its ends, and the distances of its centre and of each end from
    the bend's tangent lines. A piece is an `arc` or a `circle` (a Sheet
    Cut's sketch arc comes as its circle); either way the edge's range is
    the angle."""
    pieces = []
    for region in flat.get("regions", []):
        for lp in region["loops"]:
            for e in lp["edges"]:
                g = e["curve"]["geometry"]
                if g["type"] in ("arc", "circle") and abs(g["radius"] - radius) <= OUTLINE:
                    pieces.append((g, e["curve"]["range"]))
    check(pieces, f"{what}: the Flat Pattern's outline has no arc of radius {radius}")
    centre = pieces[0][0]["center"]
    check(all(math.dist(g["center"], centre) <= 1e-6 for g, _ in pieces),
          f"{what}: the Flat Pattern's outline has several arcs of radius {radius}")
    at = lambda g, t: [g["center"][0] + g["radius"] * math.cos(t),
                       g["center"][1] + g["radius"] * math.sin(t)]
    points = [at(g, span[k]) for g, span in pieces for k in ("first", "last")]
    free = [p for i, p in enumerate(points)
            if not any(j != i and math.dist(p, q) <= 1e-6 for j, q in enumerate(points))]
    check(len(free) == 2, f"{what}: the round's arc has {len(free)} free ends, not 2")
    lines = tangent_lines(flat, what)
    away = lambda p: sorted(abs(n[0] * p[0] + n[1] * p[1] - o) for n, o in lines)
    return {"radius": pieces[0][0]["radius"],
            "sweep": sum(abs(span["last"] - span["first"]) for _, span in pieces),
            "chord": math.dist(*free),
            "centre": away(centre),
            "ends": sorted(away(p) for p in free)}


def same_arc(cut, rounded):
    """Whether two arcs of `corner_arc` agree within OUTLINE mm."""
    if any(abs(cut[k] - rounded[k]) > OUTLINE for k in ("radius", "chord")):
        return False
    if abs(cut["sweep"] - rounded["sweep"]) * cut["radius"] > OUTLINE:
        return False
    pairs = list(zip(cut["centre"], rounded["centre"]))
    pairs += [ab for e, f in zip(cut["ends"], rounded["ends"]) for ab in zip(e, f)]
    return all(abs(a - b) <= OUTLINE for a, b in pairs)


def volume(answer):
    return answer["a"]["volume"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE, DESIGN))
    if design is None:
        return
    saved_design = load(design)
    rules = feature(saved_design, "SheetRules1")
    t = value(saved_design, rules["thickness"])
    r = value(saved_design, rules["bend_radius"])
    k = value(saved_design, rules["allowance"]["k"])
    bend_volume = t * (r + t / 2.0) / (r + k * t)  # mm3 per mm2 of the bend's developed area
    allowance = math.pi / 2.0 * (r + k * t)  # the bend's developed width
    sketch = feature(saved_design, "Sketch2")
    radii = [value(saved_design, d["value"]) for d in sketch.get("dimensions", [])
             if d.get("type") == "radius"]
    check(len(radii) == 1, f"the Sheet Cut's sketch has {len(radii)} radii, not 1")
    cut_radius = radii[0]
    numbers = [int(f["uid"][1:]) for f in saved_design["features"]
               if f.get("uid", "").startswith("F") and f["uid"][1:].isdigit()]
    added = f"F{max(numbers) + 1}"
    unfold, refold = f"F{max(numbers) + 2}", f"F{max(numbers) + 3}"
    print(f"the sheet: t {t}, r {r}, K {k}; the Sheet Cut's corner radius {cut_radius}")

    steps = [
        {"expect": {"feature": "F5", "status": "ok"}},
        {"expect": {"feature": "F8", "status": "ok"}},
        {"cmd": "set_flat_pattern", "body": CUT_BODY},
        {"cmd": "set_flat_pattern", "body": BODY},
    ]
    measure = {"query": "measure", "a": {"body": BODY}}
    flat_query = {"query": "flat_pattern", "body": BODY}
    _, (state, flat, measured, cut_flat, cut_measured) = run(
        cli, work, "sheet", design, steps,
        query=[{"query": "sheet_state", "body": BODY}, flat_query, measure,
               {"query": "flat_pattern", "body": CUT_BODY},
               {"query": "measure", "a": {"body": CUT_BODY}}])
    check(state.get("status") == "valid", f"Body2's sheet is {state.get('status')}")
    check(flat.get("status") == "valid", f"Body2's Flat Pattern is {flat.get('status')}")
    check(cut_flat.get("status") == "valid", f"Body1's Flat Pattern is {cut_flat.get('status')}")
    area = flat["area"]
    tears = len(flat.get("tears", []))
    check(tears >= 1, "Body2's Flat Pattern has no Tear's slit")
    base_volume = volume(measured)
    corner = corner_at_bend_end(state)
    print(f"ok   the corner at the bend's end: {json.dumps(corner)}")

    # The thickness edge of the corner, and the corner it names.
    _, edges = run(cli, work, "edge", design, steps,
                   query={"query": "sheet_corner_edges", "body": BODY, "corners": [corner]})
    name = (edges.get("edges") or [None])[0]
    check(isinstance(name, str), f"the corner has no thickness edge: {edges}")
    _, picked = run(cli, work, "pick", design, steps,
                    query={"query": "sheet_reference", "body": BODY, "edge": name})
    check(picked.get("corner") == corner,
          f"the thickness edge {name} names {picked.get('corner')}, not the corner {corner}")
    print(f"ok   the thickness edge {name} names the corner")

    def round_area(radius):
        """The area a round of `radius` fills at a square inside corner."""
        return radius * radius * (1.0 - math.pi / 4.0)

    def filled(case, definition, gained, warned=None):
        """The feature `definition` on Body2: it keeps the sheet, the body
        gains `gained` mm2 of the bend's developed area and the slit's
        material, the Flat Pattern `gained` mm2 with one tear less. The
        Flat Pattern and the body's measure after it."""
        expect = {"feature": added, "status": "warning" if warned else "ok", "bodies": 2}
        if warned:
            expect["error_contains"] = warned
        _, (state, after, measured) = run(
            cli, work, case, design, steps + [{"cmd": "add_feature", "def": definition},
                                              {"expect": expect}],
            query=[{"query": "sheet_state", "body": BODY}, flat_query, measure])
        check(state.get("status") == "valid", f"{case}: the sheet is {state.get('status')}")
        check(after.get("status") == "valid", f"{case}: the Flat Pattern is {after.get('status')}")
        check(abs(after["area"] - (area + gained)) <= AREA,
              f"{case}: the Flat Pattern's area is {after['area']}, not {area + gained}")
        check(len(after.get("tears", [])) == tears - 1,
              f"{case}: the Flat Pattern has {len(after.get('tears', []))} tears, not {tears - 1}")
        expected = base_volume + gained * bend_volume
        # (The filled corner's walls grow with the round, and so may the
        # kernel's approximation of them.)
        check(abs(volume(measured) - expected) <= FILLED * max(1.0, gained / round_area(SIZE)),
              f"{case}: the body's volume is {volume(measured)}, not {expected}")
        print(f"ok   {case}: the bend gains {gained:.6f} mm2, the slit closes")
        return after, measured

    rounded = {"type": "sheet_corner_round", "body": BODY, "corners": [corner], "radius": SIZE}
    filled("round", rounded, round_area(SIZE))
    bevelled = {"type": "sheet_corner_chamfer", "body": BODY, "corners": [corner],
                "distances": {"first": SIZE, "second": SIZE}}
    filled("chamfer", bevelled, SIZE * SIZE / 2.0)
    filled("fillet", {"type": "fillet", "body": BODY, "edges": [name], "radius": SIZE},
           round_area(SIZE), warned="beside a bend")
    filled("ordinary-chamfer", {"type": "chamfer", "body": BODY, "edges": [name],
                                "size": {"type": "equal_distance", "distance": SIZE},
                                "flip": False}, SIZE * SIZE / 2.0, warned="beside a bend")

    # The Sheet Cut's round on Body2 against Body1's Sheet Cut corner.
    as_cut = dict(rounded, radius=cut_radius)
    rounded_flat, rounded_measured = filled("as-cut", as_cut, round_area(cut_radius))
    cut_volume, rounded_volume = volume(cut_measured), volume(rounded_measured)
    check(abs(rounded_volume - cut_volume) <= SHARE * cut_volume,
          f"the round of {cut_radius} gives Body2 {rounded_volume} mm3, the Sheet Cut Body1 "
          f"{cut_volume} mm3")
    check(abs(rounded_flat["area"] - cut_flat["area"]) <= SHARE * cut_flat["area"],
          f"the round of {cut_radius} gives Body2's Flat Pattern {rounded_flat['area']} mm2, the "
          f"Sheet Cut Body1's {cut_flat['area']} mm2")
    cut_arc = corner_arc(cut_flat, cut_radius, "Body1")
    round_arc = corner_arc(rounded_flat, cut_radius, "Body2")
    check(same_arc(cut_arc, round_arc),
          f"the rounded corner's arc {round_arc} is not the Sheet Cut's {cut_arc}")
    print(f"ok   the round of {cut_radius} matches the Sheet Cut's corner: volume "
          f"{rounded_volume:.4f} / {cut_volume:.4f} mm3, Flat Pattern "
          f"{rounded_flat['area']:.4f} / {cut_flat['area']:.4f} mm2, arc {round_arc}")

    # The rounded outline in the DXF; Unfold and Refold keep it; so does
    # reopening the saved design.
    dxf = os.path.join(work, "round-flat.dxf")
    saved = os.path.join(work, "round.mitcad")
    run(cli, work, "round-dxf", design, steps + [
        {"cmd": "add_feature", "def": rounded},
        {"expect": {"feature": added, "status": "ok"}},
        {"cmd": "export_flat_pattern_dxf", "body": BODY, "path": dxf}], save=saved)
    radii = dxf_arcs(dxf)
    check(any(abs(radius - SIZE) <= 1e-6 for radius in radii),
          f"the Flat Pattern's DXF has no arc of radius {SIZE} (its arcs: {radii})")
    print("ok   the Flat Pattern's DXF has the round")
    rounded_area = area + round_area(SIZE)
    rounded_body = base_volume + round_area(SIZE) * bend_volume
    _, (after, measured) = run(cli, work, "refold", design, steps + [
        {"cmd": "add_feature", "def": rounded},
        {"cmd": "add_feature", "def": {"type": "sheet_unfold", "body": BODY, "stationary": FACE,
                                       "bends": [BEND]}},
        {"expect": {"feature": unfold, "status": "ok", "bodies": 2}},
        {"cmd": "add_feature", "def": {"type": "sheet_refold", "body": BODY, "unfold": unfold}},
        {"expect": {"feature": refold, "status": "ok", "bodies": 2}}],
        query=[flat_query, measure])
    check(after.get("status") == "valid" and abs(after["area"] - rounded_area) <= AREA,
          f"Unfold and Refold: the Flat Pattern is {after.get('status')}, {after.get('area')}")
    check(abs(volume(measured) - rounded_body) <= FILLED,
          f"Unfold and Refold: the body's volume is {volume(measured)}, not {rounded_body}")
    print("ok   Unfold and Refold keep the round")
    _, (state, after, measured) = run(
        cli, work, "reopen", saved, [{"expect": {"feature": added, "status": "ok"}}],
        query=[{"query": "sheet_state", "body": BODY}, flat_query, measure])
    check(state.get("status") == "valid", f"reopened: the sheet is {state.get('status')}")
    check(after.get("status") == "valid" and abs(after["area"] - rounded_area) <= AREA,
          f"reopened: the Flat Pattern is {after.get('status')}, {after.get('area')}")
    check(abs(volume(measured) - rounded_body) <= FILLED,
          f"reopened: the body's volume is {volume(measured)}, not {rounded_body}")
    print("ok   the reopened design keeps the round")

    # Larger than the bend's developed width: refused in words.
    larger = dict(rounded, radius=math.ceil(allowance) + 0.5)
    run(cli, work, "larger", design, steps + [
        {"cmd": "add_feature", "def": larger},
        {"expect": {"feature": added, "status": "error",
                    "error_contains": "larger than the bend's straight side allows"}}])
    print("ok   a round larger than the bend's side is refused in words")


if __name__ == "__main__":
    main()

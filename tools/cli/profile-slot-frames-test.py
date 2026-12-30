# SPDX-License-Identifier: MIT
"""The slot frames the profile generator finds from a section
(mitcad#3656), read from tools/libraries/make-profile-library.py without
mitcad-cli: an opening of the outline gets a slot frame only when its neck
and depth fit the profile's slot (build.slot's opening and depth); a
narrower or shallower groove gets none and is reported, and the slots are
numbered along each side from the lower coordinate.

The sections are drawn here after the measured shapes of the library's
sections: a 160 x 16 I-type slot 8 plate (four slots on one side, a
narrower and shallower groove between each two of them and one on each
end), a 40 x 80 B-type slot 10 (a 1 mm deep groove between the two slots
of each long side) and a section whose two pieces stand apart (its
openings run through it: no depth to test, the neck alone decides).

The core bores (mitcad#7472): of cores drawn as four arcs with grooves
between them the bores are found, a corner's two arcs are none; beside a
centred bore its equals are cores and smaller chambers are not.

With --library-only the sections are the generated parts library's own, in
the folder MITCAD_PROFILES_LIBRARY: the reported profiles get the slot
frames listed in EXPECTED, every other profile the ones its manifest
lists. Without the variable this prints that it is skipped; it is a ctest
of its own, so that the drawn sections' result is not taken for it.

    python3 profile-slot-frames-test.py --libraries <tools/libraries> [--library-only]
"""

import argparse
import importlib.util
import json
import math
import os
import sys

FAILURES = []

# The slot frames of the reported profiles (mitcad#3656): one per slot of
# the system, none on the narrow or shallow grooves (nor on a marking
# notch of a side).
EXPECTED = {
    "p160x16-i8": ["slot_x-_1", "slot_x-_2", "slot_x-_3", "slot_x-_4"],
    "p40x80-b10": ["slot_x+_1", "slot_x+_2", "slot_x-_1", "slot_x-_2", "slot_y+_1", "slot_y-_1"],
    "p45x90l-b10": ["slot_x+_1", "slot_x-_1", "slot_y+_1", "slot_y+_2", "slot_y-_1", "slot_y-_2"],
    "p45x90s-b10": ["slot_x+_1", "slot_x-_1", "slot_y+_1", "slot_y+_2", "slot_y-_1", "slot_y-_2"],
    "p90x90-l-b10": ["slot_x+_1", "slot_x+_2", "slot_x-_1", "slot_x-_2",
                     "slot_y+_1", "slot_y+_2", "slot_y-_1", "slot_y-_2"],
    "p80x16s-i8": ["slot_y+_1", "slot_y+_2"],
    "phinge-profile-e-i8": [],
}


def check(condition, text):
    if not condition:
        FAILURES.append(text)


def load(libraries):
    path = os.path.join(libraries, "make-profile-library.py")
    spec = importlib.util.spec_from_file_location("make_profile_library", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def outline(x0, y0, x1, y1, notches):
    """The lines of a rectangle's outline, counter-clockwise, with notches:
    {side: [(centre, [(width, depth), ...]), ...]}, each step of a notch
    `width` wide and `depth` deeper than the one before (a slot: its neck,
    then its wider room)."""
    sides = (("y-", (x0, y0), (1, 0), (0, 1), lambda c: c - x0, x1 - x0),
             ("x+", (x1, y0), (0, 1), (-1, 0), lambda c: c - y0, y1 - y0),
             ("y+", (x1, y1), (-1, 0), (0, -1), lambda c: x1 - c, x1 - x0),
             ("x-", (x0, y1), (0, -1), (1, 0), lambda c: y1 - c, y1 - y0))
    points = []
    for side, start, along, inward, local, _ in sides:
        def at(s, t, start=start, along=along, inward=inward):
            return (start[0] + s * along[0] + t * inward[0], start[1] + s * along[1] + t * inward[1])
        points.append(at(0, 0))
        for centre, steps in sorted(notches.get(side, []), key=lambda n: local(n[0])):
            c = local(centre)
            # The notch's wall before its centre, from the side inwards
            # (along s, t in from the side), then the same wall mirrored.
            wall, depth = [], 0.0
            for width, step in steps:
                wall.append((c - width / 2, depth))
                depth += step
                wall.append((c - width / 2, depth))
            mirrored = [(2 * c - s, t) for s, t in reversed(wall)]
            points += [at(s, t) for s, t in wall + mirrored]
    lines = []
    for a, b in zip(points, points[1:] + points[:1]):
        if abs(a[0] - b[0]) > 1e-9 or abs(a[1] - b[1]) > 1e-9:
            lines.append({"type": "line", "start": a, "end": b})
    return lines


def slot(neck, lip, room, depth):
    """A T-slot's steps: its neck through the lip, then its room."""
    return [(neck, lip), (room, depth - lip)]


def slot_names(frames):
    return [f[0] for f in frames if f[1] == "slot"]


def plate_160x16(g):
    """Four slot-8 slots on the x- side (necks 8 mm at ±20 and ±60 mm,
    12.25 mm deep), a 5 mm groove 6.35 mm deep between each two and one on
    each end."""
    t_slot = slot(8.0, 2.0, 14.0, 12.25)
    groove = [(5.0, 6.35)]
    curves = outline(-8, -80, 8, 80, {
        "x-": [(y, t_slot) for y in (-60, -20, 20, 60)] + [(y, groove) for y in (-40, 0, 40)],
        "y+": [(0, groove)], "y-": [(0, groove)]})
    frames, openings, grooves = g.profile_frames(curves, size=(8.2, 12.25))
    check(slot_names(frames) == EXPECTED["p160x16-i8"], f"160x16: slot frames {slot_names(frames)}")
    along = [round(f[2][1], 3) for f in frames if f[1] == "slot"]
    check(along == [-60, -20, 20, 60], f"160x16: the slots at {along}, not at -60, -20, 20 and 60 mm")
    check(all(abs(f[2][0] + 8) < 1e-9 and f[3] == [-1, 0, 0] for f in frames if f[1] == "slot"),
          "160x16: a slot frame off the x- side or not facing out of it")
    check(len(openings) == 4 and all(abs(w - 8.0) < 1e-9 for w in openings),
          f"160x16: the slots' widths {openings}")
    check(len(grooves) == 5 and all("narrower than the slot's 8.2 mm" in g_ for g_ in grooves),
          f"160x16: the grooves reported {grooves}")
    check(sum("x- side" in g_ for g_ in grooves) == 3, f"160x16: the x- side's grooves {grooves}")


def profile_40x80(g):
    """Two slot-10 slots on each long side with a 1 mm deep groove between
    them, one slot on each short side."""
    t_slot = slot(10.0, 2.5, 14.0, 12.5)
    shallow = [(12.0, 1.0)]
    curves = outline(-20, -40, 20, 40, {
        "x+": [(-20, t_slot), (20, t_slot), (0, shallow)],
        "x-": [(-20, t_slot), (20, t_slot), (0, shallow)],
        "y+": [(0, t_slot)], "y-": [(0, t_slot)]})
    frames, _, grooves = g.profile_frames(curves, size=(10.0, 12.0))
    check(slot_names(frames) == EXPECTED["p40x80-b10"], f"40x80: slot frames {slot_names(frames)}")
    check(len(grooves) == 2 and all("1.00 mm deep, shallower than the slot's 12 mm" in g_ for g_ in grooves),
          f"40x80: the grooves reported {grooves}")
    # The same section with no slot size: every opening a slot, as before.
    frames, _, grooves = g.profile_frames(curves)
    check(len(slot_names(frames)) == 8 and not grooves,
          f"40x80 without a slot size: {slot_names(frames)}, {grooves}")


def pieces_apart(g):
    """Two blocks 8.35 mm apart: the openings between them on y+ and y-
    run through the section; their neck fits the slot-6 opening."""
    curves = outline(-12, -5, -4.175, 5, {}) + outline(4.175, -5, 12, 5, {})
    frames, _, grooves = g.profile_frames(curves, size=(6.4, 9.9))
    check(slot_names(frames) == ["slot_y+_1", "slot_y-_1"] and not grooves,
          f"pieces apart: {slot_names(frames)}, {grooves}")


def core_bores(g):
    """Two cores of four arcs each, 5.5 mm wide, with the floors of their
    grooves round them; and three equal bores in a row with a chamber."""
    def arcs(x, y, radius, count):
        turn = 2 * math.pi / count
        return [{"type": "arc", "center": (x, y), "radius": radius,
                 "start": (x + radius * math.cos(i * turn), y + radius * math.sin(i * turn)),
                 "end": (x + radius * math.cos((i + 0.6) * turn), y + radius * math.sin((i + 0.6) * turn))}
                for i in range(count)]

    def bores(curves):
        return [(f[0], f[2][:2], f[5]["diameter"]) for f in g.profile_frames(curves)[0] if f[1] == "bore"]

    pieces = outline(-20, -10, 20, 10, {}) + arcs(17, 7, 1.5, 2)
    for x in (10, -10):
        pieces += arcs(x, 0, 3.55, 4) + arcs(x, 0, 2.75, 4)
    found = bores(pieces)
    check(found == [("core_1", [-10, 0], "5.5 mm"), ("core_2", [10, 0], "5.5 mm")], f"cores in pieces: {found}")
    row = outline(-30, -10, 30, 10, {}) + [{"type": "circle", "center": (x, 0), "radius": r}
                                           for x, r in ((20, 2.15), (0, 2.15), (-20, 2.15), (10, 1.0))]
    found = bores(row)
    check(found == [("core", [0.0, 0.0], "4.3 mm"), ("core_1", [-20, 0], "4.3 mm"), ("core_2", [20, 0], "4.3 mm")],
          f"three cores in a row: {found}")


def slot_size(g):
    """build.slot's opening and depth, else the system's slot width."""
    check(g.slot_size({"slot": {"opening": "8.2 mm", "depth": "12.25 mm"}}) == (8.2, 12.25),
          "slot_size of build.slot")
    check(g.slot_size({"system": {"type": "I", "slot": 8}, "slot": {"depth": 9}}) == (8.0, 9.0),
          "slot_size from the system's slot width")
    check(g.slot_size({}) == (None, None), "slot_size of nothing")


def section_of(design):
    """The curves of the sketch the profile's extrusion uses."""
    features = design.get("features") or []
    sketch_uid = next((f["profiles"][0]["sketch"] for f in features
                       if f.get("type") == "extrude" and f.get("profiles")), None)
    sketch = next((f for f in features if f.get("uid") == sketch_uid), None)
    if sketch is None:
        return None
    points = {e["id"]: e["at"] for e in sketch.get("entities", []) if e.get("type") == "point"}
    curves = []
    for e in sketch.get("entities", []):
        kind = e.get("type")
        if e.get("construction") or kind == "point":
            continue
        if kind == "line":
            curves.append({"type": "line", "start": points[e["start"]], "end": points[e["end"]]})
        elif kind == "circle":
            curves.append({"type": "circle", "center": points[e["center"]], "radius": e["radius"]})
        elif kind == "arc":
            c, s = points[e["center"]], points[e["start"]]
            curves.append({"type": "arc", "center": c, "radius": ((s[0] - c[0]) ** 2 + (s[1] - c[1]) ** 2) ** 0.5,
                           "start": s, "end": points[e["end"]]})
        elif kind == "spline":
            curves.append({"type": "spline", "degree": e["degree"], "control": [points[p] for p in e["control"]],
                           "weights": e.get("weights") or [], "knots": e.get("knots") or []})
        else:
            return None
    return curves


def library(g, folder):
    """The generated library's profiles: the reported ones' slot frames as
    EXPECTED, the others' as their manifest lists them."""
    with open(os.path.join(folder, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    seen = set()
    for component in manifest.get("components", []):
        build = component.get("build") or {}
        if build.get("role") != "profile" or not build.get("system"):
            continue
        with open(os.path.join(folder, component["path"]), encoding="utf-8") as f:
            curves = section_of(json.load(f))
        if not curves:
            continue
        found = slot_names(g.profile_frames(curves, size=g.slot_size(build))[0])
        name = component["id"]
        listed = [f["name"] for f in build.get("frames") or [] if f.get("kind") == "slot"]
        wanted = EXPECTED.get(name, listed)
        seen.add(name)
        check(found == wanted, f"{name}: slot frames {found}, not {wanted}")
    for name in EXPECTED:
        check(name in seen, f"{name} is not in the library at {folder}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--libraries", required=True)
    parser.add_argument("--library-only", action="store_true",
                        help="the generated library's sections (MITCAD_PROFILES_LIBRARY) instead of the drawn ones")
    args = parser.parse_args()
    if args.library_only:
        folder = os.environ.get("MITCAD_PROFILES_LIBRARY", "")
        if not folder:
            print("profile slot frames: skipped (set MITCAD_PROFILES_LIBRARY to the generated parts library's folder)")
            return
        if not os.path.isfile(os.path.join(folder, "mitcad-library.json")):
            sys.exit(f"MITCAD_PROFILES_LIBRARY is {folder}, which has no mitcad-library.json")
        library(load(args.libraries), folder)
        print(f"profile slot frames: the generated library at {folder} read")
    else:
        g = load(args.libraries)
        plate_160x16(g)
        profile_40x80(g)
        pieces_apart(g)
        core_bores(g)
        slot_size(g)
    if FAILURES:
        print("\n".join(FAILURES))
        sys.exit(f"profile slot frames: {len(FAILURES)} failures")
    print("profile slot frames: ok")


if __name__ == "__main__":
    main()

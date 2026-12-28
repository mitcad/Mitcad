# SPDX-License-Identifier: MIT
"""Wings of several sections (mitcad#7196) with the real kernel.

First tests/wing_sections.json, then on the ticket's reference wing (three
panels, 300 mm of 2415 to 150 mm of 0010, 1000 mm a side) and on wings with
an elliptical chord distribution:

- `reference`: both halves 2000 mm in all, the volume, the center and the
  sections of the airfoils' formulas inside the panels and at the stations;
- `shared_station`: one station's chord changed: both panels beside it follow
  and still touch, the third stays;
- `linked`: chords and airfoils that follow the station before or the root;
- `mixed_files`: an airfoil from a coordinate file between NACA ones;
- `split_blend`: a panel between two airfoils split: its volume, its sections
  and a hole in the wing's end stay;
- `bodies`: panels, halves and one solid of the same wing, each closed;
- `elsewhere`: what stands on a face and on a station of one panel stays
  through an insert, a removal and a chord of another;
- `arc_law`, `arc_split`, `arc_inner`: an elliptical chord against
  docs/wings.md's law beside an even one, split, and outside an even panel,
  saved and opened again.

The expected numbers are wing_shapes.py's, from the airfoils' formulas and
docs/wings.md's definitions; nothing here was read from the program.

  python3 wing-sections-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math
import os

from reported_designs import check, timed_run
from wing_shapes import (NARROWS, WIDENS, Panel, Station, Steps, Wing, again, check_near, check_sound, coordinates,
                         naca, reference_definition, reference_wing, run_cases)

HERE = os.path.dirname(os.path.abspath(__file__))
# A split keeps the shape within 0.000 002 of the chord on each surface.
SPLIT = 1e-5


def script(cli, work):
    """tests/wing_sections.json as it is."""
    done = timed_run("wing_sections.json", [cli, "run", os.path.join(HERE, "tests", "wing_sections.json")], cwd=work)
    check(done.returncode == 0, f"wing_sections.json ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")


def check_stations(info, wanted, what):
    """`wing_info`'s stations: place, chord, incidence and airfoil."""
    check(len(info["stations"]) == len(wanted), f"{what}: {len(info['stations'])} stations")
    for i, (told, (at, chord, incidence, name)) in enumerate(zip(info["stations"], wanted)):
        check_near(told["at"], at, 1e-6, f"{what}: station {i}'s place")
        check_near(told["chord"], chord, 1e-6, f"{what}: station {i}'s chord")
        check_near(told["incidence_angle"], math.radians(incidence), 1e-9, f"{what}: station {i}'s incidence")
        check(told["profile"] == name, f"{what}: station {i} has {told['profile']}, not {name}")


def stations_of(wing):
    return [(z, s.chord, s.incidence, f"NACA {s.code}") for z, s in zip(wing.z, wing.stations)]


def reference(cli, work):
    """The ticket's reference configuration: four profiles a side, 2000 mm."""
    wing, s = reference_wing(), Steps()
    s.add(reference_definition(symmetry="both"))
    s.good("F1")
    x, y, _ = wing.center()
    # Three faces of each panel and the two ends; its middle at the root.
    s.volume("F1.b0", 2 * wing.volume(), faces=20)
    s.expect(body="F1.b0", center=[round(x, 4), round(y, 4), 0], tolerance=0.01)
    s.expect(body="F1.b0", min=[None, None, -1000], max=[None, None, 1000], tolerance=1e-6)
    s.query("info", "wing_info", uid="F1")
    s.sound("checked", ["F1.b0"])
    # At the root, inside every panel, at both stations between them and at
    # the ends; inside the mirrored half too.
    for z, panel in ((0.0, None), (200.0, None), (400.0, None), (575.0, "p2"), (750.0, "p2"), (900.0, "p3")):
        s.section(wing, "F1", "F1.b0", z, 2, panel)
    s.section(wing, "F1", "F1.b0", 900.0, 2, "p3", side=-1)
    s.section(wing, "F1", "F1.b0", 1000.0, 2, "p3", end=True)
    a = s.run(cli, work, "reference")
    info = a["info"]
    for key, value in (("half_span", 1000), ("half_span_with_tip", 1000), ("wingspan", 2000),
                       ("planform_area", 2 * (560 * 200 + 460 * 175 + 350 * 125))):
        check_near(info[key], value, 1e-6, key)
    check_stations(info, stations_of(wing), "the reference wing")
    check([p["name"] for p in info["panels"]] == ["Inner", "Middle", "Outer"]
          and len(info["mirrored_panels"]) == 3, "the reference wing's panels")
    check_sound(a["checked"], 1, "the reference wing")


def shared_station(cli, work):
    """Station 1 belongs to two panels: its chord moves both, and nothing
    opens between them."""
    before, after = reference_wing(), reference_wing()
    after.stations[1].chord = 235.0
    s = Steps()
    s.add(reference_definition())
    s.add(again(reference_definition(), center=[1000, 0], bodies="panels"))
    for i in range(3):
        s.volume(f"F2.b{i + 1}", before.panel_volume(i))
    s.expect(body="F2.b3", keep="outer")
    s.cmd("set_parameter", name="Chord1", value=235)
    s.volume("F1.b0", after.volume(), faces=11, has_edge="E{F1:upper|F1:upper(p2)}")
    for i in range(2):
        s.volume(f"F2.b{i + 1}", after.panel_volume(i))
    s.expect(body="F2.b3", volume_kept="outer", tolerance=1e-9)
    for z, panel in ((300.0, None), (400.0, None), (500.0, "p2")):
        s.section(after, "F1", "F1.b0", z, 3, panel)
    s.sound("checked", ["F1.b0", "F2.b1", "F2.b2", "F2.b3"])
    # The two panels' own faces at the station lie on each other: the same
    # area in the same plane, and no overlap.
    for body, face in (("F2.b1", "F2:end(p1)"), ("F2.b2", "F2:start(p2)")):
        s.expect(query={"query": "faces", "body": body},
                 some={"names": [face], "area": round(after.area(400.0), 4)}, tolerance=1e-4)
    s.expect(query={"query": "minimum_distance", "first": [{"body": "F2.b1"}], "second": [{"body": "F2.b2"}]},
             result={"touching": True})
    s.expect(query={"query": "interference", "bodies": ["F2.b1", "F2.b2"]}, result={"pairs": []})
    check_sound(s.run(cli, work, "shared-station")["checked"], 4, "after the chord of a station")


def linked(cli, work):
    """Chords left out follow the station before; `previous` and `root`
    follow through more than one station."""
    def made(chord, root, own):
        codes = (f"24{root}", f"24{root}", f"00{own}", f"00{own}", f"24{root}")
        return Wing([Station(c, code) for c, code in zip((300, 300, chord, chord, 150), codes)],
                    [Panel(200), Panel(150, 5), Panel(150, 5), Panel(100, 20, 6)])

    def told(wing, key):
        s.good("F1")
        s.volume("F1.b0", wing.volume())
        s.query(key, "wing_info", uid="F1")
        wings[key] = wing

    wings, s = {}, Steps()
    s.add({"type": "wing", "plane": "xy", "root_chord": 300, "operation": "new_body",
           "root_profile": dict(naca("2415"), thickness_ratio="RootThick = 15 %"),
           "sections": [
               {"id": "p1", "span": 200},
               {"id": "p2", "span": 150, "sweep_angle": "5 deg", "chord": "Chord2 = 220 mm",
                "profile": dict(naca("0012"), thickness_ratio="Thick2 = 12 %")},
               {"id": "p3", "span": 150, "sweep_angle": "5 deg", "profile": "previous"},
               {"id": "p4", "span": 100, "sweep_angle": "20 deg", "dihedral_angle": "6 deg", "chord": 150,
                "profile": "root"}]})
    told(made(220, 15, 12), "first")
    s.cmd("set_parameter", name="Chord2", value=200)
    told(made(200, 15, 12), "chord")
    s.cmd("set_parameter", name="Thick2", value=0.10)
    told(made(200, 15, 10), "own")
    s.cmd("set_parameter", name="RootThick", value=0.13)
    told(made(200, 13, 10), "root")
    s.section(wings["root"], "F1", "F1.b0", 425.0, 2, "p3")
    s.section(wings["root"], "F1", "F1.b0", 550.0, 2, "p4")
    s.sound("checked", ["F1.b0"])
    a = s.run(cli, work, "linked")
    for key, wing in wings.items():
        check_stations(a[key], stations_of(wing), f"linked stations ({key})")
    check_sound(a["checked"], 1, "a wing with linked stations")


def mixed_files(cli, work):
    """A coordinate file's section at two stations between NACA ones. The
    file has the points of a 0014, so that its shape is known; the wing knows
    it only as a file."""
    wing = Wing([Station(300, "2415", 1), Station(250, "0014", 1), Station(200, "0014", 0), Station(140, "2410", -1)],
                [Panel(300), Panel(250, 8, 3), Panel(200, 20, 6)])
    s = Steps()
    s.add({"type": "wing", "plane": "xy", "root_chord": 300, "incidence_angle": "1 deg", "symmetry": "both",
           "root_profile": naca("2415"), "operation": "new_body",
           "sections": [
               {"id": "p1", "span": 300, "chord": 250,
                "profile": {"type": "file", "name": "Made Section", "text": coordinates("MADE SECTION", "0014")}},
               {"id": "p2", "span": 250, "chord": 200, "sweep_angle": "8 deg", "dihedral_angle": "3 deg",
                "incidence_angle": "0 deg"},
               {"id": "p3", "span": 200, "chord": 140, "sweep_angle": "20 deg", "dihedral_angle": "6 deg",
                "incidence_angle": "-1 deg", "profile": naca("2410")}]})
    s.good("F1")
    s.volume("F1.b0", 2 * wing.volume(), faces=20)
    s.query("info", "wing_info", uid="F1")
    # A curve through a file's points is within 0.000 01 of the chord of them.
    # Between a file's and a formula's section the points that belong together
    # are told by the length along the file's outline (docs/airfoils.md, "The
    # fit"), here by the formula's own station: 0.000 03 of the chord apart.
    for z, panel, within in ((300.0, None, 0.003), (425.0, "p2", 0.003), (150.0, None, 0.02), (650.0, "p3", 0.02)):
        s.section(wing, "F1", "F1.b0", z, 2, panel, within=within)
    s.sound("checked", ["F1.b0"])
    a = s.run(cli, work, "mixed-files")
    names = [station["profile"] for station in a["info"]["stations"]]
    check(names == ["NACA 2415", "Made Section", "Made Section", "NACA 2410"], f"the stations' airfoils: {names}")
    check_sound(a["checked"], 1, "a wing of NACA and file sections")


def split_blend(cli, work):
    """The outer panel goes from 2410 to 0010, the inner one from 2415 to
    2412: at a split there is a section no code names."""
    wing, s = reference_wing(), Steps()
    s.add(reference_definition())
    x, y = wing.on_chord(1000.0, 0.35)
    s.add({"type": "cylinder", "plane": {"body": "F1.b0", "face": "F1:tip"}, "center": [round(x, 3), round(y, 3)],
           "diameter": 4, "height": -20, "operation": "cut", "participants": ["F1.b0"]})
    hole = math.pi * 4 * 20

    def same(faces):
        s.good("F1")
        s.good("F2")
        s.volume("F1.b0", wing.volume() - hole, faces=faces, has_face="F1:tip")

    same(13)
    s.expect(body="F1.b0", keep="whole")
    places = ((160.0, "p1"), (280.0, "p1"), (800.0, "p3"), (850.0, "p3"), (930.0, "p3"))
    for z, panel in places:
        s.section(wing, "F1", "F1.b0", z, 3, None if panel == "p1" else panel)
    s.cmd("edit_wing_sections", uid="F1", op="split", section="p3", at_ratio="40 %")
    same(16)
    s.expect(body="F1.b0", volume_kept="whole", tolerance=SPLIT)
    s.cmd("edit_wing_sections", uid="F1", op="split", section="p1", at_ratio="55 %")
    same(19)
    s.expect(body="F1.b0", volume_kept="whole", tolerance=SPLIT)
    # The new parts are the inner ones: p4 up to 850 mm, p5 up to 220 mm.
    for (z, _), panel in zip(places, ("p5", None, "p4", "p4", "p3")):
        s.section(wing, "F1", "F1.b0", z, 3, panel)
    s.query("info", "wing_info", uid="F1")
    s.sound("checked", ["F1.b0"])
    a = s.run(cli, work, "split-blend")
    stations = a["info"]["stations"]
    check([station["id"] for station in stations] == ["root", "p5", "p1", "p2", "p4", "p3"],
          f"the stations: {stations}")
    for station, z in zip(stations, (0.0, 220.0, 400.0, 750.0, 850.0, 1000.0)):
        check_near(station["at"], z, 1e-6, f"{station['id']}'s place")
        check_near(station["chord"], wing.chord(z), 1e-6, f"{station['id']}'s chord")
        check_near(station["incidence_angle"], math.radians(wing.angle(z)), 1e-9, f"{station['id']}'s incidence")
        for value, wanted in zip(station["point"], (*wing.quarter(z), z)):
            check_near(value, wanted, 1e-6, f"{station['id']}'s quarter chord")
    check_sound(a["checked"], 1, "a wing split twice")


def bodies(cli, work):
    """The same wing in one solid, in halves and in panels."""
    wing, s = reference_wing(), Steps()
    plain = reference_definition(symmetry="both")
    s.add(plain)
    s.volume("F1.b0", 2 * wing.volume())
    s.edit("F1", again(plain, bodies="halves"))
    s.expect(bodies=2)
    for uid, face in (("F1.b0", "F1:root"), ("F1.b500000", "F1:root(m)")):
        s.volume(uid, wing.volume(), faces=11, has_face=face)
    s.sound("halves", ["F1.b0", "F1.b500000"])
    s.edit("F1", again(plain, bodies="panels"))
    s.expect(bodies=6)
    for i, name in enumerate(("Inner", "Middle", "Outer")):
        for uid, end in ((f"F1.b{i + 1}", ""), (f"F1.b{500001 + i}", " (mirrored)")):
            s.volume(uid, wing.panel_volume(i), faces=5)
            s.expect(query={"query": "bodies"}, some={"uid": uid, "name": f"Wing1 {name}{end}"})
    everything = [f"F1.b{n + i}" for n in (1, 500001) for i in range(3)]
    s.sound("panels", everything)
    s.expect(query={"query": "interference", "bodies": everything}, result={"pairs": []})
    s.edit("F1", again(plain, bodies="joined"))
    s.expect(bodies=1)
    s.volume("F1.b0", 2 * wing.volume(), faces=20)
    s.sound("joined", ["F1.b0"])
    a = s.run(cli, work, "bodies")
    for key, count in (("halves", 2), ("panels", 6), ("joined", 1)):
        check_sound(a[key], count, f"the wing in {key}")


def elsewhere(cli, work):
    """A hole in the first panel's inner face and one in its face at the
    station, and a sketch of that station's edge on a joined wing."""
    wing, s = reference_wing(), Steps()
    s.add(reference_definition(bodies="panels"))
    s.add(again(reference_definition(), center=[1000, 0]))
    at = [round(v, 3) for v in wing.on_chord(400.0, 0.4)]
    for face, center in (("F1:root", [40, 5]), ("F1:end(p1)", at)):
        s.add({"type": "cylinder", "plane": {"body": "F1.b1", "face": face}, "center": center, "diameter": 6,
               "height": -30, "operation": "cut", "participants": ["F1.b1"]})
    s.add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 400}})
    s.cmd("sketch.create", plane="F5")
    s.cmd("sketch.project", sketch="F6", source="E{F2:upper|F2:upper(p2)}", body="F2.b0", linked=True)

    def stays(key):
        for feature in ("F1", "F2", "F3", "F4", "F5", "F6"):
            s.good(feature)
        # Two holes of 6 mm, 30 mm deep.
        s.volume("F1.b1", wing.panel_volume(0) - 2 * math.pi * 9 * 30, faces=9)
        s.expect(body="F1.b1", keep=key) if key == "before" else s.expect(
            body="F1.b1", volume_kept="before", tolerance=1e-9)
        s.query(key, "sketch", uid="F6")

    stays("before")
    for uid in ("F1", "F2"):
        s.cmd("edit_wing_sections", uid=uid, op="insert", section="p3")
    s.expect(bodies=5)
    stays("insert")
    s.cmd("set_parameter", name="Chord2", value=180)
    stays("chord")
    for uid in ("F1", "F2"):
        s.cmd("edit_wing_sections", uid=uid, op="remove", section="p4")
    s.expect(bodies=4)
    stays("remove")
    a = s.run(cli, work, "elsewhere")

    def points(answer):
        return {e["id"]: e["at"] for e in answer["entities"] if e["type"] == "point"}

    before = points(a["before"])
    check(len(before) > 3, f"the station's edge has {len(before)} points in the sketch")
    # The edge ends at the leading and at the trailing edge of the station.
    upper = [(1000 + x, y) for x, y in wing.section(400.0, pick=(0, wing.count))[0]]
    for end in upper:
        check(min(math.dist(end, p) for p in before.values()) < 0.002, f"no end of the station's edge at {end}")
    for key in ("insert", "chord", "remove"):
        after = points(a[key])
        check(after.keys() == before.keys(), f"{key}: the sketch's points are others")
        check(max(math.dist(after[k], before[k]) for k in before) < 1e-6, f"{key}: the station's edge moved")


# ---- an elliptical chord distribution ----

def tapered(arc=None, chords=(300, 150)):
    return Wing([Station(chords[0], "2412", 1), Station(chords[1], "0010", -2)], [Panel(400, 10, 4, arc)])


def tapered_definition(distribution=None, chords=(300, 150), **fields):
    section = {"id": "p1", "span": 400, "sweep_angle": "10 deg", "dihedral_angle": "4 deg", "chord": chords[1],
               "incidence_angle": "-2 deg", "profile": naca("0010")}
    if distribution:
        section["chord_distribution"] = distribution
    return {"type": "wing", "plane": "xy", "symmetry": "both", "root_chord": chords[0], "incidence_angle": "1 deg",
            "root_profile": naca("2412"), "sections": [section], "operation": "new_body", **fields}


def arc_law(cli, work):
    """The chords of an even, a narrowing and a widening elliptical panel at
    both ends and between them. Every section goes through the formulas'
    points on the chord c(s)^2 = (1 - s^2) cA^2 + s^2 cB^2."""
    # The law itself, by the numbers of docs/wings.md.
    half = tapered(NARROWS).chord(200.0)
    check_near(half, math.sqrt(0.75 * 300 ** 2 + 0.25 * 150 ** 2), 1e-9, "the narrowing chord at half the span")
    check_near(tapered(WIDENS, (150, 300)).chord(200.0), half, 1e-9, "the widening one, seen from its outer end")
    cases = [("linear", tapered(), tapered_definition({"type": "linear"})),
             ("elliptical", tapered(NARROWS), tapered_definition({"type": "elliptical"})),
             ("widening", tapered(WIDENS, (150, 300)), tapered_definition({"type": "elliptical"}, (150, 300)))]
    for name, wing, definition in cases:
        s = Steps()
        s.add(definition)
        s.good("F1")
        s.volume("F1.b0", 2 * wing.volume(), faces=8)
        for share in (0.0, 0.125, 0.25, 0.5, 0.75, 0.9):
            s.section(wing, "F1", "F1.b0", 400 * share, 2)
        s.section(wing, "F1", "F1.b0", 400.0, 2, end=True)
        s.section(wing, "F1", "F1.b0", 300.0, 2, side=-1)
        s.query("info", "wing_info", uid="F1")
        s.query("feature", "feature", uid="F1")
        s.sound("checked", ["F1.b0"])
        a = s.run(cli, work, f"arc-law-{name}")
        check_near(a["info"]["planform_area"], 2 * wing.planform(), 0.01, f"{name}: the planform's area")
        kind = "linear" if name == "linear" else "elliptical"
        check(a["info"]["panels"][0]["chord_distribution"] == kind, f"{name}: {a['info']['panels'][0]}")
        kept = a["feature"]["def"]["sections"][0].get("chord_distribution")
        check(kept == (None if name == "linear" else {"type": "elliptical"}), f"{name}: the definition keeps {kept}")
        check_sound(a["checked"], 1, f"a panel with a {name} chord")


def values_of(parameters):
    rows = parameters if isinstance(parameters, list) else parameters["parameters"]
    return {row["name"]: row["value"] for row in rows}


def arc_split(cli, work):
    """The two parts of an elliptical panel are the panel: their shares of the
    arc are written down, and splitting one of them again keeps it too."""
    wing, s = tapered(NARROWS), Steps()
    s.add(tapered_definition({"type": "elliptical"}))
    x, y = wing.on_chord(400.0, 0.35)
    s.add({"type": "cylinder", "plane": {"body": "F1.b0", "face": "F1:tip"}, "center": [round(x, 3), round(y, 3)],
           "diameter": 4, "height": -20, "operation": "cut", "participants": ["F1.b0"]})
    volume = 2 * wing.volume() - math.pi * 4 * 20
    s.volume("F1.b0", volume)
    s.expect(body="F1.b0", keep="whole")
    s.cmd("edit_wing_sections", uid="F1", op="split", section="p1", at_ratio="60 %")
    s.cmd("edit_wing_sections", uid="F1", op="split", section="p1", at_ratio="50 %")
    for feature in ("F1", "F2"):
        s.good(feature)
    s.volume("F1.b0", volume, has_face="F1:tip")
    s.expect(body="F1.b0", volume_kept="whole", tolerance=SPLIT)
    # p2 up to 240 mm, p3 up to 320 mm, p1 the rest.
    for z, panel in ((100.0, "p2"), (240.0, "p2"), (280.0, "p3"), (320.0, "p3"), (365.0, None)):
        s.section(wing, "F1", "F1.b0", z, 3, panel)
    s.query("info", "wing_info", uid="F1")
    s.query("feature", "feature", uid="F1")
    s.query("values", "parameters")
    s.sound("checked", ["F1.b0"])
    a = s.run(cli, work, "arc-split")
    for station, z in zip(a["info"]["stations"], (0.0, 240.0, 320.0, 400.0)):
        check_near(station["at"], z, 1e-6, f"{station['id']}'s place")
        check_near(station["chord"], wing.chord(z), 1e-6, f"{station['id']}'s chord")
    values = values_of(a["values"])
    for section, wanted in zip(a["feature"]["def"]["sections"], ((0.0, 0.6), (0.6, 0.8), (0.8, 1.0))):
        kept = section["chord_distribution"]
        check(kept["type"] == "elliptical", f"{section['id']}: {kept}")
        for key, share in zip(("start_ratio", "end_ratio"), wanted):
            check_near(values.get(kept.get(key)), share, 1e-9, f"{section['id']}'s {key}")
    check_sound(a["checked"], 1, "an elliptical panel split twice")


def arc_inner(cli, work):
    """An inner panel of one chord and an elliptical outer one, saved, opened
    and changed."""
    def made(tip):
        return Wing([Station(240, "2412"), Station(240, "2412"), Station(tip, "2412", -2)],
                    [Panel(300), Panel(400, 6, 3, NARROWS)])

    wing, s = made(90), Steps()
    s.add({"type": "wing", "plane": "xy", "symmetry": "both", "root_chord": 240, "root_profile": naca("2412"),
           "operation": "new_body",
           "sections": [{"id": "p1", "span": 300, "chord_distribution": {"type": "elliptical"}},
                        {"id": "p2", "span": 400, "chord": "TipChord = 90 mm", "sweep_angle": "6 deg",
                         "dihedral_angle": "3 deg", "incidence_angle": "-2 deg",
                         "chord_distribution": {"type": "elliptical"}}]})

    def whole(wing):
        s.good("F1")
        s.volume("F1.b0", 2 * wing.volume(), faces=14)
        # Equal end chords give a constant one, whatever the distribution.
        for z, panel in ((150.0, None), (300.0, None), (450.0, "p2"), (600.0, "p2")):
            s.section(wing, "F1", "F1.b0", z, 2, panel)
        s.section(wing, "F1", "F1.b0", 700.0, 2, "p2", end=True)

    whole(wing)
    s.expect(body="F1.b0", keep="made")
    design = os.path.join(work, "arc-inner.mitcad")
    s.run(cli, work, "arc-inner", save=design)
    s = Steps()
    whole(wing)
    s.query("info", "wing_info", uid="F1")
    s.cmd("set_parameter", name="TipChord", value=60)
    whole(made(60))
    s.sound("checked", ["F1.b0"])
    a = s.run(cli, work, "arc-inner-opened", design=design)
    check(a["info"]["panels"][1]["chord_distribution"] == "elliptical", "the distribution after opening")
    check_sound(a["checked"], 1, "an elliptical outer panel")


CASES = (script, reference, shared_station, linked, mixed_files, split_blend, bodies, elsewhere,
         arc_law, arc_split, arc_inner)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()

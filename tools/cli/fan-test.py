# SPDX-License-Identifier: MIT
"""Fans with the real kernel (mitcad#8138), through `mitcad-cli mcp`: axial,
ducted and radial, their rotors and housings measured, cut, exported and read
back. The session and the design are propeller-test.py's.

    python3 fan-test.py --cli <mitcad-cli> --work <folder> --case <case>

- rotor: the tip along the duct, a swept and leaning blade, a curved plate, a
  motor cup, a D-shaped bore, screw holes, uneven spacing and a tip ring; and a
  propeller as 0.99.0 wrote it.
- housing: a 120 mm axial fan in its frame, and a 70 mm ducted fan with stator,
  spinner, nozzle and the opening for its wires.
- blower: a wheel curved backward, straight and forward, with and without a
  shroud and splitters, in its spiral with the lid, both ways round.
- recompute: size, blade count, tip gap and parts changed under features that
  stand on the rotor and on the housing; undo, redo, opened again, STEP, 3MF.
- validation: what makes no fan is refused in words and leaves nothing.
- study: a fan of each type read back and solved by a Fan study; its curve in a
  cooling study.
- mcp: made and edited by the commands an agent has, with the reference's own
  examples.
"""

import argparse
import importlib.util
import json
import math
import os
import sys
import zipfile
from xml.etree import ElementTree

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("propeller_test",
                                              os.path.join(HERE, "propeller-test.py"))
shared = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shared)
check, near, within = shared.check, shared.near, shared.within

# The kernel's own lengths, mm.
EXACT = 1e-3


class Design(shared.Design):
    def start(self, kind, **asked):
        """What fan_start gives, on the XY plane; `change` alters it."""
        change = asked.pop("change", None)
        found = self.query({"query": "fan_start", "kind": kind, **asked})
        check(not found["dropped"], f"{kind} {asked}: dropped {found['dropped']}")
        definition = {**found["definition"], "plane": "xy"}
        if change:
            change(definition)
        return definition

    def fan(self, uid="F1"):
        return self.query({"query": "fan", "uid": uid})

    def places(self, body):
        """Each face's geometry by its names."""
        return {name: face for face in self.face_list(body, geometry=True)
                for name in face["names"]}

    def radius(self, body, face):
        """Of a round face about the z axis."""
        places = self.places(body)
        found = places.get(face)
        check(found and found["surface"] == "cylinder", f"{face} of {body}: {found or sorted(places)}")
        within(math.hypot(*found["origin"][:2]), 0, EXACT, f"the axis of {face}")
        return found["radius"]

    def apart(self, a, b):
        """The least distance of two bodies."""
        return self.query({"query": "measure", "a": {"body": a}, "b": {"body": b}})[
            "between"]["distance"]

    def whole(self, body, pieces=24, even=False):
        """A body's volume, held against its sections along z: a solid that is
        turned inside out or open has another one. A section of splined blades
        or vanes takes near half a second, and 21 to 27 of them were measured
        within 0.005 of the volume: more only make the test long.
        `even`: from one end of a flat or round face to the next the section
        stays or changes evenly, so that the one in the middle is enough."""
        found = self.bodies()[body]
        low, high = found["bbox"]["min"][2], found["bbox"]["max"][2]
        # From one flat face across z to the next: there the section jumps, and
        # a floor is thinner than an even step.
        levels, bends = [low, high], []
        for face in self.places(body).values():
            box = face["bbox"]
            if box["max"][2] - box["min"][2] < EXACT:
                levels.append(0.5 * (box["min"][2] + box["max"][2]))
            elif even and face["surface"] in ("plane", "cylinder", "cone"):
                bends += [box["min"][2], box["max"][2]]
        # Where it only bends, a hair beside another level tells nothing more.
        for bend in bends:
            if all(abs(bend - level) > 0.2 for level in levels):
                levels.append(bend)
        levels.sort()
        total = 0
        for start, end in zip(levels, levels[1:]):
            if end - start < EXACT:
                continue
            parts = 1 if even else max(3, round(pieces * (end - start) / (high - low)))
            step = (end - start) / parts
            total += step * sum(self.cut(body, 0, level=start + (i + 0.5) * step)["area"] or 0
                                for i in range(parts))
        near(total, found["volume"], 0.02, f"the sections of {body}")
        return found["volume"]


# ---- rotor ----

def plate(radius, chord, angle, **fields):
    return {"radius": radius, "blade_angle": f"{angle} deg",
            "section": {"type": "plate", "chord": chord, "thickness": 1.5}, **fields}


def rotor(session):
    """The rotor alone: every face where its value says, and the volume of
    what is added and cut. Sections 2.5 mm apart: over blades 10 to 13 mm high
    they miss at most 0.8 % of a volume here, by calculation for each hub and
    any place of the blades along it, and those through blades take the time."""
    design = Design(session)
    flat = [plate(20, 14, 40), plate(50, 14, 40)]
    uid = design.add({"type": "fan", "kind": "axial", "plane": "xy", "diameter": 100, "count": 4,
                      "hub": {"type": "plain", "diameter": 40, "length": 20}, "stations": flat,
                      "twist_axis_ratio": 0.5, "operation": "new_body"})
    body = f"{uid}.b0"
    disk = math.pi * 20 ** 2 * 20
    plain = design.whole(body, 8)
    # Four plates 1.5 mm thick and 14 long, whose noses, rounded over 3.4 mm,
    # take a tenth of that off, from the hub's surface to the cylinder of the
    # diameter.
    near(plain - disk, 4 * (1.5 * 14 - 0.1 * 1.5 * 3.4) * 30, 0.01, "four flat plates")
    # The whole tip lies on one cylinder: the same gap everywhere.
    for number in range(1, 5):
        within(design.radius(body, f"{uid}:blade{number}_tip"), 50, EXACT, "the tip")

    # Swept and leaning: as much of the same plates.
    moved = [flat[0], plate(50, 14, 40, sweep=8, lean=3)]
    design.edit(uid, stations=moved)
    near(design.whole(body, 8) - disk, plain - disk, 0.05, "a swept and leaning blade")
    within(design.radius(body, f"{uid}:blade2_tip"), 50, EXACT, "a swept blade's tip")
    tip = design.blade(uid)["tip"]
    within(tip[1], -8, EXACT, "the sweep, against the way the blade moves")
    within(tip[2], 3, EXACT, "the lean")

    # Bent plates.
    for station in moved:
        station["section"]["camber_ratio"] = 0.08
    design.edit(uid, stations=moved)
    bent = design.whole(body, 8)
    near(bent - disk, 1.017 * (plain - disk), 0.05, "a curved plate")

    # A tip ring, whose outside is the diameter.
    design.edit(uid, ring={"width": 14, "thickness": 2})
    ringed = design.whole(body, 8)
    ring = math.pi * (50 ** 2 - 48 ** 2) * 14
    check(ring - 4 * 1.6 * 15 * 2 <= ringed - bent < ring, f"the ring adds {ringed - bent}")
    within(design.radius(body, f"{uid}:ring_outside"), 50, EXACT, "the ring")
    check(not [name for name in design.faces(body) if name.endswith("_tip")], "tips in the ring")

    # Without the ring: a cup, a D-shaped bore and four screw holes, each its
    # own volume less.
    design.edit(uid, ring=None, hub={"type": "cup", "inner_diameter": 36, "depth": 17,
                                     "wall": 2, "open": "back"})
    hub = math.pi * (20 ** 2 * 19 - 18 ** 2 * 17)
    cup = design.whole(body, 8)
    near(cup - hub, bent - disk, 0.05, "the blades on a motor cup")
    within(design.places(body)[f"{uid}:cup_floor"]["origin"][2], 7.5, EXACT, "the cup's floor")
    design.edit(uid, bore={"diameter": 5, "across_flat": 4.5},
                screws={"count": 4, "circle_diameter": 16, "diameter": 3})
    half = math.acos(2 / 2.5)
    hole = math.pi * 2.5 ** 2 - 2.5 ** 2 * (half - math.sin(half) * math.cos(half))
    near(cup - design.whole(body, 8), 2 * (hole + 4 * math.pi * 1.5 ** 2), 5e-3, "the holes")

    # Unevenly spaced and still balanced: each blade where the query says.
    design.edit(uid, count=5, spacing_angle="6 deg")
    report = design.fan(uid)
    angles = [math.radians(angle) for angle in report["blade_angles_deg"]]
    check(not report["evenly_spaced"] and len(angles) == 5, f"{report}")
    within(math.hypot(sum(map(math.cos, angles)), sum(map(math.sin, angles))), 0, 1e-9,
           "the balance")
    # Of the body: without a material the total has no mass and no center.
    center = design.query({"query": "properties", "bodies": [body]})["bodies"][0]["center_of_mass"]
    within(math.hypot(center[0], center[1]), 0, 0.02, "the center of mass")
    for angle in report["blade_angles_deg"]:
        check(design.cut(body, 40, angle)["area"], f"no blade at {angle} degrees")

    # A spinner of each shape.
    volumes = {"elliptical": 2 / 3, "parabolic": 1 / 2, "conical": 1 / 3}
    design.edit(uid, bore=None, screws=None, spacing_angle=None,
                hub={"type": "plain", "diameter": 40, "length": 20})
    without = design.whole(body, 8)
    for shape, share in volumes.items():
        design.edit(uid, hub={"type": "spinner", "diameter": 40, "length": 20,
                              "nose_length": 30, "nose": shape})
        near(design.whole(body, 20) - without, share * math.pi * 20 ** 2 * 30, 5e-3, shape)

    # A propeller as 0.99.0 wrote it: nothing of what is new, the solid of the
    # reference, and the values and faces it had.
    old = Design(session)
    old.add(shared.propeller(output="separate", bore_diameter=None))
    kept = old.good("F1")
    check(not {"used_as", "least_thickness"} & set(kept), f"{kept}")
    check(not any({"sweep", "lean"} & set(station) for station in kept["stations"]), f"{kept}")
    # Diameter, count, hub (2), profile (3), pitch, tip, and of the stations
    # radius and diameter (2 × 2), radius, chord and thickness, and radius and
    # chord (2 × 2).
    check(len(old.parameters()) == 20, f"{old.parameters()}")
    blade = shared.reference.example()
    near(old.bodies()["F1.b1"]["volume"],
         blade.volume(20.0, shared.PIECES) + shared.rounding(14, 40), shared.VOLUME_SHARE,
         "the blade of 0.99.0")
    sides = ("upper", "lower", "trailing_edge")
    check(old.faces("F1.b1") == sorted(
        [f"F1:blade1_{side}" for side in sides] + [f"F1:blade1_shank_{side}" for side in sides]
        + ["F1:blade1_root"]), f"{old.faces('F1.b1')}")


# ---- housing ----

def housing(session):
    # A 120 mm axial fan.
    design = Design(session)
    uid = design.add(design.start("axial", size="120 mm"))
    turning, frame = f"{uid}.b0", f"{uid}.b1"
    names = {body["uid"]: body["name"] for body in design.bodies().values()}
    check(names == {turning: "Rotor", frame: "Housing"}, f"{names}")
    box = design.bodies()[frame]["bbox"]
    for axis in (0, 1):
        within(box["max"][axis] - box["min"][axis], 120, EXACT, "the frame's side")
    places = design.places(frame)
    corners = sorted((round(places[f"{uid}:frame_hole{i}"]["origin"][0], 3),
                      round(places[f"{uid}:frame_hole{i}"]["origin"][1], 3)) for i in range(1, 5))
    check(corners == [(-52.5, -52.5), (-52.5, 52.5), (52.5, -52.5), (52.5, 52.5)], f"{corners}")
    report = design.fan(uid)
    gap = design.radius(frame, f"{uid}:duct") - design.radius(turning, f"{uid}:blade1_tip")
    within(gap, report["tip_gap"], EXACT, "the axial fan's gap")
    # They stand apart, by no more than the gap round the tips.
    apart = design.apart(turning, frame)
    check(0.3 < apart <= report["tip_gap"] + EXACT, f"rotor and frame are {apart} mm apart")
    design.whole(frame)
    # Struts at the inlet, straight and leaning the other way.
    definition = design.good(uid)
    definition["mount"]["side"] = "front"
    definition["frame"]["inset"] = "5 mm"
    definition["frame"]["depth"] = "26 mm"
    definition["mount"].pop("strut_angle")
    design.command({"cmd": "edit_feature", "uid": uid, "def": definition})
    design.good(uid)
    check(design.apart(turning, frame) > 0.3, "struts at the inlet")
    design.whole(frame)

    # A 70 mm ducted fan, with everything in it.
    ducted = Design(session)
    uid = ducted.add(ducted.start("ducted", size=70, **{"with": ["wires"]}))
    turning, duct = f"{uid}.b0", f"{uid}.b1"
    report = ducted.fan(uid)
    within(ducted.radius(duct, f"{uid}:duct") - ducted.radius(turning, f"{uid}:blade1_tip"),
           report["tip_gap"], EXACT, "the ducted fan's gap")
    apart = ducted.apart(turning, duct)
    check(0.2 < apart <= report["tip_gap"] + EXACT, f"rotor and duct are {apart} mm apart")
    faces = ducted.faces(duct)
    for part in ("lip", "nozzle", "tail", "motor_room", "vane5_upper", "wires_side1"):
        check(any(name.startswith(f"{uid}:{part}") for name in faces), f"no {part}: {faces}")
    ducted.whole(duct)
    ducted.whole(turning)
    # The outlet: nine tenths of the swept area, free round the tail.
    near(report["outlet_area"], 0.9 * report["swept_area"], 1e-9, "the outlet")
    back = ducted.bodies()[duct]["bbox"]["min"][2]
    solid = ducted.cut(duct, 0, level=ducted.places(duct)[f"{uid}:duct_back"]["origin"][2] + 0.01)
    check(solid["area"] and back < 0, f"{solid}")
    check(not report.get("notes"), f"{report.get('notes')}")
    ducted.edit(uid, count=10)
    check("divisible by 5" in " ".join(ducted.fan(uid)["notes"]), "ten blades and five vanes")
    # Counterclockwise it is the mirrored one.
    before = ducted.bodies()[duct]["volume"]
    ducted.edit(uid, rotation="counterclockwise")
    near(ducted.bodies()[duct]["volume"], before, 1e-3, "the mirrored duct")


# ---- blower ----

def blower(session):
    for blades, parts, turns in [("backward", ["shroud", "splitters"], "clockwise"),
                                 ("straight", [], "counterclockwise"),
                                 ("forward", ["shroud"], "clockwise")]:
        design = Design(session)
        uid = design.add(design.start("blower", size="80 mm", blades=blades,
                                      change=lambda d, t=turns: d.update(rotation=t),
                                      **{"with": parts}))
        wheel, spiral, lid = (f"{uid}.b{i}" for i in range(3))
        names = {body["uid"]: body["name"] for body in design.bodies().values()}
        check(names == {wheel: "Rotor", spiral: "Housing", lid: "Lid"}, f"{names}")
        # Blades, spiral and lid stand straight along z, and the shroud is a cone.
        for body in (wheel, spiral, lid):
            design.whole(body, even=True)
        within(design.radius(wheel, f"{uid}:wheel_rim"), 40, EXACT, "the wheel")
        faces = design.faces(wheel)
        shrouded = any(name.startswith(f"{uid}:shroud") for name in faces)
        check(shrouded == ("shroud" in parts), f"{blades}: {faces}")
        check(any("splitter" in name for name in faces) == ("splitters" in parts), f"{faces}")
        check(design.apart(wheel, spiral) > 0.5, f"{blades}: the wheel touches the spiral")
        check(design.apart(wheel, lid) > 0.3, f"{blades}: the wheel touches the lid")
        within(design.apart(spiral, lid), 0, 1e-6, "the lid on its housing")
        # The blade begins on the x axis. Its outer end stands behind that when
        # it is curved backward, seen the way the wheel turns: by the integral of
        # cot(angle) / r over the radius. Told by the blade's two sides, since its
        # ends are one face with the wheel's rim and the shroud's inlet.
        places = design.places(wheel)
        report = design.fan(uid)
        turn = 1 if turns == "clockwise" else -1
        farthest = max if blades == "forward" else min
        ends = [farthest(turn * places[f"{uid}:blade1_{side}"]["bbox"][end][1]
                         for end in ("min", "max")) for side in ("ahead", "behind")]
        within(math.asin(0.5 * sum(ends) / 40),
               {"backward": -0.947, "straight": 0, "forward": 0.048}[blades], 0.01,
               f"{blades}: the blade's outer end, rad")
        # The spiral: open at the outlet, where the query says it is.
        outlet, flow = report["scroll"]["outlet"], report["flow"]
        within(flow[0], 1, 1e-9, "the way it blows")
        # Beside the outlet the spiral reaches farther than the outlet's end.
        end = design.places(spiral)[f"{uid}:housing_outlet_end"]["bbox"]
        within(end["max"][0], outlet[0], EXACT, "the outlet's end")
        check(turn * outlet[1] < 0, f"{turns}: the outlet is at {outlet}")

    # The wheel without a housing, and an inlet on both sides.
    design.edit(uid, scroll=None, ears=None)
    check(list(design.bodies()) == [wheel], f"{design.bodies().keys()}")
    both = Design(session)

    def two(definition):
        definition["scroll"].pop("motor_hole_diameter")
        definition["scroll"]["both_inlets"] = True
        definition["scroll"]["outlet_angle"] = "90 deg"
    uid = both.add(both.start("blower", change=two))
    check(f"{uid}:inlet_back" in both.faces(f"{uid}.b1"), "the inlet in the back")
    within(both.fan(uid)["flow"][1], 1, 1e-9, "upward")


# ---- recompute ----

def meshes(path):
    """The volume of each of a 3MF file's meshes, mm³."""
    found = []
    with zipfile.ZipFile(path) as package:
        for name in package.namelist():
            if not name.endswith(".model"):
                continue
            root = ElementTree.fromstring(package.read(name))
            for mesh in (e for e in root.iter() if e.tag.split("}")[-1] == "mesh"):
                points = [tuple(float(v.get(axis)) for axis in "xyz")
                          for v in mesh.iter() if v.tag.split("}")[-1] == "vertex"]
                total = 0.0
                for triangle in (t for t in mesh.iter() if t.tag.split("}")[-1] == "triangle"):
                    a, b, c = (points[int(triangle.get(v))] for v in ("v1", "v2", "v3"))
                    total += (a[0] * (b[1] * c[2] - b[2] * c[1])
                              + a[1] * (b[2] * c[0] - b[0] * c[2])
                              + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6
                found.append(total)
    return sorted(found)


def recompute(session):
    design = Design(session)
    design.command({"cmd": "add_parameter", "name": "Swept", "expression": "70 mm", "unit": "mm"})
    definition = design.start("ducted", size=70)
    definition["diameter"] = "Swept"
    uid = design.add(definition)
    turning, duct = f"{uid}.b0", f"{uid}.b1"
    # A pin on the rotor's hub, and a foot on the duct's front.
    pin = design.add({"type": "cylinder", "plane": {"body": turning, "face": f"{uid}:hub_back"},
                      "center": [9, 0], "diameter": 3, "height": 1.5, "operation": "join",
                      "participants": [turning]})
    foot = design.add({"type": "box", "plane": {"body": duct, "face": f"{uid}:duct_back"},
                       "corner": [100, 0], "length": 5, "width": 5, "height": 5,
                       "operation": "new_body"})

    def stands(what):
        for feature in (uid, pin, foot):
            design.good(feature)
        names = [body["name"] for body in design.bodies().values()]
        check(names[:2] == ["Rotor", "Housing"], f"{what}: {names}")
        report = design.fan(uid)
        within(design.radius(duct, f"{uid}:duct"),
               0.5 * report["diameter"] + report["tip_gap"], EXACT, f"{what}: the opening")

    stands("made")
    design.command({"cmd": "set_parameter", "name": "Swept", "value": 72})
    stands("a larger diameter")
    within(design.radius(turning, f"{uid}:blade1_tip"), 36, EXACT, "both have moved")
    design.edit(uid, tip_gap="0.6 mm")
    stands("another gap")
    within(design.radius(turning, f"{uid}:blade1_tip"), 36, EXACT, "the rotor stays")
    for count in (7, 5, 6):
        design.edit(uid, count=count)
        stands(f"{count} blades")
    design.edit(uid, ring={"width": "12 mm", "thickness": "1.5 mm"})
    stands("a ring")
    design.edit(uid, ring=None, nozzle=None)
    stands("no nozzle")
    # The nozzle's own parameters went with it, so it comes back by its values
    # and not by the names of those (`good` gives names).
    design.edit(uid, nozzle=definition["nozzle"], rotation="counterclockwise")
    stands("the other way round")

    # Without the duct the rotor and what stands on it stay, and its name too
    # when the duct comes back.
    design.command({"cmd": "delete_feature", "uid": foot})
    design.edit(uid, leave_out=["housing"])
    design.good(pin)
    check(list(design.bodies()) == [turning], f"{design.bodies().keys()}")
    design.edit(uid, leave_out=None)
    check(set(design.bodies()) == {turning, duct}, f"{design.bodies().keys()}")

    # Undo, redo, saved and opened.
    volumes = {body: found["volume"] for body, found in design.bodies().items()}
    design.command({"cmd": "undo"})
    check(list(design.bodies()) == [turning], "undone")
    design.command({"cmd": "redo"})
    session.tool("document_save", {"document": design.document, "path": "fan.mitcad",
                                   "overwrite": True})
    opened = Design(session, session.tool("document_open", {"path": "fan.mitcad"})["document"])
    for body, volume in volumes.items():
        near(design.bodies()[body]["volume"], volume, 1e-9, f"{body} redone")
        near(opened.bodies()[body]["volume"], volume, 1e-9, f"{body} opened")
    check(opened.good(uid) == design.good(uid), "the definition opened")
    opened.command({"cmd": "set_parameter", "name": "Swept", "value": 70})
    opened.good(uid)

    # STEP and 3MF hold both bodies.
    design.export("fan.step", "step")
    read = Design(session)
    session.tool("model_import", {"document": read.document, "path": "fan.step", "wrap": False})
    found = sorted(body["volume"] for body in read.bodies().values())
    for a, b in zip(found, sorted(volumes.values())):
        near(a, b, 1e-3, "a body of the STEP file")
    check(len(found) == 2, f"{len(found)} bodies in the STEP file")
    printed = meshes(design.export("fan.3mf", "3mf", refinement=shared.MESH))
    check(len(printed) == 2, f"{len(printed)} meshes in the 3MF file")
    for a, b in zip(printed, sorted(volumes.values())):
        near(a, b, 5e-3, "a mesh of the 3MF file")


# ---- validation ----

def validation(session):
    design = Design(session)
    axial, ducted, blower_ = (design.start(kind) for kind in ("axial", "ducted", "blower"))

    def changed(definition, path, value):
        other = json.loads(json.dumps(definition))
        *way, last = path.split(".")
        place = other
        for key in way:
            place = place[key]
        if value is None:
            place.pop(last)
        else:
            place[last] = value
        return other

    for what, definition, words in [
            ("a bore larger than the hub", changed(axial, "bore.diameter", 60), "bore is too large"),
            ("blades through each other", changed(axial, "count", 60), "run into each other"),
            ("a wheel's blades through each other", changed(blower_, "count", 60),
             "run into each other"),
            ("a rotor too large for its frame", changed(axial, "diameter", 130),
             "do not fit into the frame"),
            ("a rotor in the motor mount", changed(axial, "mount.thickness", 9), "touches its housing"),
            ("a rotor in its stator", changed(ducted, "stator.gap", 0), "greater than zero"),
            ("a wheel in its lid", changed(blower_, "scroll.outlet_width", 15), "touches its housing"),
            ("a motor that does not fit", changed(ducted, "stator.motor_diameter", 40),
             "motor does not fit"),
            ("a gap of nothing", changed(ducted, "tip_gap", 0), "tip gap must be greater than zero"),
            ("a wall of nothing", changed(ducted, "duct.wall", -1), "wall must be greater than zero"),
            ("a closed spiral", changed(blower_, "scroll.growth", 1), "closes on itself"),
            ("another kind's part", changed(blower_, "tip_gap", 1), "no such part")]:
        design.refused({"cmd": "add_feature", "def": definition}, words)
        check(not design.bodies() and not design.parameters(), f"{what} left something")
        check(not design.query({"query": "timeline"})["features"], f"{what} left a feature")

    # A good one, broken by a parameter and mended by it.
    definition = changed(ducted, "tip_gap", "Gap = 0.4 mm")
    uid = design.add(definition)
    kept, before = design.good(uid), {k: v["volume"] for k, v in design.bodies().items()}
    design.refused({"cmd": "edit_feature", "uid": uid, "def": changed(kept, "count", 60)}, "blades")
    check(design.good(uid) == kept, "the refused edit changed it")
    design.command({"cmd": "set_parameter", "name": "Gap", "value": 0})
    failed = design.query({"query": "feature", "uid": uid})
    check(failed["status"] == "error" and "tip gap" in json.dumps(failed), f"{failed}")
    check(not design.bodies(), f"a failed fan shows {design.bodies()}")
    design.command({"cmd": "set_parameter", "name": "Gap", "value": 0.4})
    for body, volume in before.items():
        near(design.bodies()[body]["volume"], volume, 1e-9, f"{body} mended")


# ---- mcp ----

def agent(session):
    listed = session.tool("model_reference", {})
    check({"fan", "fan_start"} <= set(listed["queries"]), "the fan's queries are not listed")
    check("fan" in listed["features"], "the feature is not listed")
    page = session.tool("model_reference", {"section": "Fan: axial, ducted and blower",
                                            "extended": True})["text"]
    shown = shared.examples(page)
    definitions = {value["kind"]: value for value in shown if value.get("type") == "fan"}
    asked = [value for value in shown if value.get("query") == "fan_start"]
    check(set(definitions) == {"axial", "ducted", "blower"} and len(asked) >= 2, f"{shown}")
    for definition in definitions.values():
        design = Design(session)
        uid = design.add(definition)
        answer = design.query({"query": "fan", "uid": uid})
        check(answer["blades"] == definition["count"] and answer["status"] == "ok", f"{answer}")
    # What the page's queries give can be added as it is.
    for query in asked:
        design = Design(session)
        found = design.query(query)
        check(not found["dropped"], f"{found['dropped']}")
        design.add({**found["definition"], "plane": "xy"})

    # Another size: what was given stays, and what no longer fits is told.
    small = design.query({"query": "fan_start", "kind": "axial", "size": 40,
                          "keep": {"count": 9, "mount.diameter": "60 mm"}})
    check(list(small["dropped"]) == ["mount.diameter"], f"{small['dropped']}")
    uid = design.add({**small["definition"], "plane": "xy"})
    check(design.fan(uid)["blades"] == 9, "the count stays")
    made = design.command({"cmd": "add_propeller_station", "uid": uid,
                           "station": {"radius_ratio": "85 %"}})
    design.command({"cmd": "edit_propeller_station", "uid": uid, "station": made["station"],
                    "changes": {"sweep": "1 mm"}})
    design.good(uid)
    within(design.blade(uid)["stations"][2]["sweep"], 1, 1e-9, "the new station's sweep")
    design.refused({"cmd": "edit_feature", "uid": uid,
                    "def": {**design.good(uid), "operation": "join"}}, "bodies of its own")


# ---- study ----

def on_curve(curve, flow):
    """The pressure of a cooling study's curve at a flow."""
    for (low, above), (high, below) in zip(curve, curve[1:]):
        if low <= flow <= high:
            return above + (below - above) * (flow - low) / (high - low)
    check(flow < curve[0][0], f"{flow} m³/h is past the curve's end {curve[-1]}")
    return curve[0][1]


def study(session):
    """A Fan study reads a generated fan of each type back as it was defined
    and solves it; its curve drives a fan of a cooling study."""

    def opened(design, name, uid, speed):
        """Its study of all its bodies, and the fan found on them."""
        made = design.command({"cmd": "add_simulation_study", "kind": "fan",
                               "bodies": list(design.bodies())})["name"]
        check(made == name, made)
        design.refused({"cmd": "solve_simulation_study", "name": name},
                       "the rotation speed is not set")
        design.command({"cmd": "edit_simulation_study", "name": name,
                        "fan": {"rotation_speed": speed}})
        found = design.query({"query": "simulation_fan", "study": name})["fan"]
        source = design.fan(uid)
        within(found["diameter"], source["diameter"], 0.1, "the diameter read")
        check(found["rotation"] == source["rotation"], f"{found['rotation']}")
        for read, wanted in zip(found["air_direction"], source["axis"]):
            within(read, -wanted, 1e-3, "the way the air enters")
        # Before all that the bodies have. The report's `front` is the spinner's
        # whole tip, which the shaft's bore cuts off.
        foremost = max(body["bbox"]["max"][2] for body in design.bodies().values())
        within(found["entry"][2], foremost, 0.02, "where the air enters")
        return found, source

    def solved(design, name):
        design.command({"cmd": "solve_simulation_study", "name": name})
        results = design.query({"query": "simulation_results", "study": name})
        check(results["solved"] and results["current"], f"{results}")
        flows = [row["flow"] for row in results["curve"]]
        check(len(flows) == 25 and flows == sorted(flows) and flows[0] > 0, f"{flows}")
        best, most = results["best"], results["highest_pressure"]
        check(0 < best["pressure"] <= most and 5 < best["efficiency"] < 85, f"{best}")
        check(abs(results["curve"][-1]["pressure"]) < 0.02 * most, f"{results['curve'][-1]}")
        curve = results["cooling_curve"]
        check(all(a[0] < b[0] and a[1] >= b[1] for a, b in zip(curve, curve[1:])), f"{curve}")
        check(results["limits"], "the study says nothing about its limits")
        return results

    for kind, size, turns, speed, wide in [("axial", 120, "clockwise", 2500, 16),
                                           ("ducted", 70, "counterclockwise", 25000, 12)]:
        design = Design(session)
        uid = design.add(design.start(kind, size=size,
                                      change=lambda d, t=turns: d.update(rotation=t)))
        found, source = opened(design, "Fan1", uid, speed)
        check(found["fan_type"] == "axial" and found["blades"] == source["blades"], f"{found}")
        within(found["gap"], source["tip_gap"], 0.05, f"{kind}: the gap read")
        own = found["axial"]
        check(own["duct_modelled"] and own["ring_width"] is None, f"{own}")
        vanes = own["vanes"]
        check(vanes and vanes["behind"], f"{kind}: vanes {vanes}")
        if kind == "ducted":
            check(vanes["count"] == source["stator_blades"], f"{vanes}")
            near(own["outlet_area"], source["outlet_area"], 0.05, "the outlet read")
        inner, outer = 0.55 * source["hub_diameter"], 0.47 * source["diameter"]
        read = [s for s in own["stations"] if inner <= s["radius"] <= outer]
        check(len(read) >= 5, f"{kind}: {len(read)} stations read")
        for station in read:
            radius = station["radius"]
            section = design.blade(uid, radii=[radius])["sections"][0]
            near(station["chord"], section["chord"], 0.06, f"{kind}: the chord at {radius}")
            within(station["angle"], section["blade_angle_deg"], 2.0, f"{kind}: the angle at {radius}")
        results = solved(design, "Fan1")
        check(results["standing"]["thrust"] > 0, f"{results['standing']}")

        # Set right: another gap, the other way round; and without its housing.
        def asked(design=design, **values):
            return design.query({"query": "simulation_fan", "study": "Fan1", "fan": values})["fan"]
        within(asked(gap=2)["gap"], 2, 1e-9, "the gap set")
        # Turned backward it blows the other way. Its rotation is told looking to
        # where the air comes from, now the other side, and so stays the same.
        way = found["air_direction"][2]
        turned = asked(reverse=True)
        within(turned["air_direction"][2], -way, 1e-6, f"{kind}: the way it blows reversed")
        check(turned["rotation"] == turns, f"{kind}: reversed it turns {turned['rotation']}")
        within(asked()["air_direction"][2], way, 1e-6, "the study's own values were changed")
        # A ring at the tips is read as one, its outside the diameter. It has to
        # be wider than the blades are along the shaft there.
        design.edit(uid, ring={"width": f"{wide} mm", "thickness": "1.5 mm"})
        ringed = asked()
        within(ringed["axial"]["ring_width"] or 0, wide, 0.5, f"{kind}: the ring's width")
        within(ringed["diameter"], source["diameter"], 0.1, f"{kind}: the ring's outside")
        design.command({"cmd": "edit_simulation_study", "name": "Fan1", "bodies": [f"{uid}.b0"]})
        check(not design.query({"query": "simulation_results", "study": "Fan1"})["current"],
              "the results of other bodies are current")
        design.refused({"cmd": "solve_simulation_study", "name": "Fan1"}, "no duct was found")

    for blades, parts, turns in [("backward", ["shroud", "splitters"], "clockwise"),
                                 ("forward", ["shroud"], "counterclockwise")]:
        design = Design(session)
        uid = design.add(design.start("blower", size=80, blades=blades,
                                      change=lambda d, t=turns: d.update(rotation=t),
                                      **{"with": parts}))
        found, source = opened(design, "Fan1", uid, 5000)
        wheel, scroll, own = source["wheel"], source["scroll"], found["radial"]
        check(found["fan_type"] == "radial", f"{blades}: {found['fan_type']}")
        check(found["blades"] == source["blades"] * (2 if wheel["splitters"] else 1),
              f"{blades}: {found['blades']} blades")
        check((own["splitters_from"] is not None) == wheel["splitters"], f"{own}")
        check(own["shroud"] == "closed" and 0 < found["gap"] < 5, f"{found['gap']}, {own}")
        within(found["inner_diameter"], wheel["inlet_diameter"], 1.5, f"{blades}: the inlet")
        within(own["inlet"]["angle"], wheel["inlet_angle_deg"], 4, f"{blades}: the inlet's angle")
        within(own["outlet"]["angle"], wheel["outlet_angle_deg"], 4, f"{blades}: the outlet's angle")
        near(own["outlet"]["width"], wheel["outlet_width"], 0.06, f"{blades}: the outlet's width")
        spiral = own["spiral"]
        check(spiral, f"{blades}: no spiral was read")
        within(spiral["tongue_gap"], scroll["tongue_gap"], 1, f"{blades}: the tongue")
        near(spiral["width"], scroll["width"], 0.05, f"{blades}: the spiral's width")
        near(spiral["outlet_area"], source["outlet_area"], 0.06, f"{blades}: the outlet")
        check(0 < spiral["throat_area"] <= 1.05 * spiral["outlet_area"], f"{spiral}")
        for read, wanted in zip(spiral["outlet_direction"], source["flow"]):
            within(read, wanted, 0.05, f"{blades}: the way it blows")
        results = solved(design, "Fan1")
        check(results["standing"] is None, f"{results['standing']}")
        warned = "curved forward" in " ".join(results["warnings"])
        check(warned == (blades == "forward"), f"{blades}: {results['warnings']}")

    # A 40 mm fan blows out of a case of 80 x 40 x 40 mm, the one of
    # tests/simulation_cooling.json; its study was not solved before.
    design = Design(session)
    design.command({"cmd": "create_material", "id": "shop_aluminum", "name": "Shop aluminum",
                    "density": 2.7, "class": "metal",
                    "properties": {"thermal_conductivity": 200}})
    uid = design.add(design.start("axial", size=40))
    opened(design, "Fan1", uid, 6000)

    def box(corner, length, width, height, level=0, **fields):
        return design.add({"type": "box", "plane": {"origin": [0, 0, level], "normal": [0, 0, 1],
                                                    "x_axis": [1, 0, 0]},
                           "corner": corner, "length": length, "width": width, "height": height,
                           "operation": "new_body", **fields})
    case = box([200, 0], 80, 40, 40)
    box([206, 6], 68, 28, 28, 6, operation="cut", participants=[f"{case}.b0"])
    chip = box([230, 14], 20, 12, 8, 6)
    for body in (case, chip):
        design.command({"cmd": "set_body_material", "uid": f"{body}.b0", "material": "shop_aluminum"})
    design.command({
        "cmd": "add_simulation_study", "name": "Case", "kind": "cooling",
        "bodies": [f"{case}.b0", f"{chip}.b0"],
        "cooling": {"heat": [{"body": f"{chip}.b0", "power": 2}], "cell_size": 4,
                    "fans": [{"name": "Blows", "face": f"{case}:side1", "study": "Fan1"}],
                    "vents": [{"name": "Grille", "face": f"{case}:side3", "open": 0.6}]}})
    ready = design.query({"query": "simulation_check", "study": "Case"})
    check(ready["ready"], f"{ready}")
    design.command({"cmd": "solve_simulation_study", "name": "Case", "gpu": False})
    cooled = design.query({"query": "simulation_results", "study": "Case"})
    check(cooled["current"], f"{cooled}")
    works = cooled["cooling"]["fans"][0]
    curve = solved(design, "Fan1")["cooling_curve"]
    check(works["flow"] > 0, f"{works}")
    within(works["pressure"], on_curve(curve, works["flow"]), 0.05 * curve[0][1],
           "the fan works on its study's curve")

    # A faster fan puts the cooling out of date; without the study it is told.
    design.command({"cmd": "edit_simulation_study", "name": "Fan1", "fan": {"rotation_speed": 7000}})
    check(not design.query({"query": "simulation_results", "study": "Case"})["current"],
          "the cooling of another fan is current")
    design.command({"cmd": "delete_simulation_study", "name": "Fan1"})
    ready = design.query({"query": "simulation_check", "study": "Case"})
    check(not ready["ready"] and "Fan1" in " ".join(ready["problems"]), f"{ready}")


CASES = {"rotor": rotor, "housing": housing, "blower": blower, "recompute": recompute,
         "validation": validation, "study": study, "mcp": agent}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", required=True, choices=sorted(CASES))
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    session = shared.Session(args.cli, work)
    CASES[args.case](session)
    session.close()
    print(f"fan {args.case}: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

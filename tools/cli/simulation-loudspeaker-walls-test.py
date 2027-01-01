# SPDX-License-Identifier: MIT
"""The air and the walls of a loudspeaker on the real kernel (mitcad#7998):
a box of 10 mm MDF, 200 x 450 x 300 mm inside, solved without and with a
brace between its two large sides, across their middle and standing on the
back. The sides are plates of 300 x 450 x 10 mm, built in at their edges: such
a plate alone swings at 27.0 / (2π a²) · √(D / ρh), and the walls that hold
them give way, so that it is somewhat lower. The brace leaves them the mode
with a line at rest across the middle, 41.7 for 27.0, half as high again; they
move and sound less where they swung before. The air between hard walls stands
in half a wave along the longest side.

The first mode is held to the formula itself: between a side built in and one
only held at its edges; and in a box of 40 mm walls with a side planed to 10 mm
from the outside, whose frame hardly gives way, at the built-in plate's own
frequency.

A box with two chambers, a port between them and one to the outside, has a
tuning for each port, named by it and near Box Response's.

  python3 simulation-loudspeaker-walls-test.py --cli <mitcad-cli> --work <folder>
"""

import math

from loudspeaker_design import (PORT_INNER, SOUND, WOOFER, Driver, Folder, Speaker, arguments, check, close, near,
                                rim)

RESULTS = {"query": "simulation_results", "study": "Loudspeaker1", "cache": "cache"}


def of_side(panel):
    return panel.endswith((", left side", ", right side"))


def plate(folder, thickness):
    """The first frequency of a plate of 300 x 450 mm of the box's material,
    Hz: built in at its edges, and one turning freely about them, which is 5 mm
    longer each way, to the middle of the walls it stands on."""
    _, (answer,) = folder.run("material", [], queries=[{"query": "material_dataset", "search": "mdf raw"}])
    (raw,) = [row for row in answer["materials"] if row["id"] == "panel/mdf_raw"]
    own = raw["properties"]
    # MPa and g/cm³ to SI; D / (ρ h) of the plate.
    density = raw["density"] * 1e3
    stiffness = own["youngs_modulus"] * 1e6 * thickness ** 2 / (12 * (1 - own["poissons_ratio"] ** 2) * density)
    built_in = 27.0 / (2 * math.pi * 0.300 ** 2) * math.sqrt(stiffness)
    held = math.pi / 2 * (1 / 0.310 ** 2 + 1 / 0.460 ** 2) * math.sqrt(stiffness)
    return built_in, held


def planed(folder):
    """The first mode of a 10 mm side in a box of 40 mm walls."""
    speaker = Speaker((200, 450, 300), 40, [Driver("Woofer", WOOFER, at=(0, 120))])
    # From the outside to 10 mm from the air, as wide and as high as the air.
    pocket = {"type": "box", "plane": "F90", "corner": [110, -225], "length": 31, "width": 450, "height": 300,
              "operation": "cut", "participants": ["F1.b0"]}
    steps = speaker.steps + [
        {"cmd": "add_feature", "uid": "F90", "def": {"type": "construction_plane", "definition": {
            "type": "offset", "plane": "xy", "distance": 40}}},
        {"cmd": "add_feature", "uid": "F91", "def": pocket},
        {"expect": {"feature": "F91", "status": "ok"}},
        speaker.study(air_and_walls={"solve": True, "walls_move": True, "highest": 300, "standing": "free",
                                     "up": [0, 1, 0]})]
    folder.run("planed", steps, save="planed.mitcad")
    return lowest_of_sides(folder.solve("planed.mitcad", "Loudspeaker1", "--cache", "cache"))


def solved(folder, name, brace):
    speaker = Speaker((200, 450, 300), 10, [Driver("Woofer", WOOFER, at=(0, 120))], brace=brace)
    study = speaker.study(
        air_and_walls={"solve": True, "walls_move": True, "highest": 600, "standing": "free", "up": [0, 1, 0]},
        radiation={"solve": True, "lowest": 100, "highest": 400, "per_octave": 12, "angle_step": 45})
    folder.run(name, speaker.steps + [study], save=f"{name}.mitcad")
    answer = folder.solve(f"{name}.mitcad", "Loudspeaker1", "--cache", "cache")
    check(answer["complete"] and answer["inside"]["walls_moved"], f"{name}: solved whole, its walls moving")
    return answer


def lowest_of_sides(answer):
    modes = [mode["frequency"] for mode in answer["inside"]["wall_modes"] if of_side(mode["panel"])]
    check(modes, f"no mode of a side: {answer['inside']['wall_modes']}")
    return min(modes)


def loudest_side(answer):
    """The side panels' sound beside the drivers', dB, at the most."""
    return max(share for panel in answer["outside"]["panels"] if of_side(panel["name"])
               for share in panel["share"] if share is not None)


def side_speeds(answer):
    """The faster side's speed at each frequency, mm/s."""
    return [max(speeds) for speeds in
            zip(*(panel["share"] for panel in answer["inside"]["panels"] if of_side(panel["name"])))]


class TwoChambers(Speaker):
    """A box with a shelf of 60 mm across its middle and a hole of 40 mm
    through it: a port between two chambers."""

    HOLE = 40

    def _box(self, brace, leak):
        super()._box(brace, leak)
        x, _, z = self.inner
        self._block(self._plane(self.wall - 1), (x + 2, 60, z + 2), "join")
        below = self._add({"type": "construction_plane",
                           "definition": {"type": "offset", "plane": "xz", "distance": -31}})
        # In the plane xz the second axis is against z.
        self._cylinder(below, (0, -(self.wall + z / 2)), self.HOLE, 62, "cut", self.body)


def two_chambers(folder):
    """The driver above the shelf, a port out of the chamber below it: both
    ports have their tuning by name, near Box Response's, and none of them is
    a standing wave."""
    small = {"re": 3.4, "le": 0, "fs": 110, "qms": 4, "qes": 0.6, "vas": 1.2, "sd": 34, "xmax": 3}
    driver = Driver("Fullrange", small, at=(0, 90), flange=92, basket=70, depth=35, cone=66, flange_height=3)
    speaker = TwoChambers((160, 300, 160), 10, [driver], port=(0, -90, 80))
    folder.run("chambers", speaker.steps, save="chambers.mitcad")
    _, (answer,) = folder.run("shelf", [], opened="chambers.mitcad", queries=[
        {"query": "edges", "body": "F1.b0", "geometry": True, "curve": "circle", "radius": TwoChambers.HOLE / 2}])
    shelf = [edge["name"] for edge in answer["edges"] if abs(edge["center"][1] + 30) < 1e-6]
    check(len(shelf) == 1, f"the rim under the shelf: {answer}")
    ports = [{"name": "Inner", "mouth": {"body": {"body": "F1.b0"}, "edges": shelf}},
             {"name": "Outer", "mouth": rim(folder, "chambers.mitcad", speaker.front, PORT_INNER / 2)}]
    study = speaker.study(ports=ports, air_and_walls={
        "solve": True, "walls_move": False, "highest": 600, "up": [0, 1, 0]})
    _, (box,) = folder.run("chambers-study", [study], opened="chambers.mitcad", save="chambers-study.mitcad",
                           queries=[{"query": "loudspeaker_box", "study": "Loudspeaker1"}])
    check(box["found"], f"the box with two chambers: {box['problem']}")
    inside = folder.solve("chambers-study.mitcad", "Loudspeaker1", "--cache", "cache")["inside"]
    circuit = {row["by"]: row["frequency"] for row in box["response"]["tunings"]}
    solved = {row["port"]: row["frequency"] for row in inside["air_resonances"] if row["tuning"]}
    print(f"two chambers: solved {solved}, Box Response {circuit}")
    check(sorted(solved) == sorted(circuit) == ["Inner", "Outer"], "both ports have a tuning of their own")
    for port, frequency in circuit.items():
        near(solved[port], frequency, 0.08, f"the tuning of {port}")
    waves = [wave["frequency"] for wave in inside["standing_waves"]]
    check(all(wave > 400 for wave in waves), f"no resonance of a port is a standing wave: {waves}")


def main():
    args = arguments(__doc__)
    folder = Folder(args.cli, args.work)
    folder.forget("cache")
    two_chambers(folder)
    plain = solved(folder, "plain", False)
    braced = solved(folder, "braced", True)

    # Between hard walls half a wave along 450 mm is 381 Hz; the basket and
    # the walls that give way move it a little.
    waves = [wave["frequency"] for wave in plain["inside"]["standing_waves"]]
    near(min(waves), SOUND / (2 * 0.450), 0.08, "the first standing wave")

    first, second = lowest_of_sides(plain), lowest_of_sides(braced)
    print(f"the sides' lowest mode: {first:.0f} Hz, with the brace {second:.0f} Hz")
    check(second > 1.2 * first, "the brace raises the sides' lowest mode")
    # The plate's formula. The frame of 40 mm is 64 times as stiff in bending:
    # the edges still give way some millimeters deep, and a plate a thirtieth
    # as thick as wide shears a little, so it is a few hundredths lower.
    built_in, held_edges = plate(folder, 0.010)
    check(held_edges < first < built_in,
          f"the sides' first mode {first:.0f} Hz is not between {held_edges:.0f} and {built_in:.0f} Hz")
    stiff = planed(folder)
    print(f"a side in a stiff frame: {stiff:.0f} Hz, built in {built_in:.0f} Hz")
    check(0.86 * built_in < stiff < 1.04 * built_in, "the plate's formula")
    # Where they move the most without it. The driver does not swing every
    # mode: one in which both sides go the same way it leaves at rest.
    speeds, held = side_speeds(plain), side_speeds(braced)
    most = max(range(len(speeds)), key=speeds.__getitem__)
    print(f"the sides at {plain['inside']['frequencies'][most]:.0f} Hz: {speeds[most]:.3g} mm/s, "
          f"with the brace {held[most]:.3g} mm/s")
    check(held[most] < 0.5 * speeds[most], "and they move less where they swung before")
    loud, quiet = loudest_side(plain), loudest_side(braced)
    print(f"the sides beside the driver: {loud:.1f} dB, with the brace {quiet:.1f} dB")
    check(quiet < loud - 3, "and sound less")

    # The liveliest panel is told, and the change against Box Response is the
    # walls' and the air's: at 60 Hz, far under both, almost none.
    check(plain["inside"]["liveliest"]["frequency"] > 0, f"the liveliest panel: {plain['inside']['liveliest']}")
    inside = plain["inside"]
    at = min(range(len(inside["frequencies"])), key=lambda k: abs(inside["frequencies"][k] - 60))
    close(inside["level"][at], inside["box_level"][at], 1.0, "the level at 60 Hz beside Box Response")

    # The chamber's picture, and what the walls are worth, wood's assumption
    # among it.
    _, (picture, results) = folder.run("picture", [], opened="plain.mitcad", queries=[
        {"query": "loudspeaker_picture", "study": "Loudspeaker1", "show": "chambers"}, RESULTS])
    check(len(picture["chambers"]) == 1 and picture["chambers"][0]["triangles"], "the chamber's picture")
    check(results["inside"]["panels"] == plain["inside"]["panels"], "the results read back from their folder")
    # Walls of the same stiffness and another weight are not the ones solved.
    _, (heavier,) = folder.run("heavier", [
        {"cmd": "create_material", "id": "heavy", "name": "Heavy", "based_on": "mdf_raw", "density": 1.5},
        {"cmd": "edit_simulation_study", "name": "Loudspeaker1",
         "materials": [{"body": "F1.b0", "material": "heavy"}]}], opened="plain.mitcad", queries=[RESULTS])
    check(heavier["inside"] is None and not heavier["complete"], "another density: the walls are to be solved again")
    for words in ("compared with measurements", "alike in every direction, wood too"):
        check(any(words in text for text in results["limits"]), f"what the walls are worth: {results['limits']}")


if __name__ == "__main__":
    main()

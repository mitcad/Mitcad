# SPDX-License-Identifier: MIT
"""Published loudspeakers beside what was measured of them (mitcad#7998), for
simulation-loudspeaker-radiation-test.py --long. Each case prints its
differences.

1. Two boxes of birch, a cuboid and a drop, with one driver of 72 mm:
   M. Horák and V. Borůvka, "Acoustic Resonance Characteristics of Birch Wood
   Loudspeaker Enclosures", Forests 2025, 16(10), 1530,
   https://doi.org/10.3390/f16101530, CC BY 4.0. From it: the dimensions of
   its figures 5 and 6, the driver's values of its table 1, and the level of
   the empty boxes read off its figures 8 and 9 at twelfths of an octave (to
   about 0.5 dB; changed: a picture made numbers). Its curves are from 0.5 m
   in a chamber for such measurements, at a voltage it does not tell, so the
   level is free here; they go up and down by 3 to 6 dB from a twelfth of an
   octave to the next, alike with every box, which is the chamber's. The text
   gives both boxes 0.39 L; the drop's drawn dimensions hold more, and the
   drawing is followed. The driver's depth is not given: 30 mm here.

2. Two flat baffles, round of 0.34 m and 0.20 x 0.34 m with a small source in
   the middle: T. Skogberg, "Loudspeaker Cabinet Diffraction", Technical
   University of Denmark, 2006. Only two facts of its text are taken: the
   level rises by about 10 dB from the bass to 1 kHz, and the round one's
   falls into a dip at 2 kHz. A study needs a closed box: here it is 45 mm
   deep with the front of the baffle, so what is behind it differs.
"""

import math

from loudspeaker_design import Driver, Speaker, check, close

SEVENTY_FIVE = {"re": 3.1, "le": 0.72, "fs": 177, "qms": 5.76, "qes": 0.97, "vas": 0.14, "sd": 12, "xmax": 1.1,
                "impedance": 4}
# From 149 Hz, twelve to an octave, dB.
CUBOID = [60.4, 65.1, 67.7, 64.6, 67.6, 69.7, 67.0, 66.5, 70.1, 70.4, 68.0, 67.4, 69.7, 68.0, 71.2, 70.5, 68.4, 67.7,
          70.7, 70.7, 72.0, 72.0, 72.3, 68.0, 68.7, 70.9, 72.1, 71.8, 69.6, 70.3, 71.4, 70.5, 72.6, 72.3]
DROP = [63.5, 67.1, 67.4, 65.3, 68.5, 70.3, 68.8, 69.2, 68.9, 67.0, 68.4, 64.5, 67.0, 67.2, 70.0, 70.1, 71.5, 70.9,
        71.1, 67.0, 67.0, 66.2, 70.1, 71.7, 71.1, 69.2, 67.5, 69.5, 71.3, 70.3, 67.9, 69.6, 70.0, 70.3]
FIRST = 125 * 2 ** (3 / 12)
# The folders `solved` keeps each case's solve in.
CACHES = ("cuboid", "drop", "round baffle", "rectangular baffle")


def driver(hole):
    return Driver("Fullrange", SEVENTY_FIVE, flange=72, basket=hole - 2, depth=30, cone=44, hole=hole, sunk=4,
                  flange_height=4)


class Drop(Speaker):
    """The turned box: two arcs about the way the driver looks, the front at
    184 mm, the opening's edge 8 mm thick."""

    def _turned(self, widest, nose, end, operation):
        """A drop from its nose to its end, the widest at 125 mm."""
        radius = ((125 - nose) ** 2 + widest ** 2) / (2 * widest)
        middle = widest - radius
        rim = middle + math.sqrt(radius ** 2 - (end - 125) ** 2)
        # In the plane xz the second axis is against z. Points and curves share
        # one numbering.
        points = [("p1", 0, -nose), ("p2", 0, -end), ("p3", rim, -end), ("p4", middle, -125)]
        sketch = self._add({"type": "sketch", "plane": "xz", "dimensions": [], "entities": [
            {"id": uid, "type": "point", "at": [x, y], "fixed": True} for uid, x, y in points] + [
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "arc", "center": "p4", "start": "p3", "end": "p1"}]})
        definition = {"type": "revolve", "axis": "z", "extent": {"type": "full"}, "operation": operation,
                      "profiles": [{"sketch": sketch, "region": "r{c5[c7,c6],c6[c5,c7],c7[c6,c5]}"}]}
        if operation != "new_body":
            definition["participants"] = [self.body]
        return self._add(definition)

    def _box(self, brace, leak):
        self.wall = 8
        self.front = 184
        self.body = f"{self._turned(57, 0, 184, 'new_body')}.b0"
        self._turned(47, 10, 176, "cut")
        self._holes()


class Round(Speaker):
    """A box as a disk; `inner` its diameter, twice, and its depth."""

    def _box(self, brace, leak):
        across, _, deep = self.inner
        self._cylinder("xy", (0, 0), across + 2 * self.wall, self.front, "new_body")
        self._cylinder(self._plane(self.wall), (0, 0), across, deep, "cut", self.body)
        self._holes()


def solved(folder, name, speaker, lowest, highest, per_octave, **values):
    folder.run(name, speaker.steps + [speaker.study(radiation={
        "solve": True, "lowest": lowest, "highest": highest, "per_octave": per_octave, "angle_step": 30}, **values)],
        save=f"{name}.mitcad")
    answer = folder.solve(f"{name}.mitcad", "Loudspeaker1", "--cache", name, timeout=1800)
    check(answer["complete"], f"{name}: solved whole")
    return answer["outside"]


def at(frequencies, values, wanted):
    """A value between two frequencies of a curve."""
    k = min(max(next((k for k, f in enumerate(frequencies) if f >= wanted), len(frequencies) - 1), 1),
            len(frequencies) - 1)
    low, high = math.log(frequencies[k - 1]), math.log(frequencies[k])
    share = (math.log(wanted) - low) / (high - low)
    return values[k - 1] + share * (values[k] - values[k - 1])


def birch(folder, name, speaker, measured):
    # Its losses as usual: nothing is told of them.
    outside = solved(folder, name, speaker, 100, 1200, 12, losses={}, distance=500)
    frequencies = [FIRST * 2 ** (k / 12) for k in range(len(measured))]
    apart = [at(outside["frequencies"], outside["level"], f) - own for f, own in zip(frequencies, measured)]
    free = sum(apart) / len(apart)
    apart = [own - free for own in apart]
    # A third of an octave together: five neighbours of twelfths.
    even = [sum(apart[max(k - 2, 0):k + 3]) / len(apart[max(k - 2, 0):k + 3]) for k in range(len(apart))]
    mean = math.sqrt(sum(own ** 2 for own in apart) / len(apart))
    print(f"{name}, 149 to 1000 Hz beside the measured level: {mean:.1f} dB root mean square, "
          f"{max(map(abs, apart)):.1f} dB at the most, over thirds of an octave {max(map(abs, even)):.1f} dB")
    print("  " + ", ".join(f"{f:.0f} Hz {own:+.1f}" for f, own in zip(frequencies, apart)))
    check(mean < 3, f"{name}: the level's course beside the measured one")


def baffle(folder, name, speaker):
    outside = solved(folder, name, speaker, 60, 4000, 6)
    # `edges` is beside an endless wall, 6.02 dB over a source in the open.
    rise = [level + 6.02 for level in outside["edges"][0]["level"]]
    print(f"{name}, beside the source in the open: " + ", ".join(
        f"{f:.0f} Hz {own:+.1f}" for f, own in zip(outside["frequencies"], rise)))
    close(at(outside["frequencies"], rise, 1000), 10, 3, f"{name}: the rise to 1 kHz")
    return outside["frequencies"], rise


def compare(folder):
    birch(folder, "cuboid", Speaker((70, 110, 50), 10, [driver(54)], material="wood_birch"), CUBOID)
    birch(folder, "drop", Drop((94, 94, 166), 8, [driver(57)], material="wood_birch"), DROP)
    values = {"re": 3.4, "le": 0, "fs": 200, "qms": 4, "qes": 0.8, "vas": 0.05, "sd": 6, "xmax": 1}
    small = Driver("Source", values, flange=36, basket=30, depth=20, cone=28, flange_height=2)
    frequencies, rise = baffle(folder, "round baffle", Round((320, 320, 25), 10, [small]))
    check(at(frequencies, rise, 2000) < at(frequencies, rise, 1000) - 4, "the round baffle's dip at 2 kHz")
    baffle(folder, "rectangular baffle", Speaker((180, 320, 25), 10, [small]))

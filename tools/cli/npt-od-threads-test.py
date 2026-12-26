# SPDX-License-Identifier: MIT
"""A hole and a shaft of one of NPT's sizes 14 OD to 24 OD (ASME B1.20.1,
mitcad#6754) with the real kernel, cosmetic and then modeled.

The hole goes through a square plate, drilled at the size's tap drill; the
shaft is a rod of the pipe's outside diameter. Both are 25.4 mm (8 turns)
long, shorter than the effective thread L2 and than the length after which
the cone of the major diameter leaves the rod, so that the thread's cone
takes the whole face. The expected volumes come from the table below, not
from MitCad's data: the thread starts at the pitch diameter E1 in the hole
and E0 on the shaft, its crest and root 0.8 P above and below, all growing
or shrinking 1:16 on the diameter. The `threads` query gives each its
designation, side and diameters.

  python3 npt-od-threads-test.py --cli <mitcad-cli> --work <folder> --size 14
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)

INCH = 25.4
PITCH = INCH / 8.0
H = 0.8 * PITCH
TAPER = 1.0 / 16.0
LENGTH = 25.4
# The size: D, E0, L1, L2, inches, from the standard's table. (E1, printed
# to five decimals, is E0 + L1 / 16.)
TABLE = {
    "14": (14.0, 13.775, 1.562, 2.25),
    "16": (16.0, 15.7625, 1.812, 2.45),
    "18": (18.0, 17.75, 2.0, 2.65),
    "20": (20.0, 19.7375, 2.125, 2.85),
    "24": (24.0, 23.7125, 2.375, 3.25),
}
# A modeled thread's volume against the profile's averaged over a turn. (The
# threads take or leave more than eighty times this; the cosmetic cones hold
# the diameters to the default millionth.)
MODELED = 1e-4


def along(section):
    """The integral of section(s) over the thread's length, by Simpson's
    rule (exact: the sections are quadratic in s)."""
    return LENGTH / 6.0 * (section(0.0) + 4.0 * section(LENGTH / 2.0) + section(LENGTH))


def disc(diameter):
    return math.pi * diameter * diameter / 4.0


def teeth(pitch_diameter, inside):
    """A 60-degree thread's teeth between the minor and the major diameter,
    per millimetre: half a pitch wide at the pitch diameter."""
    slope = (2.0 if inside else -2.0) * math.tan(math.radians(30.0))
    middle = pitch_diameter / 2.0
    at_zero = PITCH / 2.0 - slope * middle

    def upto(r):
        return at_zero * r * r / 2.0 + slope * r * r * r / 3.0

    return 2.0 * math.pi / PITCH * (upto(middle + H / 2.0) - upto(middle - H / 2.0))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--size", required=True, choices=sorted(TABLE))
    options = parser.parse_args()

    d, e0, l1, l2 = (INCH * value for value in TABLE[options.size])
    e1 = e0 + l1 * TAPER
    designation = f"{options.size}-8 NPT"
    drill = e1 - H - l2 * TAPER
    side = math.ceil(d / 10.0) * 10.0 + 50.0
    middle = side / 2.0
    plate = side * side * LENGTH

    # The pitch diameter `s` from where the thread starts.
    def in_hole(s):
        return e1 - s * TAPER

    def on_shaft(s):
        return e0 + s * TAPER

    volumes = {
        ("hole", False): plate - along(lambda s: disc(in_hole(s) - H)),
        ("hole", True): plate - along(lambda s: disc(in_hole(s) + H) - teeth(in_hole(s), True)),
        ("shaft", False): along(lambda s: disc(on_shaft(s) + H)),
        ("shaft", True): along(lambda s: disc(on_shaft(s) - H) + teeth(on_shaft(s), False)),
    }

    def hole(modeled):
        return {"type": "hole",
                "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                              "points": [[middle, middle, LENGTH]]},
                "diameter": drill, "extent": {"type": "through_all"},
                "thread": {"standard": "npt", "designation": designation, "class": "Standard",
                           "taper": True, "modeled": modeled}}

    def shaft(modeled):
        return {"type": "thread", "faces": [{"body": "F4.b0", "face": "F4:side(c1)"}],
                "thread": {"standard": "npt", "designation": designation, "class": "Standard"},
                "taper": True, "modeled": modeled}

    def expected(what, modeled):
        feature, body, face = {"hole": ("F2", "F1.b0", "F2:hole0.wall"),
                               "shaft": ("F5", "F4.b0", "F4:side(c1)")}[what]
        made = "thread" if modeled else "thread_taper"
        return {"expect": {"feature": feature, "status": "ok", "body": body,
                           "volume": volumes[what, modeled],
                           "tolerance": MODELED if modeled else 1e-6,
                           "has_face": f"{feature}:{made}({face})"}}

    def listed(modeled):
        def one(feature, inside, start, gauge_length):
            return {"feature": feature, "standard": "npt", "designation": designation,
                    "class": "Standard", "modeled": modeled, "internal": inside,
                    "major_diameter": d, "pitch": PITCH, "taper": TAPER,
                    "start_major_diameter": start + H, "start_minor_diameter": start - H,
                    "gauge_length": gauge_length, "gauge_major_diameter": e1 + H}

        return {"expect": {"query": {"query": "threads"},
                           "result": [one("F2", True, e1, 0.0), one("F5", False, e0, l1)]}}

    steps = [
        {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": side,
                                       "width": side, "height": LENGTH, "operation": "new_body"}},
        {"expect": {"body": "F1.b0", "volume": plate}},
        {"cmd": "add_feature", "def": hole(False)},
        expected("hole", False),
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_circle", "sketch": "F3", "center": [-side, 0], "diameter": d},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
                                       "extent": {"type": "distance", "distance": LENGTH},
                                       "operation": "new_body"}},
        {"expect": {"body": "F4.b0", "volume": disc(d) * LENGTH}},
        {"cmd": "add_feature", "def": shaft(False)},
        expected("shaft", False),
        listed(False),
        {"cmd": "edit_feature", "uid": "F2", "def": hole(True)},
        expected("hole", True),
        {"cmd": "edit_feature", "uid": "F5", "def": shaft(True)},
        expected("shaft", True),
        listed(True),
    ]
    os.makedirs(options.work, exist_ok=True)
    script = os.path.join(options.work, f"npt-{options.size}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    result = subprocess.run([options.cli, "run", script], capture_output=True, text=True,
                            timeout=TIMEOUT, check=False)
    print(result.stdout + result.stderr)
    if result.returncode != 0:
        sys.exit(f"FAIL: {designation} ({result.returncode})")
    print(f"{designation}: a hole and a shaft, cosmetic and modeled")


if __name__ == "__main__":
    main()

# SPDX-License-Identifier: MIT
"""Writes MitCad's typical loudspeaker drivers (mitcad#7998) as command
scripts (tools/libraries/loudspeaker-drivers/*.json) and their list
designs.json: woofers, a dome tweeter and passive radiators, each with its
frame, cut-out, screw holes, cone and driver data. Run:
python3 tools/libraries/loudspeaker-drivers/generate.py tools/libraries/loudspeaker-drivers
The scripts are written from it and kept with it; SOURCES.md says where the
values are from.

A driver stands on the front of a box: z = 0 is the face of its frame that
lies on the box, z the way it looks. Its section is turned about z; in the
plane xz the second axis of a sketch is against z.
"""

import json
import math
import os
import sys

# Dry air of 20 °C at 101 325 Pa, as MitCad's.
DENSITY = 101325 / (287.05 * 293.15)
STIFFNESS = 1.4 * 101325

# The frame's outer diameter and thickness, the cut-out, the screws, the
# depth behind the box's front, the magnet, the voice coil, how deep the cone
# goes, mm; then the data sheet's first values: resistance, inductance,
# resonance, mechanical and electrical Q, area (cm²), moving mass (g),
# excursion, rated impedance and power.
WOOFERS = [
    (80, dict(frame=84, thick=4, cutout=72, circle=78, screws=4, screw=4, depth=42, magnet=55, magnet_h=14,
              coil=20, cone=10, re=5.8, le=0.25, fs=95, qms=3.5, qes=0.5, sd=31, mms=2.8, xmax=2.5, power=20)),
    (100, dict(frame=108, thick=4, cutout=93, circle=100, screws=4, screw=4.3, depth=52, magnet=70, magnet_h=17,
               coil=25, cone=14, re=5.8, le=0.35, fs=70, qms=3.8, qes=0.42, sd=52, mms=5, xmax=3, power=30)),
    (130, dict(frame=138, thick=5, cutout=120, circle=129, screws=4, screw=4.5, depth=62, magnet=80, magnet_h=20,
               coil=25, cone=18, re=5.8, le=0.45, fs=52, qms=4, qes=0.4, sd=85, mms=9.5, xmax=4, power=40)),
    (165, dict(frame=168, thick=5, cutout=146, circle=157, screws=4, screw=5, depth=74, magnet=90, magnet_h=24,
               coil=30, cone=24, re=5.8, le=0.55, fs=42, qms=4.2, qes=0.38, sd=136, mms=15, xmax=5, power=60)),
    (200, dict(frame=210, thick=6, cutout=184, circle=197, screws=6, screw=5.5, depth=92, magnet=110, magnet_h=30,
               coil=38, cone=31, re=5.7, le=0.8, fs=33, qms=4.5, qes=0.38, sd=214, mms=28, xmax=6.5, power=80)),
    (250, dict(frame=264, thick=7, cutout=234, circle=249, screws=8, screw=6, depth=112, magnet=130, magnet_h=36,
               coil=50, cone=39, re=5.6, le=1, fs=27, qms=5, qes=0.38, sd=346, mms=55, xmax=8, power=120)),
    (300, dict(frame=318, thick=8, cutout=283, circle=300, screws=8, screw=6.5, depth=130, magnet=145, magnet_h=42,
               coil=50, cone=47, re=5.5, le=1.2, fs=23, qms=5, qes=0.36, sd=515, mms=90, xmax=9, power=150)),
]
RADIATORS = [
    (130, dict(frame=138, thick=5, cutout=120, circle=129, screws=4, screw=4.5, cone=14,
               fs=36, qms=8, sd=85, mms=18, xmax=7)),
    (165, dict(frame=168, thick=5, cutout=146, circle=157, screws=4, screw=5, cone=18,
               fs=28, qms=8, sd=136, mms=32, xmax=9)),
    (200, dict(frame=210, thick=6, cutout=184, circle=197, screws=6, screw=5.5, cone=24,
               fs=22, qms=8, sd=214, mms=58, xmax=11)),
    (250, dict(frame=264, thick=7, cutout=234, circle=249, screws=8, screw=6, cone=32,
               fs=17, qms=8, sd=346, mms=115, xmax=14)),
]
TWEETER = dict(frame=100, thick=4, cutout=74, circle=86, screws=4, screw=4, depth=32, body=70,
               re=5.6, le=0.05, fs=900, qms=2.5, qes=1.2, sd=7, mms=0.35, xmax=0.4, power=15)
SOURCE = "MitCad's own typical values, of no maker's driver"
# How thick the sheet of a frame, a cone and a surround is drawn.
SHEET = 2.0
CONE_T = 1.5


def digits(value, count=3):
    """A value as a data sheet gives it."""
    return float(f"{value:.{count}g}")


def driver_values(own):
    """The whole data sheet of the first values: what follows from them by
    the definitions of the values (Small 1972), rounded."""
    omega = 2 * math.pi * own["fs"]
    mass, area = own["mms"] * 1e-3, own["sd"] * 1e-4
    compliance = 1 / (omega ** 2 * mass)
    out = {"fs": own["fs"], "qms": own["qms"], "sd": own["sd"], "mms": own["mms"], "xmax": own["xmax"],
           "cms": digits(compliance * 1e3), "vas": digits(STIFFNESS * area ** 2 * compliance * 1e3),
           "rms": digits(omega * mass / own["qms"])}
    if "re" not in own:
        return out
    force = math.sqrt(omega * mass * own["re"] / own["qes"])
    # The level at 1 m of 2.83 V in a large wall, over the resonance.
    level = 20 * math.log10(DENSITY * force * area * 2.83 / (2 * math.pi * own["re"] * mass) / 20e-6)
    out.update({"re": own["re"], "le": own["le"], "qes": own["qes"], "bl": digits(force),
                "qts": digits(own["qms"] * own["qes"] / (own["qms"] + own["qes"])),
                "impedance": 8, "power": own["power"], "sensitivity": round(level, 1), "diameter": own["coil"]})
    return out


class Section:
    """A half section in the plane xz as a loop of lines and arcs, each
    corner held by its distances from the origin."""

    def __init__(self):
        self.n = 0
        self.entities = []
        self.dimensions = []
        self.origin = self.new("p")
        self.entities.append({"id": self.origin, "type": "point", "at": [0, 0], "fixed": True})

    def new(self, prefix):
        self.n += 1
        return f"{prefix}{self.n}"

    def point(self, r, z):
        uid = self.new("p")
        self.entities.append({"id": uid, "type": "point", "at": [round(r, 6), round(-z, 6)]})
        for kind, value in (("horizontal_distance", r), ("vertical_distance", -z)):
            self.dimensions.append({"id": self.new("k"), "type": kind, "a": self.origin, "b": uid, "signed": True,
                                    "value": f"{round(value, 6):g} mm"})
        return uid

    def loop(self, corners):
        """`corners` (r, z), counter-clockwise as the sketch has them (its
        second axis is against z); one of three is reached by an arc about
        (0, the third). The region's key and each line's name, by the corner
        it leads to."""
        ids = [self.point(corner[0], corner[1]) for corner in corners]
        curves = []
        for k, corner in enumerate(corners):
            uid = self.new("c")
            if len(corner) == 3:
                self.entities.append({"id": uid, "type": "arc", "center": self.point(0, corner[2]),
                                      "start": ids[k - 1], "end": ids[k]})
            else:
                self.entities.append({"id": uid, "type": "line", "start": ids[k - 1], "end": ids[k]})
            curves.append(uid)
        count = len(curves)
        names = [f"{curves[k]}[{curves[k - 1]},{curves[(k + 1) % count]}]" for k in range(count)]
        return "r{" + ",".join(names) + "}", names

    def definition(self):
        return {"type": "sketch", "plane": "xz", "entities": self.entities, "dimensions": self.dimensions}


class Script:
    def __init__(self, title, about):
        self.steps = [{"comment": "SPDX-License-Identifier: MIT"},
                      {"comment": f"{title}: {about} One of MitCad's typical loudspeaker drivers (mitcad#7998), "
                                  "written by generate.py: its values are MitCad's own, of no maker's driver."}]
        self.n = 0

    def cmd(self, command, **fields):
        self.steps.append({"cmd": command, **fields})

    def add(self, definition, name):
        self.n += 1
        uid = f"F{self.n}"
        self.steps.append({"cmd": "add_feature", "uid": uid, "name": name, "def": definition})
        return uid

    def turned(self, name, corners):
        """A body turned about z of a section, and each corner's face."""
        section = Section()
        region, names = section.loop(corners)
        sketch = self.add(section.definition(), f"{name} section")
        uid = self.add({"type": "revolve", "profiles": [{"sketch": sketch, "region": region}], "axis": "z",
                        "extent": {"type": "full"}, "operation": "new_body"}, name)
        body = f"{uid}.b0"
        self.cmd("rename_body", uid=body, name=name)
        return body, [f"{uid}:side({own})" for own in names]

    def cut(self, name, plane, center, diameter, height, body, symmetric=False):
        definition = {"type": "cylinder", "plane": plane, "center": center, "diameter": diameter, "height": height,
                      "operation": "cut", "participants": [body]}
        if symmetric:
            definition["symmetric"] = True
        return self.add(definition, name)

    def fixing(self, own, body):
        """The cut-out's and the screws' values, the screw holes, and the
        frame a driver is placed by: in the middle of its back, for a hole of
        the cut-out's diameter."""
        for name, value, comment in (
                ("Cutout_D", own["cutout"], "The hole to cut into the box's front"),
                ("Screw_Circle_D", own["circle"], "The diameter of the circle the screw holes are on"),
                ("Screw_Hole_D", own["screw"], "The screw holes in the frame")):
            self.cmd("add_parameter", name=name, unit="mm", expression=f"{value:g} mm", group="Fixing",
                     comment=comment)
        for k in range(own["screws"]):
            angle = math.pi * (2 * k + 1) / own["screws"]
            center = [f"Screw_Circle_D / 2 * {math.cos(angle):.9f}", f"Screw_Circle_D / 2 * {math.sin(angle):.9f}"]
            self.cut(f"Screw hole {k + 1}", "xy", center, "Screw_Hole_D", f"{own['thick'] + 1:g} mm", body)
        self.add({"type": "joint_origin", "geometry": "xy", "flip": True,
                  "mount": {"name": "cutout", "kind": "shaft", "joint": "rigid", "diameter": "Cutout_D"}},
                 "Cut-out frame")

    def finish(self, frame, cone, faces, data):
        self.cmd("set_body_material", uid=frame, material="steel")
        self.cmd("set_body_appearance", uid=frame, appearance="steel_satin")
        self.cmd("set_body_material", uid=cone, material="abs")
        self.cmd("set_body_appearance", uid=cone, appearance="plastic_black")
        self.cmd("set_driver_data", data={**data, "source": SOURCE})
        self.cmd("set_driver_cone", faces=[{"body": cone, "face": face} for face in faces])
        self.steps.append({"expect": {"query": {"query": "timeline"}, "at": "features", "none": {"status": "error"}}})
        self.steps.append({"expect": {"bodies": 2}})
        return self.steps


def cone_radii(own):
    """The surround's outer and inner radius: the area is that of the circle
    through its middle."""
    outer = own["cutout"] / 2 - 1 - SHEET
    return outer, 2 * math.sqrt(own["sd"] * 100 / math.pi) - outer


def cone_of(script, own, coil):
    """The surround, the cone and the dust cap as a thin turned body, and
    its faces to the front."""
    outer, inner = cone_radii(own)
    top = own["thick"] - 1
    low = top - own["cone"]
    cap = low + 0.35 * coil
    body, faces = script.turned("Cone", [
        (0, cap), (coil, low), (inner, top), (outer, top),
        (outer, top - CONE_T), (inner, top - CONE_T), (coil, low - CONE_T), (0, cap - CONE_T)])
    return body, faces[1:4]


def woofer(size, own):
    script = Script(f"Woofer {size} mm", "a cone driver with an open basket.")
    half, thick, cut = own["frame"] / 2, own["thick"], own["cutout"] / 2 - 1
    plate = -(own["depth"] - own["magnet_h"])
    magnet, base = own["magnet"] / 2, 0.82 * own["magnet"] / 2
    frame, _ = script.turned("Frame", [
        (0, plate + SHEET), (base - SHEET, plate + SHEET), (cut - SHEET, 0), (cut - SHEET, thick), (half, thick),
        (half, 0), (cut, 0), (base, plate), (magnet, plate), (magnet, -own["depth"]), (0, -own["depth"])])
    # The basket's openings, two across each of two axes.
    for name, plane, center in (("Openings across x", "yz", [f"{-plate / 2:g} mm", 0]),
                                ("Openings across y", "xz", [0, f"{-plate / 2:g} mm"])):
        script.cut(name, plane, center, f"{-0.62 * plate:.1f} mm", f"{own['frame']} mm", frame, symmetric=True)
    script.fixing(own, frame)
    cone, faces = cone_of(script, own, own["coil"] / 2)
    return script.finish(frame, cone, faces, {"kind": "driver", "values": driver_values(own)})


def radiator(size, own):
    script = Script(f"Passive Radiator {size} mm", "a cone without a motor, open behind.")
    half, thick, cut = own["frame"] / 2, own["thick"], own["cutout"] / 2 - 1
    frame, _ = script.turned("Frame", [
        (cut - SHEET, -10), (cut - SHEET, thick), (half, thick), (half, 0), (cut, 0), (cut, -10)])
    script.fixing(own, frame)
    cone, faces = cone_of(script, own, 0.25 * own["cutout"] / 2)
    return script.finish(frame, cone, faces, {"kind": "passive_radiator", "values": driver_values(own)})


def tweeter(own):
    script = Script("Dome Tweeter 25 mm", "a dome driver closed at its back.")
    half, thick, body = own["frame"] / 2, own["thick"], own["body"] / 2
    dome = 12.5
    # The area is that of the circle through the middle of the surround.
    outer = 2 * math.sqrt(own["sd"] * 100 / math.pi) - dome
    floor, top, rise = thick - 3, thick - 1, 5
    frame, _ = script.turned("Frame", [
        (0, floor), (outer, floor), (outer, thick), (half, thick), (half, 0), (body, 0), (body, -own["depth"]),
        (0, -own["depth"])])
    script.fixing(own, frame)
    sphere = (dome ** 2 + rise ** 2) / (2 * rise)
    cone, faces = script.turned("Dome", [
        (0, top + rise), (dome, top, top + rise - sphere), (outer, top), (outer, floor), (0, floor)])
    values = driver_values({**own, "coil": 25})
    return script.finish(frame, cone, faces[1:3], {"kind": "driver", "closed_back": True, "values": values})


def number(value):
    return f"{value:g}"


def described(own, values, what):
    text = (f"{what} Frame {number(own['frame'])} mm, cut-out {number(own['cutout'])} mm, {own['screws']} screw holes "
            f"of {number(own['screw'])} mm on a circle of {number(own['circle'])} mm. "
            f"Fs {number(values['fs'])} Hz, ")
    if "qts" in values:
        text += f"Qts {number(values['qts'])}, "
    text += f"Vas {number(values['vas'])} L, Sd {number(values['sd'])} cm², Xmax {number(values['xmax'])} mm"
    if "sensitivity" in values:
        text += f", {number(values['sensitivity'])} dB at 2.83 V and 1 m"
    return text + ". Typical values of MitCad's own, consistent with each other: no maker's driver has them."


def designs():
    """Each design: its entry of designs.json and its script."""
    look = {"preview": {"up": [0, 1, 0]}, "license": "MIT"}
    out = []
    for size, own in WOOFERS:
        out.append(({"id": f"woofer-{size}", **look, "script": f"woofer-{size}.json", "name": f"Woofer {size} mm",
                     "category": "loudspeaker-woofers", "designation": f"Woofer {size} mm, typical",
                     "keywords": ["loudspeaker", "driver", "woofer", "speaker", "bass", f"{size} mm"],
                     "description": described(own, driver_values(own), "A typical cone driver for loudspeaker "
                                                                       "studies, with its driver data.")},
                    woofer(size, own)))
    values = driver_values({**TWEETER, "coil": 25})
    out.append(({"id": "dome-tweeter-25", **look, "script": "dome-tweeter-25.json", "name": "Dome Tweeter 25 mm",
                 "category": "loudspeaker-tweeters", "designation": "Dome tweeter 25 mm, typical",
                 "keywords": ["loudspeaker", "driver", "tweeter", "dome", "speaker", "treble"],
                 "description": described(TWEETER, values, "A typical dome tweeter for loudspeaker studies, closed "
                                                           "at its back, with its driver data.")},
                tweeter(TWEETER)))
    for size, own in RADIATORS:
        out.append(({"id": f"passive-radiator-{size}", **look, "script": f"passive-radiator-{size}.json",
                     "name": f"Passive Radiator {size} mm", "category": "loudspeaker-radiators",
                     "designation": f"Passive radiator {size} mm, typical",
                     "keywords": ["loudspeaker", "passive radiator", "drone cone", "speaker", "bass"],
                     "description": described(own, driver_values(own), "A typical passive radiator, a cone without "
                                                                       "a motor, for loudspeaker studies.")},
                    radiator(size, own)))
    return out


def listing(entries):
    return {
        "comment": "SPDX-License-Identifier: MIT. MitCad's typical loudspeaker drivers (mitcad#7998), written by "
                   "generate.py and built by script_designs.py into a library of their own (not the parts library: "
                   "make-parts-library.py leaves this folder out, mitcad#4435). SOURCES.md says where their values "
                   "are from.",
        "categories": [{"id": "loudspeaker-woofers", "name": "Loudspeakers/Woofers"},
                       {"id": "loudspeaker-tweeters", "name": "Loudspeakers/Tweeters"},
                       {"id": "loudspeaker-radiators", "name": "Loudspeakers/Passive radiators"}],
        "sources": "SOURCES.md",
        "library_version": "0.1.0",
        "components": entries}


def written(steps):
    """A script as text, a step a line."""
    return "[\n" + ",\n".join("  " + json.dumps(step, ensure_ascii=False) for step in steps) + "\n]\n"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    entries = []
    for entry, steps in designs():
        entries.append(entry)
        with open(os.path.join(sys.argv[1], entry["script"]), "w", encoding="utf-8", newline="\n") as f:
            f.write(written(steps))
    with open(os.path.join(sys.argv[1], "designs.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(listing(entries), indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()

# SPDX-License-Identifier: MIT
"""A loudspeaker drawn for the loudspeaker studies' tests (mitcad#7998): a
box with its drivers as components, a port that a parameter lengthens and a
brace, as steps for `mitcad-cli run`; the runs; and the closed formulas the
answers are held to.

The box lies on its back: z is the way the drivers look, y up in the room,
the origin under the middle of the front. Everything is in millimeters.
"""

import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(100)

# A dry gas of 28.96 g/mol at 20 °C and 101 325 Pa, as the study's air.
KELVIN = 293.15
DENSITY = 101325 / (287.05 * KELVIN)
SOUND = math.sqrt(1.4 * 287.05 * KELVIN)

PORT_OUTER = 56.0
PORT_INNER = 50.0


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted, tolerance, what):
    """Within a share of `wanted`."""
    check(value is not None and abs(value - wanted) <= tolerance * abs(wanted),
          f"{what}: {value}, wanted {wanted:.6g} within {100 * tolerance:.3g} %")


def close(value, wanted, tolerance, what):
    """Within an absolute difference."""
    check(value is not None and abs(value - wanted) <= tolerance,
          f"{what}: {value}, wanted {wanted:.6g} within {tolerance:g}")


class Folder:
    """mitcad-cli in one folder, with the unfinished features the loudspeaker
    studies are among (docs/experimental.md)."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = os.path.abspath(folder)
        os.makedirs(self.folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def forget(self, *caches):
        """Takes away the solved studies an earlier run of the test left
        here: this run solves its own."""
        for name in caches:
            shutil.rmtree(self.path(name), ignore_errors=True)

    def write(self, name, value):
        with open(self.path(name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as f:
            return json.load(f)

    def call(self, what, args, timeout=None):
        done = subprocess.run([self.cli, "--experimental"] + args, cwd=self.folder, capture_output=True, text=True,
                              encoding="utf-8", timeout=timeout or TIMEOUT, check=False)
        check(done.returncode == 0, f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")
        return done.stdout

    def run(self, name, steps, opened=None, save=None, queries=(), timeout=None):
        """Runs the script `steps` on `opened`, saving to `save`: the answer
        of each step and of each query after them."""
        self.write(f"{name}.json", steps)
        args = ["run", f"{name}.json", "--answers", f"{name}-answers.json"]
        if opened:
            args += ["--open", opened]
        for k, query in enumerate(queries):
            self.write(f"{name}-query{k}.json", query)
            args += ["--query", f"{name}-query{k}.json", f"{name}-query{k}-answer.json"]
        if save:
            args += ["--save", save]
        self.call(name, args, timeout)
        return (self.read(f"{name}-answers.json"),
                [self.read(f"{name}-query{k}-answer.json") for k in range(len(queries))])

    def solve(self, design, study, *options, timeout=None):
        """`mitcad-cli simulate`: the results in brief."""
        out = self.call("simulate " + " ".join(options), ["simulate", design, study, *options], timeout)
        return json.loads(out)


class Driver:
    """A driver or passive radiator as a turned body: a flange on the front
    of the box, a basket behind it that ends in the box, and the cone's face
    in a recess."""

    def __init__(self, name, values, at=(0.0, 0.0), flange=150.0, basket=130.0, depth=60.0, cone=130.0,
                 kind="driver", hole=None, flange_height=4.0, closed_back=False,
                 sunk=0.0, standing=False):
        self.name = name
        self.values = values
        self.at = at
        self.flange = flange
        self.basket = basket
        self.depth = depth
        self.cone = cone
        self.kind = kind
        self.hole = hole or basket + 6.0
        self.flange_height = flange_height
        self.closed_back = closed_back
        # The recess of its flange in the front.
        self.sunk = sunk
        # On the box instead of in it.
        self.standing = standing

    def displaced(self, wall):
        """What it takes from the box's air, less the ring of air around it in
        the panel, mm³."""
        if self.standing:
            return 0.0
        wall -= self.sunk
        behind = math.pi / 4 * self.basket ** 2 * (self.depth - wall)
        around = math.pi / 4 * (self.hole ** 2 - self.basket ** 2) * wall
        return behind - around


WOOFER = {"re": 5.6, "le": 0, "fs": 45, "qms": 4, "qes": 0.42, "vas": 14, "sd": 120, "xmax": 5, "impedance": 8,
          "power": 60}


class Speaker:
    """The steps that make the box; `inner` its air by x, y and z."""

    def __init__(self, inner, wall, drivers, port=None, brace=False, leak=None, material="mdf_raw", more_ports=()):
        self.inner = inner
        self.wall = wall
        self.drivers = drivers
        self.material = material
        self.front = inner[2] + 2 * wall
        self.count = 0
        self.port = port
        # Where others like it are, of the same length.
        self.more_ports = more_ports
        self.steps = []
        self.body = "F1.b0"
        self._box(brace, leak)
        self.bodies = [self.body]
        for driver in drivers:
            self._driver(driver)

    def _add(self, definition):
        self.count += 1
        uid = f"F{self.count}"
        self.steps.append({"cmd": "add_feature", "uid": uid, "def": definition})
        self.steps.append({"expect": {"feature": uid, "status": "ok"}})
        return uid

    def _plane(self, height):
        return self._add({"type": "construction_plane",
                          "definition": {"type": "offset", "plane": "xy", "distance": height}})

    def _block(self, plane, size, operation, y=0.0):
        definition = {"type": "box", "plane": plane, "corner": [-size[0] / 2, y - size[1] / 2],
                      "length": size[0], "width": size[1], "height": size[2], "operation": operation}
        if operation != "new_body":
            definition["participants"] = [self.body]
        return self._add(definition)

    def _cylinder(self, plane, at, diameter, height, operation, body=None):
        definition = {"type": "cylinder", "plane": plane, "center": list(at), "diameter": diameter,
                      "height": height, "operation": operation}
        if operation != "new_body":
            definition["participants"] = [body]
        return self._add(definition)

    def _box(self, brace, leak):
        x, y, z = self.inner
        wall = self.wall
        if self.port:
            self.steps.append({"cmd": "add_parameter", "name": "PortLength", "value": self.port[2]})
        self._block("xy", (x + 2 * wall, y + 2 * wall, self.front), "new_body")
        self._block(self._plane(wall), (x, y, z), "cut")
        front = self._holes()
        if self.port:
            for at in (self.port[:2], *self.more_ports):
                self._cylinder(front, at, PORT_INNER, -(wall + 1), "cut", "F1.b0")
                self._add({"type": "tube", "plane": front, "center": list(at), "diameter": PORT_OUTER,
                           "inner_diameter": PORT_INNER, "height": "-PortLength", "operation": "join",
                           "participants": ["F1.b0"]})
        if leak:
            self._cylinder(front, leak[:2], leak[2], -(wall + 1), "cut", "F1.b0")
        if brace:
            # From side to side through the middle of the box, standing on the
            # back and two thirds as deep as the box. A bar between the sides
            # alone would go along where both swing the same way, and only add
            # its mass to them.
            self._block(self._plane(wall - 1), (x + 2, 40, 2 * z / 3 + 1), "join")

    def _holes(self):
        """The drivers' openings and recesses; the plane of the front."""
        front = self._plane(self.front)
        for driver in self.drivers:
            if driver.standing:
                continue
            self._cylinder(front, driver.at, driver.hole, -(self.wall + 1), "cut", self.body)
            if driver.sunk:
                self._cylinder(front, driver.at, driver.flange, -driver.sunk, "cut", self.body)
        return front

    def _driver(self, driver):
        height = self.front - driver.sunk + (driver.depth if driver.standing else 0)
        self.steps.append({"cmd": "create_component", "name": driver.name,
                           "transform": {"translation": [*driver.at, height]}})
        flange = self._cylinder("xy", (0, 0), driver.flange, driver.flange_height, "new_body")
        body = f"{flange}.b0"
        self._cylinder("xy", (0, 0), driver.basket, -driver.depth, "join", body)
        recess = self._cylinder(self._plane(1), (0, 0), driver.cone, driver.flange_height, "cut", body)
        self.steps.append({"cmd": "set_driver_data", "component": driver.name,
                           "data": {"kind": driver.kind, "values": driver.values,
                                    **({"closed_back": True} if driver.closed_back else {})}})
        self.steps.append({"cmd": "set_driver_cone", "component": driver.name,
                           "faces": [{"body": body, "face": f"{recess}:bottom"}]})
        self.steps.append({"cmd": "activate_component", "component": "C0"})
        self.bodies.append({"body": body, "occurrence": f"{driver.name}:1"})

    def volume(self, length=None):
        """The air of the box, L, with a port of `length`."""
        x, y, z = self.inner
        volume = x * y * z - sum(driver.displaced(self.wall) for driver in self.drivers)
        if self.port:
            length = self.port[2] if length is None else length
            volume -= (1 + len(self.more_ports)) * math.pi / 4 * PORT_OUTER ** 2 * (length - self.wall)
        return volume * 1e-6

    def study(self, name="Loudspeaker1", **values):
        """The study without losses and with nothing to solve, but for
        `values`."""
        loudspeaker = {"losses": {"absorption": 0, "leak": 0, "port": 0},
                       "air_and_walls": {"solve": False, "up": [0, 1, 0]},
                       "radiation": {"solve": False}}
        loudspeaker.update(values)
        return {"cmd": "add_simulation_study", "kind": "loudspeaker", "name": name, "bodies": self.bodies,
                "materials": [{"body": self.body, "material": self.material}], "loudspeaker": loudspeaker}


def rim(folder, design, height, radius, at=None):
    """The edges of the round opening of `radius` on the front of the box, the
    one with its middle at `at` when there are more."""
    _, (answer,) = folder.run("rim", [], opened=design, queries=[
        {"query": "edges", "body": "F1.b0", "geometry": True, "curve": "circle", "radius": radius}])
    names = [edge["name"] for edge in answer["edges"] if abs(edge["center"][2] - height) < 1e-6
             and (at is None or math.dist(edge["center"][:2], at) < 1e-6)]
    check(len(names) == 1, f"the rim at {height}: {answer}")
    return {"body": {"body": "F1.b0"}, "edges": names}


class Motor:
    """What follows from a driver's data sheet, in SI units."""

    def __init__(self, values):
        self.sd = values["sd"] * 1e-4
        self.vas = values["vas"] * 1e-3
        self.fs = values["fs"]
        self.re = values["re"]
        compliance = self.vas / (DENSITY * SOUND ** 2 * self.sd ** 2)
        self.mass = 1 / ((2 * math.pi * self.fs) ** 2 * compliance)
        self.force = math.sqrt(2 * math.pi * self.fs * self.mass * self.re / values["qes"])
        self.qts = values["qms"] * values["qes"] / (values["qms"] + values["qes"])

    def closed(self, volume):
        """The resonance and the Q in a closed box of `volume` litres."""
        grows = math.sqrt(1 + self.vas / (volume * 1e-3))
        return self.fs * grows, self.qts * grows

    def level(self, frequency, volume, volts=2.83):
        """dB at 1 m before a large wall in a closed box: a second order
        high-pass over ρ Bl Sd U / (2π Re Mms) (Small, J. Audio Eng. Soc. 20,
        1972)."""
        resonance, quality = self.closed(volume)
        x = frequency / resonance
        high_pass = x * x / math.sqrt((1 - x * x) ** 2 + (x / quality) ** 2)
        plateau = DENSITY * self.force * self.sd * volts / (2 * math.pi * self.re * self.mass)
        return 20 * math.log10(plateau * high_pass / 20e-6)


def tuning(volume, length):
    """Helmholtz's resonance of `volume` litres through the port, one end
    flush in the front (8/3π of its radius more) and one free (0.6133), Hz."""
    radius = PORT_INNER / 2 * 1e-3
    area = math.pi * radius ** 2
    whole = length * 1e-3 + (8 / (3 * math.pi) + 0.6133) * radius
    return SOUND / (2 * math.pi) * math.sqrt(area / (volume * 1e-3 * whole))


def arguments(description):
    """--cli and --work, and --long for the cases of minutes."""
    import argparse
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--long", action="store_true")
    return parser.parse_args()

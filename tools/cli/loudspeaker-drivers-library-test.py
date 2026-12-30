# SPDX-License-Identifier: MIT
"""MitCad's typical loudspeaker drivers (tools/libraries/loudspeaker-drivers,
mitcad#7998): the scripts are what generate.py writes; built into a library by
script_designs.py and checked; each driver's size, cut-out and driver data,
the data held to the definitions of the values written out here; and two boxes
made with drivers of the library in their cut-outs: a
two-way one and one with a passive radiator, closed all round, the air behind
an open basket counted with the box's.

  python3 loudspeaker-drivers-library-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>
"""

import argparse
import filecmp
import math
import os
import subprocess
import sys

from loudspeaker_design import DENSITY, SOUND, TIMEOUT, Driver, Folder, Speaker, check, close, near

BOX = {"query": "loudspeaker_box", "study": "Loudspeaker1"}
# As the ticket asks for them: the frame, how far the driver goes behind the
# front, and the cut-out, mm.
SIZES = {"woofer-80": (84, 42, 72), "woofer-100": (108, 52, 93), "woofer-130": (138, 62, 120),
         "woofer-165": (168, 74, 146), "woofer-200": (210, 92, 184), "woofer-250": (264, 112, 234),
         "woofer-300": (318, 130, 283), "dome-tweeter-25": (100, 32, 74), "passive-radiator-130": (138, 11.5, 120),
         "passive-radiator-165": (168, 15.5, 146), "passive-radiator-200": (210, 20.5, 184),
         "passive-radiator-250": (264, 27.5, 234)}
FOLDERS = {"woofer": "loudspeaker-woofers", "dome": "loudspeaker-tweeters", "passive": "loudspeaker-radiators"}


def path_of(driver):
    return f"library/{FOLDERS[driver.split('-')[0]]}/{driver}.mitcad"


def execute(what, command, cwd):
    done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT,
                          check=False)
    check(done.returncode == 0, f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")
    return done.stdout + done.stderr


def make_library(cli, folder, libraries):
    """The scripts as generate.py writes them, and the library of them."""
    source = os.path.join(libraries, "loudspeaker-drivers")
    again = folder.path("written")
    os.makedirs(again, exist_ok=True)
    execute("generate.py", [sys.executable, os.path.join(source, "generate.py"), again], folder.folder)
    names = [f"{driver}.json" for driver in SIZES] + ["designs.json"]
    _, other, missing = filecmp.cmpfiles(source, again, names, shallow=False)
    check(not other and not missing, f"generate.py writes other scripts than those kept: {other + missing}")
    if not os.path.exists(folder.path("library")):
        execute("library init", [cli, "library", "init", "library", "--id", "test-drivers", "--name", "Drivers"],
                folder.folder)
    execute("script_designs.py", [sys.executable, os.path.join(libraries, "script_designs.py"), "--cli", cli,
                                  "--out", folder.path("library"), "--designs", source, "--work", folder.folder,
                                  "--no-render", "--experimental"], folder.folder)
    told = execute("library check", [cli, "library", "check", "library"], folder.folder)
    check(f"{len(SIZES)} components, no errors" in told, f"library check: {told}")


def check_driver(folder, driver):
    """A driver's size and what its data sheet gives."""
    _, (data, instances, parameters) = folder.run(driver, [], opened=path_of(driver), queries=[
        {"query": "driver_data", "component": "C0"}, {"query": "instances", "properties": True}, {"query": "parameters"}])
    frame, behind, cutout = SIZES[driver]
    rows = instances["instances"] if isinstance(instances, dict) else instances
    low = [min(row["bbox"]["min"][k] for row in rows) for k in range(3)]
    high = [max(row["bbox"]["max"][k] for row in rows) for k in range(3)]
    close(high[0] - low[0], frame, 0.1, f"{driver}: its frame")
    close(-low[2], behind, 0.1, f"{driver}: behind the front")
    check(next(row["value"] for row in parameters if row["name"] == "Cutout_D") == cutout, f"{driver}: its cut-out")

    check(data["contradictions"] == [] and data["missing"] is None and data["unknown"] == [],
          f"{driver}: {data['contradictions']}, {data['missing']}, {data['unknown']}")
    check("no maker" in data["written"]["source"], f"{driver}: its source is said")
    values = {row["key"]: row["value"] for row in data["given"]}
    mass, area = values["mms"] * 1e-3, values["sd"] * 1e-4
    omega = 2 * math.pi * values["fs"]
    near(values["cms"] * 1e-3, 1 / (omega ** 2 * mass), 0.01, f"{driver}: Cms")
    near(values["vas"] * 1e-3, DENSITY * SOUND ** 2 * area ** 2 * values["cms"] * 1e-3, 0.01, f"{driver}: Vas")
    near(values["rms"], omega * mass / values["qms"], 0.01, f"{driver}: Rms")
    if data["kind"] == "driver":
        near(values["bl"] ** 2, omega * mass * values["re"] / values["qes"], 0.02, f"{driver}: Bl")
        near(1 / values["qts"], 1 / values["qms"] + 1 / values["qes"], 0.01, f"{driver}: Qts")
        # The efficiency 4π²/c³ · fs³ Vas / Qes at 2.83 V over the coil's
        # resistance (Small 1972).
        efficiency = 4 * math.pi ** 2 / SOUND ** 3 * values["fs"] ** 3 * values["vas"] * 1e-3 / values["qes"]
        watts = 2.83 ** 2 / values["re"]
        level = 10 * math.log10(efficiency * watts * DENSITY * SOUND / (2 * math.pi) / (20e-6) ** 2)
        close(values["sensitivity"], level, 0.15, f"{driver}: its sensitivity")
    check(data["closed_back"] == (driver == "dome-tweeter-25"), f"{driver}: {data['closed_back']}")
    check(data["kind"] == ("passive_radiator" if driver.startswith("passive") else "driver"), driver)
    check(len(data["written"]["cone"]) >= 2, f"{driver}: its cone's faces")


class Fitted(Speaker):
    """A box whose drivers are the library's, by the names of their designs."""

    def _driver(self, driver):
        self.steps.append({
            "cmd": "insert_component", "path": path_of(driver.name), "name": driver.name,
            "transform": {"translation": [*driver.at, self.front]}})
        # The frame it is placed by looks into the cut-out.
        self.steps.append({"expect": {"query": {"query": "mount_frames", "occurrence": f"{driver.name}:1"},
                                      "result": {"frames": [{"name": "cutout", "kind": "shaft", "frame": {
                                          "origin": [*driver.at, self.front], "z_axis": [0, 0, -1]}}]}}})


def boxed(folder, name, inner, drivers):
    """A box of 18 mm with drivers of the library (name, place): what Box
    Response says of it."""
    speaker = Fitted(inner, 18, [Driver(own, {}, at=at, hole=float(SIZES[own][2])) for own, at in drivers])
    _, (instances,) = folder.run(name, speaker.steps, save=f"{name}.mitcad", queries=[{"query": "instances"}])
    rows = instances["instances"] if isinstance(instances, dict) else instances
    speaker.bodies = [{"body": row["body"], "occurrence": row["occurrence"]} for row in rows]
    check(len(rows) == 1 + 2 * len(drivers), f"{name}: the box, and two bodies a driver: {rows}")
    _, (box,) = folder.run(f"{name}-study", [speaker.study()], opened=f"{name}.mitcad", queries=[BOX])
    check(box["found"], f"{name}: {box['problem']}")
    return box, inner[0] * inner[1] * inner[2] * 1e-6 - box["response"]["chambers"][0]["volume"]


def turned(*corners):
    """The volume of a half section turned about its axis, L: (r, z) in mm,
    counter-clockwise; what lies the other way round counts as less."""
    return math.pi / 3 * sum((z - w) * (q * q + q * r + r * r)
                             for (q, w), (r, z) in zip(corners, corners[1:] + corners[:1])) * 1e-6


def taken_by_two_way(wall):
    """What the woofer of 165 mm and the tweeter take from the air of a box
    with their cut-outs, by the measures generate.py draws them with."""
    # Behind the front: the magnet and the basket's sheet, less its four round
    # openings of 31 mm, through 2.7 mm along the radius on an average.
    frame = turned((0, -74), (45, -74), (45, -50), (36.9, -50), (72, 0), (70, 0), (34.9, -48), (0, -48))
    openings = 4 * math.pi / 4 * 31 ** 2 * 2.7e-6
    # From the front's plane to the back of the cone, which rises over it at
    # the surround.
    cone = turned((0, -16.25), (15, -21.5), (61.59, 2.5), (70, 2.5), (70, 0), (0, 0))
    tweeter = turned((0, -32), (35, -32), (35, 0), (0, 0))
    # The air in the cut-outs is the box's too.
    cutouts = math.pi / 4 * (146 ** 2 + 74 ** 2) * wall * 1e-6
    return frame - openings + cone + tweeter - cutouts


def boxes(folder):
    box, taken = boxed(folder, "two-way", (200, 360, 250), [("woofer-165", (0, -70)), ("dome-tweeter-25", (0, 100))])
    check(box["response"]["box_type"] == "closed" and len(box["response"]["chambers"]) == 1, "a closed box")
    check([row["rear"] for row in box["drivers"]] == [{"chamber": 0}, "closed"], f"the sides: {box['drivers']}")
    # 0.025 L: what is behind the front is hardly more than the cut-outs. Were
    # the basket closed, it would be 0.38 L.
    close(taken, taken_by_two_way(18), 0.003, "what the drivers take of the box, L")
    near(box["response"]["chambers"][0]["resonance"],
         42 * math.sqrt(1 + 25.1 / box["response"]["chambers"][0]["volume"]), 0.02, "the woofer in the box")

    box, _ = boxed(folder, "passive", (200, 380, 250), [("woofer-130", (0, 100)), ("passive-radiator-165", (0, -80))])
    check(box["response"]["box_type"] == "passive_radiator", box["response"]["box_type"])
    near(box["response"]["tunings"][0]["frequency"],
         28 * math.sqrt(1 + 26.5 / box["response"]["chambers"][0]["volume"]), 0.02, "the radiator's tuning")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--libraries", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = os.path.abspath(args.cli)
    folder = Folder(cli, args.work)
    make_library(cli, folder, os.path.abspath(args.libraries))
    for driver in SIZES:
        check_driver(folder, driver)
    boxes(folder)
    print(f"{len(SIZES)} drivers, a two-way box and one with a passive radiator")


if __name__ == "__main__":
    main()

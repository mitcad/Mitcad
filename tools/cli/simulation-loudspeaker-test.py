# SPDX-License-Identifier: MIT
"""Loudspeaker studies on the real kernel, from the bodies to Box Response
(mitcad#7998): a closed box of 200 x 300 x 250 mm, the same with a port and
one with a passive radiator, their air measured from the bodies and their
numbers held to the closed formulas; Tune To, which puts the port's length
into the design's parameter in one step, also when it is the length of two
ports; a tweeter that stands on the box; and a leak, refused with its place.
Without losses the formulas hold exactly; the air of round bodies is measured
from their faces divided into triangles.

  python3 simulation-loudspeaker-test.py --cli <mitcad-cli> --work <folder>
"""

import math

from loudspeaker_design import (PORT_INNER, WOOFER, Driver, Folder, Motor, Speaker, arguments, check, close, near,
                                rim, tuning)

BOX = {"query": "loudspeaker_box", "study": "Loudspeaker1"}
LENGTH = 120.0


def closed_box(folder):
    speaker = Speaker((200, 300, 250), 18, [Driver("Woofer", WOOFER)])
    steps = speaker.steps + [
        speaker.study(),
        {"expect": {"query": {"query": "simulation_check", "study": "Loudspeaker1"},
                    "result": {"ready": True, "problems": []}}}]
    _, (box, results, studies) = folder.run("closed", steps, queries=[
        BOX, {"query": "simulation_results", "study": "Loudspeaker1"}, {"query": "simulation_studies"}])
    check(box["found"], f"the closed box: {box['problem']}")
    check([box["drivers"][0]["front"], box["drivers"][0]["rear"]] == ["outside", {"chamber": 0}],
          f"the driver's sides: {box['drivers']}")
    response = box["response"]
    check(response["box_type"] == "closed" and len(response["chambers"]) == 1, "one closed chamber")
    volume = response["chambers"][0]["volume"]
    near(volume, speaker.volume(), 2e-3, "the closed box's air")
    motor = Motor(WOOFER)
    near(response["chambers"][0]["resonance"], motor.closed(volume)[0], 5e-3, "its resonance with the driver")
    for frequency, level in zip(response["frequencies"], response["level"]):
        close(level, motor.level(frequency, volume), 0.1, f"the level at {frequency:.0f} Hz")
    # Solved at once: the results are there without a solve, and the Browser's
    # row has how low it plays.
    check(results["solved"] and results["current"] and results["box"]["lower_limit"] == response["lower_limit"],
          "the results without a solve")
    check(studies[0]["loudspeaker_results"]["box_type"] == "closed", f"the study's row: {studies}")


def vented_box(folder):
    # The driver up, the port low.
    speaker = Speaker((200, 300, 250), 18, [Driver("Woofer", WOOFER, at=(0, 60))], port=(0, -100, LENGTH))
    folder.run("vented", speaker.steps, save="vented.mitcad")
    port = {"name": "Port 1", "mouth": rim(folder, "vented.mitcad", speaker.front, PORT_INNER / 2),
            "parameter": "PortLength"}
    _, (box,) = folder.run("vented-study", [speaker.study(ports=[port])], opened="vented.mitcad",
                           save="vented-study.mitcad", queries=[BOX])
    check(box["found"], f"the vented box: {box['problem']}")
    response = box["response"]
    check(response["box_type"] == "vented", response["box_type"])
    volume = response["chambers"][0]["volume"]
    near(volume, speaker.volume(), 2e-3, "the vented box's air")
    near(box["air"]["ports"][0]["length"], LENGTH, 2e-3, "the port's length")
    near(box["air"]["ports"][0]["area"], math.pi / 4 * PORT_INNER ** 2, 5e-3, "the port's opening")
    now = response["tunings"][0]
    check(now["by"] == "Port 1", f"the tuning's port: {now}")
    near(now["frequency"], tuning(volume, LENGTH), 5e-3, "the tuning")

    # 10 % higher takes a shorter port; the design has its length then, and
    # one Undo the length of before.
    wanted = round(1.1 * now["frequency"], 1)
    parameter = {"query": "parameters"}
    answers, (after, tuned) = folder.run("tuned", [
        {"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": "Port 1", "frequency": wanted},
    ], opened="vented-study.mitcad", queries=[BOX, parameter])
    answer = answers[0]
    check(answer["parameter"] == "PortLength" and answer["before"] == LENGTH, f"Tune To: {answer}")
    length = next(row["value"] for row in tuned if row["name"] == "PortLength")
    check(length == answer["value"] and length < LENGTH, f"the port's parameter: {length}, {answer}")
    near(after["response"]["tunings"][0]["frequency"], wanted, 2e-3, "the box tuned")
    near(tuning(speaker.volume(length), length), wanted, 1e-2, "the formula with the new length")
    folder.run("undone", [
        {"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": "Port 1", "frequency": wanted},
        {"cmd": "undo"},
        {"expect": {"parameter": "PortLength", "value": LENGTH}},
        {"expect": {"command": {"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": "Port 9", "frequency": 40},
                    "error_contains": "there is no port Port 9"}},
    ], opened="vented-study.mitcad")


def two_ports(folder):
    """Two ports with one length have one tuning together, by either name."""
    places = [(-50, -100), (50, -100)]
    speaker = Speaker((200, 300, 250), 18, [Driver("Woofer", WOOFER, at=(0, 60))], port=(*places[0], LENGTH),
                      more_ports=places[1:])
    folder.run("two-ports", speaker.steps, save="two-ports.mitcad")
    ports = [{"name": f"Port {k}", "mouth": rim(folder, "two-ports.mitcad", speaker.front, PORT_INNER / 2, at),
              "parameter": "PortLength"} for k, at in enumerate(places, 1)]
    _, (box,) = folder.run("two-ports-study", [speaker.study(ports=ports)], opened="two-ports.mitcad",
                           save="two-ports-study.mitcad", queries=[BOX])
    (now,) = box["response"]["tunings"]
    # Half the box for each.
    near(now["frequency"], tuning(speaker.volume() / 2, LENGTH), 5e-3, "the tuning by two ports")
    other = {"Port 1": "Port 2", "Port 2": "Port 1"}[now["by"]]
    wanted = round(0.9 * now["frequency"], 1)
    (answer,), (after,) = folder.run("two-ports-tuned", [
        {"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": other, "frequency": wanted},
    ], opened="two-ports-study.mitcad", queries=[BOX])
    near(after["response"]["tunings"][0]["frequency"], wanted, 2e-3, "the box tuned by two ports")
    near(tuning(speaker.volume(answer["value"]) / 2, answer["value"]), wanted, 1e-2, "the formula with their length")


def standing_tweeter(folder):
    """A driver closed at its back is no leak where it does not touch the
    box's air."""
    dome = {"re": 5.4, "le": 0, "fs": 900, "qms": 3, "qes": 1.0, "vas": 0.01, "sd": 7, "xmax": 0.5}
    speaker = Speaker((200, 300, 250), 18, [
        Driver("Woofer", WOOFER), Driver("Tweeter", dome, at=(0, 130), flange=40, basket=36, depth=20, cone=30,
                                         closed_back=True, standing=True)])
    _, (box,) = folder.run("standing", speaker.steps + [speaker.study()], queries=[BOX])
    check(box["found"], f"a tweeter on the box: {box['problem']}")
    check([box["drivers"][1]["front"], box["drivers"][1]["rear"]] == ["outside", "closed"],
          f"the tweeter's sides: {box['drivers']}")
    near(box["response"]["chambers"][0]["volume"], speaker.volume(), 2e-3, "the air under a standing tweeter")


def passive_radiator(folder):
    radiator = {"fs": 28, "vas": 25, "qms": 6, "sd": 120, "xmax": 8}
    speaker = Speaker((200, 340, 250), 18, [
        Driver("Woofer", WOOFER, at=(0, 82)),
        Driver("Radiator", radiator, at=(0, -82), kind="passive_radiator", depth=40)])
    _, (box,) = folder.run("passive", speaker.steps + [speaker.study()], queries=[BOX])
    check(box["found"], f"the box with a passive radiator: {box['problem']}")
    response = box["response"]
    check(response["box_type"] == "passive_radiator", response["box_type"])
    volume = response["chambers"][0]["volume"]
    near(volume, speaker.volume(), 2e-3, "its air")
    # Its own resonance, stiffer by the box's air.
    near(response["tunings"][0]["frequency"], 28 * math.sqrt(1 + 25 / volume), 5e-3, "the radiator's tuning")
    check(response["tunings"][0]["by"].startswith("Radiator"), f"the tuning by: {response['tunings']}")


def leak(folder):
    at = (85.0, -135.0)
    speaker = Speaker((200, 300, 250), 18, [Driver("Woofer", WOOFER)], leak=(*at, 8.0))
    _, (box, problems) = folder.run("leak", speaker.steps + [
        speaker.study(),
        {"expect": {"query": {"query": "simulation_results", "study": "Loudspeaker1"},
                    "error_contains": "the box leaks behind Woofer"}},
    ], queries=[BOX, {"query": "simulation_check", "study": "Loudspeaker1"}])
    check(not box["found"] and "leaks" in box["problem"]["text"], f"a box with a hole: {box}")
    place = box["problem"]["at"]
    check(math.hypot(place[0] - at[0], place[1] - at[1]) <= 6 and
          speaker.front - 24 <= place[2] <= speaker.front + 6,
          f"the leak's place {place}, the hole is at {at} in the front")
    # The hole's wall is measured on its triangles, a little inside the circle.
    near(box["problem"]["width"], 8.0, 0.05, "the hole's width")
    check(not problems["ready"], "a box that leaks is not ready")


def main():
    args = arguments(__doc__)
    folder = Folder(args.cli, args.work)
    closed_box(folder)
    vented_box(folder)
    two_ports(folder)
    standing_tweeter(folder)
    passive_radiator(folder)
    leak(folder)
    print("loudspeaker boxes: closed, vented and tuned, two ports, a standing tweeter, passive radiator, leak")


if __name__ == "__main__":
    main()

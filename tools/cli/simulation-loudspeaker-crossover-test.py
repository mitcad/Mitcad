# SPDX-License-Identifier: MIT
"""The crossover of a two-way loudspeaker on the real kernel (mitcad#7998):
filters of a known kind have the parts their formulas give, the sound through
them is that of the network worked out here, the whole is the sum of its two
ways, other ways are looked at without a change of the study, a fit comes
nearer to its target with parts that are sold, the parts go into the bill of
materials and the curves into files.

  python3 simulation-loudspeaker-crossover-test.py --cli <mitcad-cli> --work <folder>
"""

import cmath
import json
import math
import os

from loudspeaker_design import WOOFER, Driver, Folder, Speaker, arguments, check, close, near

STUDY = "Loudspeaker1"
CROSSOVER = {"query": "loudspeaker_crossover", "study": STUDY}
BOX = {"query": "loudspeaker_box", "study": STUDY}
TWEETER = {"re": 5.4, "le": 0, "fs": 900, "qms": 3, "qes": 1.0, "vas": 0.01, "sd": 7, "xmax": 0.5, "impedance": 6}
LOAD = 8.0
AT = 2500.0
E12 = (10, 12, 15, 18, 22, 27, 33, 39, 47, 56, 68, 82)
E24 = (10, 11, 12, 13, 15, 16, 18, 20, 22, 24, 27, 30, 33, 36, 39, 43, 47, 51, 56, 62, 68, 75, 82, 91)


def filter_of(kind, **fields):
    return {"kind": {"type": kind, "family": "linkwitz_riley", "order": 2, "frequency": AT, **fields}}


def ways(**more):
    return [{"name": "Low", "drivers": ["Woofer:1"], "filters": [filter_of("low_pass", load=LOAD)]},
            {"name": "High", "drivers": ["Tweeter:1"], "filters": [filter_of("high_pass", load=LOAD)], **more}]


def phasor(level, degrees):
    return cmath.rect(10 ** (level / 20), math.radians(degrees))


def curves(answer, way):
    return [phasor(a, b) for a, b in zip(answer["way_curves"][way]["level"], answer["way_curves"][way]["phase"])]


def through(parts, frequency, load):
    """What a source without resistance leaves at `load` behind the parts of
    one filter of the second order: the first in the way, the second
    beside."""
    impedances = []
    for part in parts:
        omega = 2 * math.pi * frequency
        if part["kind"] == "inductor":
            impedances.append(complex(part.get("resistance") or 0, omega * part["value"] * 1e-3))
        else:
            impedances.append(1 / (1j * omega * part["value"] * 1e-6))
    beside = 1 / (1 / impedances[1] + 1 / load)
    return beside / (beside + impedances[0])


def known_filters(folder):
    """The parts and the sound of filters of a known kind, and the sum."""
    alone = [{"name": "Low", "drivers": ["Woofer:1"]}, {"name": "High", "drivers": ["Tweeter:1"], "amplifier": 2}]
    _, (bare, answer) = folder.run("known", [], opened="two-way.mitcad", queries=[
        {**CROSSOVER, "ways": alone}, CROSSOVER])
    by_way = [[part for part in answer["parts"] if part["way"] == way] for way in (0, 1)]
    inductance = 1e3 * LOAD / (math.pi * AT)
    capacitance = 1e6 / (4 * math.pi * AT * LOAD)
    check([part["kind"] for part in by_way[0]] == ["inductor", "capacitor"] and
          [part["kind"] for part in by_way[1]] == ["capacitor", "inductor"], f"the parts: {answer['parts']}")
    for parts in by_way:
        for part in parts:
            near(part["value"], inductance if part["kind"] == "inductor" else capacitance, 1e-6,
                 f"the {part['kind']} for {LOAD} Ω")
    # Each way alone on an amplifier: its impedance is its drivers' own.
    check(len(bare["impedance"]) == 2, "two amplifiers without filters")
    for way, parts in enumerate(by_way):
        own = bare["impedance"][way]
        before, after = curves(bare, way), curves(answer, way)
        for k, frequency in enumerate(answer["frequencies"]):
            wanted = through(parts, frequency, cmath.rect(own["size"][k], math.radians(own["phase"][k])))
            got = after[k] / before[k]
            close(abs(got - wanted), 0, 2e-3 + 2e-3 * abs(wanted), f"way {way} through its filter at {frequency:.0f} Hz")
    for k, (low, high) in enumerate(zip(curves(answer, 0), curves(answer, 1))):
        close(answer["level"][k], 20 * math.log10(abs(low + high)), 0.02,
              f"the sum at {answer['frequencies'][k]:.0f} Hz")


def other_ways(folder):
    """Inverted, the two ways meet the other way round; the study keeps its
    own."""
    other = ways()
    other[1]["filters"].append({"kind": {"type": "inverted"}})
    _, (seen, box) = folder.run("other", [], opened="two-way.mitcad", queries=[{**CROSSOVER, "ways": other}, BOX])
    check(len(seen["ways"][1]["filters"]) == 2 and len(box["values"]["ways"][1]["filters"]) == 1,
          "ways looked at stay out of the study")
    for k, (low, high) in enumerate(zip(curves(seen, 0), curves(seen, 1))):
        close(seen["level"][k], 20 * math.log10(abs(low + high)), 0.02, "the sum of the inverted ways")


def sold(value, series):
    """Whether a value is one of a series."""
    digits = value / 10 ** (math.floor(math.log10(value) + 1e-9) - 1)
    return any(abs(digits - own) < 1e-6 * own for own in series)


def fit(folder):
    """A fit, its parts in the bill of materials and its curves in files."""
    steps = [
        {"cmd": "edit_simulation_study", "name": STUDY, "loudspeaker": folder.values},
        {"cmd": "fit_loudspeaker", "name": STUDY},
        {"cmd": "list_loudspeaker_parts", "name": STUDY},
        {"cmd": "save_loudspeaker_response", "name": STUDY, "path": folder.path("Two-way.frd")},
        {"cmd": "save_loudspeaker_response", "name": STUDY, "path": folder.path("Not written.frd"), "dry_run": True}]
    answers, (after, items, bom) = folder.run("fit", steps, opened="two-way.mitcad", save="fitted.mitcad", queries=[
        CROSSOVER, {"query": "purchased_items"}, {"query": "parts_list"}])
    outcome = answers[1]
    print("off the target: {before:.2f} dB before, {fitted:.2f} dB fitted, {sold:.2f} dB with sold parts".format(
        **outcome))
    check(outcome["fitted"] < 0.8 * outcome["before"], "the fit comes nearer to the target")
    check(outcome["sold"] < outcome["before"] and outcome["sold"] < outcome["fitted"] + 1.5,
          "also with the parts that are sold")
    for part in after["parts"]:
        check(sold(part["value"], E24 if part["kind"] == "resistor" else E12), f"a part that is not sold: {part}")
    close(after["target"]["largest_difference"], outcome["largest"], 0.5, "the largest difference told")

    listed = {item["designation"]: item["value"]["quantity"] for item in items["items"]}
    wanted = {part["name"]: part["quantity"] for part in answers[2]["parts"]}
    check(listed == wanted and sum(wanted.values()) == len(after["parts"]), f"purchased: {listed}, {wanted}")
    text = json.dumps(bom, ensure_ascii=False)
    check(all(name in text for name in wanted), f"the bill of materials has the parts: {sorted(wanted)}")

    files = [os.path.basename(path) for path in answers[3]["files"]]
    check(files == ["Two-way.frd", "Two-way-Low.frd", "Two-way-High.frd", "Two-way.zma"], f"the files: {files}")
    check(len(answers[4]["files"]) == 4 and not os.path.exists(folder.path("Not written.frd")),
          f"nothing is written to see the files: {answers[4]}")
    # Each line's three numbers: the frequency, the level and the phase.
    with open(folder.path("Two-way.frd"), encoding="utf-8") as f:
        lines = [[float(x) for x in line.split()] for line in f if line[:1].isdigit()]
    check(len(lines) == len(after["frequencies"]), f"{len(lines)} lines in the file")
    for line, frequency, level in zip(lines, after["frequencies"], after["level"]):
        near(line[0], frequency, 1e-3, "a frequency in the file")
        close(line[1], level, 0.01, f"the file's level at {frequency:.0f} Hz")


def main():
    args = arguments(__doc__)
    folder = Folder(args.cli, args.work)
    speaker = Speaker((200, 320, 250), 18, [
        Driver("Woofer", WOOFER, at=(0, -60)),
        Driver("Tweeter", TWEETER, at=(0, 90), flange=100, basket=60, depth=30, cone=30, flange_height=3, closed_back=True)])
    folder.run("two-way", speaker.steps + [speaker.study(ways=ways())], save="two-way.mitcad")
    _, (box,) = folder.run("read", [], opened="two-way.mitcad", queries=[BOX])
    check(box["found"], f"the two-way box: {box['problem']}")
    check([row["rear"] for row in box["drivers"]] == [{"chamber": 0}, "closed"], f"the sides: {box['drivers']}")
    # A crossover to fit: the tweeter the other way round, as the sum of two
    # filters of the second order wants it, and 4 dB too weak.
    folder.values = box["values"]
    folder.values["ways"][1]["filters"] += [
        {"kind": {"type": "level", "reduction": 8}}, {"kind": {"type": "inverted"}}]
    folder.values["fit"] = {"from": 300, "to": 12000}
    known_filters(folder)
    other_ways(folder)
    fit(folder)


if __name__ == "__main__":
    main()

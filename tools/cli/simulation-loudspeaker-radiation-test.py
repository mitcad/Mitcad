# SPDX-License-Identifier: MIT
"""The sound around a loudspeaker on the real kernel (mitcad#7998): a box of
124 x 174 x 124 mm from 100 to 5000 Hz, solved with the whole matrix and by
iteration, which must agree; stopped after its first frequency and continued,
which must give what one solve gives; and far under its size, where a box in
the open sounds 6 dB weaker than its driver in an endless wall and alike in
every direction.

With --long: the same box from 5 to 20 kHz with its time, and published boxes
and baffles beside what was measured of them (loudspeaker_measured.py).

  python3 simulation-loudspeaker-radiation-test.py --cli <mitcad-cli> --work <folder> [--long]
"""

import time

import loudspeaker_measured
from loudspeaker_design import (Driver, Folder, Speaker, arguments, check, close)

SMALL = {"re": 3.4, "le": 0, "fs": 110, "qms": 4, "qes": 0.6, "vas": 1.2, "sd": 34, "xmax": 3}


def small_box(folder, name, highest, method="direct", per_octave=3, lowest=100):
    driver = Driver("Fullrange", SMALL, at=(0, 15), flange=92, basket=70, depth=35, cone=66, flange_height=3)
    speaker = Speaker((100, 150, 100), 12, [driver])
    folder.run(name, speaker.steps + [speaker.study(radiation={
        "solve": True, "lowest": lowest, "highest": highest, "per_octave": per_octave, "angle_step": 30,
        "method": method})], save=f"{name}.mitcad")


def apart(one, other, what):
    """The largest difference of two solves over all frequencies and angles,
    dB."""
    a, b = one["outside"], other["outside"]
    check(a["frequencies"] == b["frequencies"], f"{what}: the same frequencies")
    pairs = list(zip(a["level"], b["level"]))
    for plane in ("horizontal", "vertical"):
        for row, wanted in zip(a[plane], b[plane]):
            pairs += zip(row, wanted)
    return max(abs(x - y) for x, y in pairs)


def short(folder):
    folder.forget("parts", "whole", "direct", "iterative")
    # The finest mesh of the outside costs the most by far: what does not need
    # 5 kHz goes to 2 kHz.
    small_box(folder, "small", 2000)
    _, (estimate,) = folder.run("estimate", [], opened="small.mitcad", queries=[
        {"query": "loudspeaker_estimate", "study": "Loudspeaker1", "gpu": False}])
    wanted = len(estimate["frequencies"])
    check(wanted >= 12 and estimate["seconds"] > 0 and estimate["elements"] > 100, f"the estimate: {estimate}")

    # Ended at its first frequency, then gone on with.
    part = folder.solve("small.mitcad", "Loudspeaker1", "--cpu", "--cache", "parts", "--stop-after", "0")
    solved = part["outside"]["solved"]
    check(part["stopped"] and not part["complete"] and 1 <= solved < wanted, f"stopped: {solved} of {wanted}")
    check(len(part["outside"]["frequencies"]) == solved, "what is solved is there")
    rest = folder.solve("small.mitcad", "Loudspeaker1", "--cpu", "--cache", "parts")
    check(rest["complete"] and rest["outside"]["solved"] == wanted, "the rest solved")
    again = folder.solve("small.mitcad", "Loudspeaker1", "--cpu", "--cache", "parts")
    check(again["from_cache"] and again["complete"], "nothing left to solve")
    whole = folder.solve("small.mitcad", "Loudspeaker1", "--cpu", "--cache", "whole")
    off = apart(rest, whole, "stopped and continued")
    check(off < 1e-6, f"stopped and continued beside one solve: {off} dB")

    small_box(folder, "direct", 5000)
    whole = folder.solve("direct.mitcad", "Loudspeaker1", "--cpu", "--cache", "direct")
    small_box(folder, "iterative", 5000, method="iterative")
    other = folder.solve("iterative.mitcad", "Loudspeaker1", "--cpu", "--cache", "iterative")
    off = apart(other, whole, "the two methods")
    print(f"the whole matrix and iteration: {off:.4f} dB apart at the most")
    check(off < 0.1, "the two methods agree")

    # 100 Hz: a wave of 3.4 m around a box of 0.17 m.
    outside = whole["outside"]
    close(outside["edges"][0]["level"][0], -6.02, 0.7, "the box at 100 Hz beside an endless wall")
    row = outside["horizontal"][0] + outside["vertical"][0]
    check(max(row) - min(row) < 1.0, f"100 Hz goes alike to every side: {row}")
    # And 5 kHz goes ahead: behind the box it is much weaker.
    angles = outside["angles"]
    ahead, behind = angles.index(0), angles.index(180)
    check(outside["horizontal"][-1][ahead] - outside["horizontal"][-1][behind] > 10, "5 kHz goes ahead")


def long(folder):
    # Solves of an earlier run in this folder would be taken as they are,
    # whatever the program does now, and tell the test runner of a quick test
    # on one core.
    folder.forget("high", *loudspeaker_measured.CACHES)
    small_box(folder, "high", 20000, method="auto", lowest=5000)
    started = time.monotonic()
    answer = folder.solve("high.mitcad", "Loudspeaker1", "--cache", "high", timeout=6 * 3600)
    check(answer["complete"], "20 kHz solved whole")
    print(f"to 20 kHz: {answer['outside']['solved']} frequencies in {time.monotonic() - started:.0f} s")
    loudspeaker_measured.compare(folder)


def main():
    args = arguments(__doc__)
    folder = Folder(args.cli, args.work)
    if args.long:
        long(folder)
    else:
        short(folder)


if __name__ == "__main__":
    main()

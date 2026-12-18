# SPDX-License-Identifier: MIT
"""A crossed knurl's build time against a modelled thread's (mitcad#4861, a
follow-up of mitcad#4614), with the real kernel.

One `mitcad-cli run --timings` builds, on two shafts 20 across and 30 long
(F1 and F2):

- the crossed knurl with raised points (RGE) of pitch 1.0 over the whole
  side of F1 (Knurl1, F3): pi 20 cos 30 = 54.41 rounds to 54 teeth,
  1.00767 mm apart across the grooves, 0.45345 deep;
- a modelled M20x2.5 6g thread over the whole side of F2 (Thread1, F4);
- the same knurl 15 long, 5 below the high end of a third shaft's side
  (F5; Knurl2, F6, mitcad#4994): a band that ends inside its face, built
  at once like the first, its grooves ending in walls.

Each knurl must take at most `MOST_SHARE` of the thread's time.

The knurl is built first, so that whatever the first heavy feature of a run
costs once falls on it, not on the thread. Each feature's time is its
add_feature step and the expectation of its status after it (whichever of
the two evaluates it); the volumes are checked after both. The knurl must
take at most `MOST_SHARE` of the thread's time: a share of times measured on
the same machine in the same run, so the check does not depend on the
machine's speed, with room for the noise of a loaded machine. When the
share is over it, the run is made once more and the shorter time of each
feature counts.

The knurled shaft's volume comes from the standard's geometry, not from the
build (tools/cli/tests/knurls.json and geometry/tests/test_knurl.cpp work
out the others the same way): developed onto the face, each groove is a
90-degree V with a sharp root 0.45 of the pitch deep, so each tooth keeps a
flat a tenth of the pitch wide on the face's own cylinder; the raised point
keeps what both sets of grooves leave (at each place the smaller of the two
sets' radii); the crossings lie along the axis where the knurl puts them
(furthest from both ends of the band, geometry/src/knurl.cpp
crossing_shift: 0.389071 mm); the band's ends are flat walls across the
axis. Integrated over the turn and the 30 mm (Simpson's rule, converged to
better than 0.001 mm3): 8895.8688 mm3.

MITCAD_TRACE_KNURL and MITCAD_BOOLEAN_TRACE are set for the run: the
knurl's phases (its surface built, the ring cut, the knurled body built,
the band alone) and the booleans' are printed, so that a slow knurl shows
where its time goes.

  python3 knurl-thread-time-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

# The most of the thread's time the knurl may take: no more than the
# thread's (mitcad#4861, mitcad#4950). The knurled body is built at once,
# its surface without sewing and its rims shared with the shaft's end
# faces, nothing glued or merged (docs/performance.md, "The knurled body
# built at once").
MOST_SHARE = 1.0
KNURL_VOLUME = 8895.8688  # mm3, see above
VOLUME_TOLERANCE = 0.01  # mm3

SHAFT = {"type": "cylinder", "plane": "xy", "diameter": 20, "height": 30, "operation": "new_body"}

STEPS = [
    {"comment": "mitcad#4861: two shafts 20 across and 30 long (F1, F2)."},
    {"cmd": "add_feature", "def": dict(SHAFT, center=[0, 0])},
    {"cmd": "add_feature", "def": dict(SHAFT, center=[50, 0])},
    {"comment": "The crossed knurl with raised points, pitch 1.0, over F1's side (Knurl1 F3)."},
    {"cmd": "add_feature", "def": {"type": "knurl", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
                                   "form": "crossed_raised", "pitch": 1}},
    {"expect": {"feature": "Knurl1", "status": "ok", "body": "F1.b0", "has_face": "F3:knurl(F1:side0)"}},
    {"comment": "A modelled M20x2.5 6g thread over F2's side (Thread1 F4)."},
    {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side0"}],
                                   "thread": {"designation": "M20x2.5", "class": "6g"}, "modeled": True}},
    {"expect": {"feature": "Thread1", "status": "ok"}},
    {"comment": "The knurled shaft's volume from the standard's geometry."},
    {"expect": {"body": "F1.b0", "volume": KNURL_VOLUME, "tolerance": VOLUME_TOLERANCE}},
    {"comment": "mitcad#4994: the same knurl on part of a third shaft (F5), 15 long, 5 below its high end "
                "(Knurl2 F6): the band ends inside the face, its grooves in walls."},
    {"cmd": "add_feature", "def": dict(SHAFT, center=[100, 0])},
    {"cmd": "add_feature", "def": {"type": "knurl", "faces": [{"body": "F5.b0", "face": "F5:side0"}],
                                   "form": "crossed_raised", "pitch": 1, "length": 15, "offset": 5}},
    {"expect": {"feature": "Knurl2", "status": "ok", "body": "F5.b0",
                "has_face": "F6:knurl_end_low(F5:side0)"}},
]

# The steps each feature's time is made of (indices into STEPS).
TIMED = {"knurl": (4, 5), "thread": (7, 8), "partial knurl": (13, 14)}
# The knurls each held to MOST_SHARE of the thread's time.
KNURLS = ("knurl", "partial knurl")

TIMING = re.compile(r"Timing steps\[(\d+)\] [^:]*: ([0-9.]+) ms")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def run(cli, script, attempt):
    """The features' times (ms) of one run of the script."""
    env = dict(os.environ, MITCAD_TRACE_KNURL="1", MITCAD_BOOLEAN_TRACE="1")
    done = subprocess.run([cli, "run", script, "--timings"], capture_output=True, text=True, encoding="utf-8",
                          errors="replace", env=env)
    if done.returncode != 0:
        fail(f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    steps = {}
    for line in done.stdout.splitlines():
        match = TIMING.fullmatch(line.strip())
        if match:
            steps[int(match.group(1))] = float(match.group(2))
    times = {}
    for name, indices in TIMED.items():
        missing = [i for i in indices if i not in steps]
        if missing:
            fail(f"no time for steps {missing} in the run's output:\n{done.stdout}")
        times[name] = sum(steps[i] for i in indices)
    # Each timed step, the knurl's phases and the booleans' (the ring's cut,
    # the thread's join), where the time went.
    for name, indices in TIMED.items():
        print(f"  run {attempt}: {name} steps " + ", ".join(f"[{i}] {steps[i]:.0f} ms" for i in indices))
    for line in done.stderr.splitlines():
        if line.startswith("knurl trace:") or line.startswith("boolean-trace:"):
            print(f"  run {attempt}: {line}")
    print(f"run {attempt}: crossed knurl {times['knurl']:.0f} ms, modelled M20 thread {times['thread']:.0f} ms, "
          f"share {times['knurl'] / times['thread']:.2f}; on part of the shaft {times['partial knurl']:.0f} ms, "
          f"share {times['partial knurl'] / times['thread']:.2f}")
    return times


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    script = os.path.join(work, "knurl-thread-time.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(STEPS, f, indent=1)

    best = run(options.cli, script, 1)
    if any(best[knurl] > MOST_SHARE * best["thread"] for knurl in KNURLS):
        # Once more: a loaded machine may have slowed either feature.
        again = run(options.cli, script, 2)
        best = {name: min(best[name], again[name]) for name in best}
    for knurl, what in zip(KNURLS, ("on a 20 x 30 mm shaft", "on 15 mm of a 20 x 30 mm shaft")):
        share = best[knurl] / best["thread"]
        if share > MOST_SHARE:
            fail(f"the crossed knurl {what} took {best[knurl]:.0f} ms, {share:.2f} of the modelled M20 thread's "
                 f"{best['thread']:.0f} ms (at most {MOST_SHARE:.2f} allowed)")
    print(f"ok   the crossed knurl of pitch 1.0 on a 20 x 30 mm shaft took {best['knurl']:.0f} ms, "
          f"{best['knurl'] / best['thread']:.2f} of a modelled M20 thread's {best['thread']:.0f} ms on the same "
          f"length, on 15 mm of it {best['partial knurl']:.0f} ms ({best['partial knurl'] / best['thread']:.2f}); "
          f"its volume is the standard's {KNURL_VOLUME} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())

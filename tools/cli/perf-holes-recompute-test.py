# SPDX-License-Identifier: MIT
"""The perforated plate opened and recomputed within its time (mitcad#72,
mitcad#7559; ctests/perf-holes-recompute.cmake says where the limits come
from).

`mitcad-cli info --timings` opens the design with MITCAD_LOG_TIMING, which
gives the wall time and the processor time of each stage of the opening
("Timing run <stage>: <ms> ms, processor <ms> ms"). The test fails when the
stages together are over the wall limit and over the processor limit as
well: over the wall limit alone they waited for a processor while other
work kept the machine busy. Without a processor clock the wall limit
decides. The report and the stages are printed first, so that a failure
shows which feature took the time.
"""

import argparse
import os
import re
import subprocess
import sys

import test_time_scale

# s: an opening that hangs, a little under the ctest's timeout of 100 s, so
# that the stages it ended are still printed.
TIMEOUT = test_time_scale.limit(90)
STAGE = re.compile(r"^Timing run (.+): ([0-9.]+) ms, processor (?:none|([0-9.]+) ms)$", re.MULTILINE)
LAST = re.compile(r"F11 Extrude5 \(extrude\): ok")
RECOMPUTED = re.compile(r"^Recompute: 11 features in [0-9.]+ ms$", re.MULTILINE)


def text(output):
    """A stopped run's output, which is bytes or None."""
    return output.decode("utf-8", "replace") if isinstance(output, bytes) else output or ""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--design", required=True)
    parser.add_argument("--wall-limit", type=float, required=True, help="seconds")
    parser.add_argument("--processor-limit", type=float, required=True, help="seconds")
    args = parser.parse_args()

    try:
        done = subprocess.run([args.cli, "info", args.design, "--timings"], capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=TIMEOUT,
                              env=dict(os.environ, MITCAD_LOG_TIMING="1"))
    except subprocess.TimeoutExpired as stopped:
        print(text(stopped.stdout), text(stopped.stderr), sep="\n", flush=True)
        sys.exit(f"FAIL: the opening had not ended after {TIMEOUT} s")
    print(done.stdout, done.stderr, sep="\n", flush=True)
    if done.returncode != 0:
        sys.exit(f"FAIL: mitcad-cli ended with {done.returncode}")
    if not LAST.search(done.stdout) or not RECOMPUTED.search(done.stdout):
        sys.exit("FAIL: the report does not show all 11 features recomputed and the last one built")

    stages = STAGE.findall(done.stderr)
    if "recompute" not in [name for name, _, _ in stages]:
        sys.exit("FAIL: no line of the recompute's time")
    wall = sum(float(ms) for _, ms, _ in stages) / 1000
    clocked = all(used for _, _, used in stages)
    processor = sum(float(used) for _, _, used in stages) / 1000 if clocked else None
    print(f"Opened in {wall:.2f} s, processor time "
          + ("not known" if processor is None else f"{processor:.2f} s"), flush=True)

    if test_time_scale.within(wall, args.wall_limit, "the opening"):
        return
    if processor is None:
        sys.exit("FAIL: the opening is too slow")
    if not test_time_scale.within(processor, args.processor_limit, "the opening's processor time"):
        sys.exit("FAIL: the opening is too slow, by its processor time too")
    print("Its processor time is within its limit: the rest was waiting on a busy machine")


if __name__ == "__main__":
    main()

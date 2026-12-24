# SPDX-License-Identifier: MIT
"""Fillet and Chamfer on both side faces of a spur gear (mitcad#5380): the
script tests/gear-side-faces/fillet_gear_side_faces_reported.json run by
mitcad-cli, watched for a stall (hang_watch.py).

The script ends within RUN_LIMIT seconds (times MITCAD_TEST_TIME_SCALE),
well within the ctest's timeout, and passes its expectations; where it does
not end in time, the test fails at once with a stack sample of the stalled
build, the dressup's tries and trace. A reported design with this gear and
rounding stalled its open in the fillet.

  python3 fillet-gear-side-faces-test.py --cli <mitcad-cli> --script <the script>
"""

import argparse
import sys

import test_time_scale
from hang_watch import watched_run

RUN_LIMIT = 120  # seconds, times MITCAD_TEST_TIME_SCALE


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--script", required=True)
    options = parser.parse_args()
    done = watched_run("gear side faces", [options.cli, "run", options.script], test_time_scale.limit(RUN_LIMIT))
    if done.returncode != 0:
        print(f"FAIL: the script failed ({done.returncode}):\n{done.stdout[-4000:]}{done.stderr[-4000:]}")
        return 1
    print("ok   Fillet and Chamfer on both side faces of the gear")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""Fillet or Chamfer on both side faces of a spur gear (mitcad#5380): one of
the scripts tests/gear-side-faces/*_gear_side_faces_reported.json run by
mitcad-cli, watched for a stall (hang_watch.py).

The script ends within RUN_LIMIT seconds (times MITCAD_TEST_TIME_SCALE),
well within the ctest's timeout, and passes its expectations; where it does
not end in time, the test fails at once with a stack sample of the stalled
build, the dressup's tries and trace. A reported design with this gear and
rounding stalled its open in the fillet.

  python3 fillet-gear-side-faces-test.py --cli <mitcad-cli> --script <the script>
"""

import argparse
import os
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
    print(f"ok   {os.path.basename(options.script)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
"""How long a failed fillet's edges are tried one at a time (mitcad#7909),
through `mitcad-cli mcp` with a kernel that is slow to answer
(MITCAD_TEST_KERNEL_HANG: every fillet first waits so long).

1. The kernel gives the fillet up at its time limit (MITCAD_KERNEL_TIME_LIMIT
   of 1 s): no edge is tried, and the error is the limit's alone.
2. A fillet of three edges, one with a radius larger than the box, fails
   after 2 s, and each edge alone takes 2 s more: the tries end once the
   request has taken 5 s, and the answer says nothing of them.

In both the box stays as it was and the next request is answered. Tries that
are all made in time are cli.mcp_selections'.

  python3 mcp-fillet-alone-time-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os

import test_time_scale
from wing_mcp import Design, Session, check

SCALE = test_time_scale.limit(1)


def failed_fillet(cli, work, hang, limit):
    """The failed fillet's entry, tried with these times of the kernel."""
    os.environ["MITCAD_TEST_KERNEL_HANG"] = str(hang)
    if limit is not None:
        os.environ["MITCAD_KERNEL_TIME_LIMIT"] = str(limit)
    else:
        os.environ.pop("MITCAD_KERNEL_TIME_LIMIT", None)
    session = Session(cli, work, "mcp-fillet-alone-time-test")
    design = Design(session)
    design.command({"cmd": "add_feature", "def": {
        "type": "box", "plane": "xy", "corner": [0, 0], "length": 60, "width": 40, "height": 20,
        "operation": "new_body"}})
    before = design.query({"query": "bodies", "properties": True})
    error, content = design.attempt({"cmd": "add_feature", "def": {
        "type": "fillet", "body": "F1.b0", "sets": [
            {"edges": ["E{F1:side1|F1:side2}", "E{F1:side2|F1:side3}"], "size": {"type": "constant", "radius": 2}},
            {"edges": ["E{F1:side0|F1:top}"], "size": {"type": "constant", "radius": 100}}]}})
    check(error and content["applied"] is True, f"the fillet did not fail: {content}")
    after = design.query({"query": "bodies", "properties": True})
    check(after == before, f"the box after the failed fillet: {after}")
    session.close()
    [entry] = content["failed_features"]
    check("alone" not in entry, f"edges tried one at a time: {entry}")
    check("one at a time" not in content["error"] + entry["error"], f"the error tells of tries: {content['error']}")
    return entry["error"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    error = failed_fillet(options.cli, os.path.join(options.work, "limit"), 3, 1)
    check("the geometry kernel did not finish within 1 s" in error, f"the error at the time limit: {error}")
    error = failed_fillet(options.cli, os.path.join(options.work, "slow"), 2 * SCALE, None)
    check("did not finish" not in error, f"the slow fillet's own error: {error}")
    print("ok: a failed fillet's edges are not tried past the time limit or 5 s")


if __name__ == "__main__":
    main()

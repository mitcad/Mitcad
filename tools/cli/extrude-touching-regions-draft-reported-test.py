# SPDX-License-Identifier: MIT
"""A Draft of a body extruded up to a ball from two touching regions
(mitcad#7819, MitCad Cloud report #2703; never committed).

The design lies in `cloud-2703/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's. Body2 (Extrude1) is extruded from the two areas its sketch's
outline and offset bound, Body4 (Extrude2) from one area of the same outline
180 mm beside it, each up to a ball of its own. Draft1 drafts Body4's front
and slanted sides 15 degrees about the XY plane; the same Draft of Body2
failed ("the face's edges would no longer meet the faces round it").

One mitcad-cli run on the design adds that Draft: it builds, and Body2 is
one valid solid as Body4 is, of the same volume and area, with as many faces
and edges.

Skipped when the folder or the design is not there.

  python3 extrude-touching-regions-draft-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, run

FOLDER = "cloud-2703"
DESIGN = "f4375cda"  # the design in the report's archive
ARCHIVE = "4ea06676"  # the report's archive
SKIP = "extrude touching regions draft reported: skipped"

TWO_REGIONS = "F3.b0"  # Body2
ONE_REGION = "F6.b0"  # Body4, drafted by Draft1
SIDES = ["F3:side(c7[c1,c16])", "F3:side(c16[c11,c7])", "F3:side(c11[c16,c1])"]
DRAFT = "F7819"


def items(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0

    step = {"cmd": "add_feature", "uid": DRAFT, "def": {
        "type": "draft", "body": TWO_REGIONS, "faces": SIDES, "plane": "xy", "angle": math.radians(15.0),
        "tangent_chain": True}}
    bodies = [TWO_REGIONS, ONE_REGION]
    queries = [{"query": "feature", "uid": DRAFT},
               {"query": "check_geometry", "bodies": bodies, "intersections": False},
               {"query": "bodies", "properties": True}]
    for body in bodies:
        queries += [{"query": "faces", "body": body}, {"query": "edges", "body": body}]
    _, answers = run(options.cli, work, "drafted", design, [step], query=queries)
    check(answers[0].get("status") == "ok", f"the Draft of the body of two regions did not build: {answers[0]}")
    checked = answers[1].get("bodies", [])
    check(len(checked) == 2 and all(b.get("valid") is True for b in checked),
          f"the drafted bodies are not valid: {checked} {str(answers[1].get('findings'))[:600]}")

    found = {b.get("uid"): b for b in items(answers[2], "bodies")}
    check(all(found.get(b, {}).get("kind") == "solid" for b in bodies), f"not two solids: {str(answers[2])[:600]}")
    two, one = (found[b] for b in bodies)
    for what in ("volume", "area"):
        check(math.isclose(two[what], one[what], rel_tol=1.0e-6),
              f"the body of two regions has {what} {two[what]}, the body of one {one[what]}")
    names = [[item.get("name") for item in items(answers[k], key)]
             for k, key in ((3, "faces"), (4, "edges"), (5, "faces"), (6, "edges"))]
    check(names[0] and names[1] and len(names[0]) == len(names[2]) and len(names[1]) == len(names[3]),
          f"the body of two regions has the faces {names[0]} and the edges {names[1]}, "
          f"the body of one {names[2]} and {names[3]}")
    print(f"ok   both bodies drafted alike: {two['volume']:.4f} mm3, {len(names[0])} faces, {len(names[1])} edges")
    return 0


if __name__ == "__main__":
    sys.exit(main())

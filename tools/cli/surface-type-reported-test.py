# SPDX-License-Identifier: MIT
"""Surface Type Analysis of a pipe along a line, a Blend Curve and a line,
on the reported design of MitCad Cloud report #2304 (mitcad#5960; never
committed).

The design is the reporter's in `cloud-2304/` under MITCAD_MITCAD_REPORTED,
found by its content id, copied into the work folder. Its last feature,
Pipe1, sweeps a circle along CompositeCurve1: a straight line, BlendCurve1
and another straight line. The report: Measure titled the pipe's faces
without their kind, so the straight parts could not be told from the bend.

The check, by mitcad-cli run on the design with the real kernel: the
`surface_type_analysis` query on Pipe1's body classes the two faces along
the straight lines as cylindrical (also when stored as splines), the face
along the blend as a spline and the two end caps as planar, and the sums
add up.

Skipped when the folder or the design is not there.

  python3 surface-type-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "cloud-2304"
DESIGN = "d59a1a59"
SKIP = "surface type reported: skipped"


def classes(result):
    """{class: (faces, spline faces, area)} of a result."""
    return {c["class"]: (c["faces"], c["spline_faces"], c["area"]) for c in result.get("classes", [])}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)

    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    stored = load(design)
    pipe = feature(stored, "Pipe1")
    check(pipe.get("type") == "pipe", f"Pipe1 is a {pipe.get('type')}, not a pipe")

    query = {"query": "surface_type_analysis", "bodies": ["F8.b0"], "triangles": False}
    answer = run(args.cli, work, "pipe", design, [], query=query)[1]
    check(isinstance(answer, dict) and "error" not in answer, f"the query failed: {answer}")
    bodies = answer.get("bodies", [])
    check(len(bodies) == 1, f"{len(bodies)} bodies in the answer, not 1: {answer}")
    body = bodies[0]
    check("error" not in body, f"the pipe's body: {body.get('error')}")
    got = classes(body)
    print(f"pipe: {body.get('faces')} faces: {got}")

    check(body.get("faces") == 5, f"the pipe has {body.get('faces')} faces, not 5: {got}")
    check(got["cylindrical"][0] == 2,
          f"{got['cylindrical'][0]} cylindrical faces, not the 2 along the straight lines: {got}")
    check(got["spline"][0] == 1, f"{got['spline'][0]} spline faces, not the 1 along the blend: {got}")
    check(got["planar"][0] == 2, f"{got['planar'][0]} planar faces, not the 2 end caps: {got}")
    for name in ("conical", "spherical", "toroidal", "other"):
        check(got[name][0] == 0, f"{got[name][0]} {name} faces on the pipe: {got}")
    check(sum(c[0] for c in got.values()) == body["faces"], f"the classes do not add up: {got}")
    area = sum(c[2] for c in got.values())
    check(abs(area - body["area"]) <= 1e-6 * max(1.0, body["area"]),
          f"the classes' area {area} is not the body's {body['area']}")
    check(answer.get("faces") == body["faces"], f"the total {answer.get('faces')} is not the body's")
    print("surface type reported: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

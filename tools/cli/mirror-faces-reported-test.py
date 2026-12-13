# SPDX-License-Identifier: MIT
"""Mirror of faces and of features (mitcad#4409) on the reporter's design of
MitCad Cloud report #1702 (never committed), with the real kernel.

The design lies in `cloud-1702/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id cdb7d211, SHA-256 cdb7d211700a0177...), the
design in it by its own content id (93a32008, SHA-256 93a32008e8157de4...),
copied into the work folder. Its features end with Loft1 (F13: a small
triangle lofted to a point along an edge of Body3, F6.b0), Mirror1 (F15:
Loft1's body mirrored), Combine1 (F16: both cut from Body3, a cut along the
edge that tapers to a point at both of its ends) and Plane1 (F17, a plane
through two edges of Body3).

The checks, each by mitcad-cli run on the design, as the reporter's Mirror
panel was set (Type Faces, the faces the cut left on Body3), across Plane1
and across the origin YZ plane, with Compute Option Adjust and Identical:

- Type Faces: the mirror builds (status ok, mitcad#4476: the cut's opening
  runs over Body3's flat face and its swept face, tangent where the cut
  ends, and is closed by the two faces as Body3 had them, meeting along
  their edge). Across Plane1 Body3 then has less volume: the cut again on
  the other side. The cut is symmetric about the YZ plane, so across it the
  mirror lands on the cut itself: it builds with the warning that the body
  does not change, and Body3 keeps its volume.
- Type Features of Loft1: the mirror builds (status ok) and makes one more
  body.

Skipped when the folder or the design is not there.

  python3 mirror-faces-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1702"
ARCHIVE = "cdb7d211"  # the report's archive
DESIGN = "93a32008"  # the design in it
SKIP = "mirror faces reported: skipped"

BODY = "F6.b0"  # Body3
CUTS = ("F13:", "F15:")  # Loft1's faces and Mirror1's on Body3
LOFT = "F13"
NEW = "F18"  # the mirror added after the design's features
PLANES = {
    "Plane1": {"type": "construction", "feature": "F17"},
    "the YZ plane": {"type": "origin", "plane": "yz"},
}
COMPUTES = ("adjust", "identical")
ADVICE = "Pattern Type Faces copies the faces of a pocket or a boss"
ON_ITSELF = "every copy of the faces lands where the faces are, so the body does not change"
KERNEL_TERMS = "the openings of the faces must lie"


def bodies(cli, work, case, design, steps):
    """uid -> volume of every body after `steps`."""
    _, answer = run(cli, work, case, design, steps, query={"query": "bodies", "volumes": True})
    check(isinstance(answer, list), f"{case}: the bodies query answered {str(answer)[:400]}")
    return {b["uid"]: b.get("volume") for b in answer}


def status(cli, work, case, design, steps):
    """The new mirror's status, error and warnings after `steps`."""
    _, answer = run(cli, work, case, design, steps, query={"query": "feature", "uid": NEW})
    check(isinstance(answer, dict), f"{case}: the feature query answered {str(answer)[:400]}")
    return answer.get("status"), answer.get("error") or "", answer.get("warnings") or []


def cut_faces(cli, work, design):
    """The names of Body3's faces that the cut left, one name per face."""
    _, faces = run(cli, work, "faces", design, [], query={"query": "faces", "body": BODY})
    check(isinstance(faces, list), f"the faces query answered {str(faces)[:400]}")
    found = []
    for face in faces:
        names = [n for n in face.get("names", []) if n.startswith(CUTS)]
        if names:
            found.append(names[0])
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    kinds = {f.get("uid"): f.get("type") for f in stored.get("features", [])}
    check(kinds.get("F13") == "loft" and kinds.get("F15") == "mirror" and kinds.get("F16") == "combine"
          and kinds.get("F17") == "construction_plane", f"the design's features are {kinds}")
    check(NEW not in kinds, f"the design already has a feature {NEW}")

    before = bodies(options.cli, work, "before", design, [])
    check(BODY in before, f"the design has no body {BODY}: {sorted(before)}")
    faces = cut_faces(options.cli, work, design)
    check(len(faces) >= 2, f"Body3 has {len(faces)} faces of the cut: {faces}")
    print(f"Body3: {before[BODY]:.3f} mm3, {len(faces)} faces of the cut")

    for plane_name, plane in PLANES.items():
        for compute in COMPUTES:
            case = f"faces across {plane_name}, {compute}"
            tag = f"faces-{plane['type']}-{compute}"
            steps = [{"cmd": "add_feature", "def": {
                "type": "mirror", "objects": {"type": "faces", "body": BODY, "faces": faces},
                "plane": plane, "compute": compute}}]
            state, error, warnings = status(options.cli, work, tag, design, steps)
            check(KERNEL_TERMS not in error, f"{case}: refused in the kernel's terms: {error}")
            check(ADVICE not in error, f"{case}: refused: {error}")
            after = bodies(options.cli, work, tag + "-bodies", design, steps)
            check(BODY in after, f"{case}: Body3 is gone: {sorted(after)}")
            if plane_name == "Plane1":
                check(state == "ok", f"{case}: status {state}: {error} {warnings}")
                check(after[BODY] < before[BODY] - 1e-3,
                      f"{case}: built, but Body3 has {after[BODY]} mm3, before {before[BODY]}")
            else:
                # The copy lands on the cut itself: built, with the warning
                # that says the body does not change (mitcad#4476).
                check(state in ("ok", "warning"), f"{case}: status {state}: {error}")
                check(state == "ok" or ON_ITSELF in warnings, f"{case}: warnings {warnings}")
                check(abs(after[BODY] - before[BODY]) <= 1e-6 * max(1.0, before[BODY]),
                      f"{case}: built, but Body3 changed from {before[BODY]} to {after[BODY]} mm3")
            print(f"ok   {case}: builds ({state}), Body3 {after[BODY]:.3f} mm3 (before {before[BODY]:.3f})")

    for plane_name, plane in PLANES.items():
        for compute in COMPUTES:
            case = f"Loft1 across {plane_name}, {compute}"
            tag = f"features-{plane['type']}-{compute}"
            steps = [{"cmd": "add_feature", "def": {
                "type": "mirror", "objects": {"type": "features", "features": [LOFT]},
                "plane": plane, "compute": compute}}]
            state, error, _ = status(options.cli, work, tag, design, steps)
            check(state == "ok", f"{case}: status {state}: {error}")
            after = bodies(options.cli, work, tag + "-bodies", design, steps)
            check(len(after) == len(before) + 1, f"{case}: {len(after)} bodies, before {len(before)}")
            print(f"ok   {case}: builds one more body")
    return 0


if __name__ == "__main__":
    sys.exit(main())

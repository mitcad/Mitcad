# SPDX-License-Identifier: MIT
"""The Shell's warnings on the reporter's glass (mitcad#6130, MitCad Cloud
report #2353: the panel showed one in English and one half in Japanese; the
design is never committed), with the real kernel.

The design lies in `cloud-2353/` under MITCAD_MITCAD_REPORTED, found by its
content id or its archive's. Its one body, F2.b0, is a solid of revolution
102 high, the glass, with a strip 0.23 high under its rim and roundings of
1.5 and 2 at its foot.

The reporter's panel is previewed as it was set: the top removed, 2 mm
inside, Sharp, Tangent Chain on. The preview must build and warn with the
reporter's two lines, word for word and no others: these are the lines
app/tests/model_messages.cpp shows wholly in Japanese, and the JSON API's
English is unchanged.

Skipped when the folder or the design is not there.

  python3 shell-glass-notes-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os

from reported_designs import check, find_design, run

FOLDER = "cloud-2353"
# The design's own content id and its archive's.
DESIGN_IDS = ("a4d8f9e3", "bcf67b3f")
SKIP = "shell glass notes reported: skipped"

BODY = "F2.b0"
TOP = 102.0
NOTES = [
    "the inside of the wall runs past a face, which is too small or too tightly curved for it to follow",
    "a rounding over 2 faces closes up at this wall thickness, which is not less than its radius; "
    "the inside of the wall meets in an edge there",
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=DESIGN_IDS)
    if design is None:
        return

    _, answer = run(options.cli, work, "opened", design, [],
                    query={"query": "faces", "body": BODY, "normal": [0, 0, 1], "geometry": True})
    faces = answer.get("faces") if isinstance(answer, dict) else answer
    check(isinstance(faces, list), f"the faces query answered {str(answer)[:400]}")
    tops = [f for f in faces if abs((f.get("origin") or [0.0, 0.0, 0.0])[2] - TOP) < 1e-3]
    check(len(tops) == 1 and tops[0].get("names"), f"not one named top face at z = {TOP}: {json.dumps(faces)[:600]}")

    shell = {"type": "shell", "body": BODY, "faces": [tops[0]["names"][0]], "inside": 2.0,
             "tangent_chain": True, "rounded": False}
    preview, _ = run(options.cli, work, "preview", design, [], preview={"cmd": "add_feature", "def": shell})
    check(isinstance(preview, dict) and preview.get("status") == "ok",
          f"the preview did not build: {json.dumps(preview)[:800]}")
    warnings = preview.get("warnings") or []
    print("\n".join(f"   warns: {w}" for w in warnings))
    check(sorted(warnings) == sorted(NOTES), f"the warnings are not the reporter's two lines: {warnings}")
    print("ok   the reporter's Shell warns with the two lines the interface translates whole")


if __name__ == "__main__":
    main()

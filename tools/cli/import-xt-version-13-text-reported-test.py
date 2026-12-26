# SPDX-License-Identifier: MIT
"""The XT import of a text-form file of the version-13 schema, on the
reported file of MitCad Cloud report #2452 (mitcad#6693; never committed).

The file lies in `cloud-2452/` under MITCAD_MITCAD_REPORTED, found by its
content id and copied into the work folder. A version 23 modeller wrote it
with the version-13 schema, which the file does not embed: its header has no
user field size, the first node follows the schema's name. The import took
that node's type for the size, read no nodes and said that the file holds no
bodies.

The check, by `mitcad-cli import-xt`: every node is read, the assembly comes
in as one component with one occurrence, its body as one valid solid of 305
faces with nothing left unread, and the document holds that body.

Skipped when the folder or the file is not there.

  python3 import-xt-version-13-text-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

from reported_designs import check, content_id

FOLDER = "cloud-2452"
FILE = "04f8fbfc"
SKIP = "import xt version 13 text reported: skipped"


def find_file():
    """The reported file's bytes, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        if name.lower().endswith(".x_t"):
            with open(os.path.join(folder, name), "rb") as f:
                data = f.read()
            if content_id(data) == FILE:
                return data
    print(f"{SKIP} (no file {FILE} in {folder})")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)

    data = find_file()
    if data is None:
        return 0
    os.makedirs(work, exist_ok=True)
    path = os.path.join(work, "reported.x_t")
    with open(path, "wb") as f:
        f.write(data)

    ran = subprocess.run([args.cli, "import-xt", path, "--json", "--check"],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         encoding="utf-8", errors="replace")
    try:
        report = json.loads(ran.stdout)["import"]
    except (ValueError, KeyError):
        check(False, f"no report (exit {ran.returncode}): {ran.stdout[-2000:]}\n{ran.stderr[-2000:]}")
    bodies = report["bodies"]
    print(f"{report['nodes']} nodes, {len(report['components'])} components, "
          f"{len(report['occurrences'])} occurrences, bodies: "
          f"{[(b['kind'], b.get('faces'), b.get('valid')) for b in bodies]}, "
          f"{report['seconds']:.1f} s")
    for line in report["warnings"]:
        print(f"warning: {line}")
    for c in report["checks"]:
        print(f"check {c['name']}: {c['found']} of {c['expected']}")

    check(report["form"] == "text", f"read as {report['form']}, not as the text form")
    check(report["schema"] == "SCH_1300000_13006", f"the schema is {report['schema']}")
    check(report["modeller_version"] == 2300156, f"the version is {report['modeller_version']}")
    check(report["nodes"] == 12426, f"{report['nodes']} nodes read, not 12426")
    check(report["assembly"] is True, "the file's root is not read as an assembly")
    check([(c["kind"], c["occurrences"]) for c in report["components"]] == [("part", 1)],
          f"not one part placed once: {report['components']}")
    check(len(report["occurrences"]) == 1, f"{len(report['occurrences'])} occurrences, not 1")
    check(len(bodies) == 1, f"{len(bodies)} bodies, not 1")
    body = bodies[0]
    check(body["built"] is True and body["kind"] == "solid", f"the body is no built solid: {body}")
    check(body["faces"] == 305, f"the solid has {body['faces']} faces, not 305")
    check(not body.get("issues"), f"the body's reader left something out: {body.get('issues')}")
    check(report["pass"] is True and ran.returncode == 0,
          f"the import's checks do not pass (exit {ran.returncode})")
    print("import xt version 13 text reported: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

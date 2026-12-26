# SPDX-License-Identifier: MIT
"""A MitCad Cloud working copy after its window closed during an upload
(mitcad#6484): is it whole?

  cloud-close-upload-check.py whole|ended <cloud.json> <state.json>

cloud.json is the working copy's state (.mitcad/local/cloud.json),
state.json the stand-in's /fake/state answer. In both cases every design
the state knows is on the disk, and each that does not wait for an upload
is the version the state names.

whole: nothing waits, each design is the service's newest version, and one
of them got exactly one version more (two in all).
ended: MitCad ended before the answer came. The design saved last still
waits, as one save that asks nothing, and its file is the user's own: when
the service has stored it already, that very content.

Exit status 0 when it is so; what was found is printed.
"""
import hashlib
import json
import os
import sys


def main(mode, copy_state, service_state):
    with open(copy_state, encoding="utf-8") as text:
        copy = json.load(text)
    with open(service_state, encoding="utf-8") as text:
        service = {f["name"]: f for f in json.load(text)["files"] if "/Gearbox/" in f["path"]}
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(copy_state))))
    waiting = {w["path"]: w for w in copy["queue"]}
    problems = []
    designs = []
    for path, known in sorted(copy["files"].items()):
        if not path.endswith(".mitcad"):
            continue
        with open(os.path.join(root, path), "rb") as file:
            sha = hashlib.sha256(file.read()).hexdigest()
        there = service.get(path, {})
        print(path, "version", known["number"], "of", there.get("versions"), "waits" if path in waiting else "")
        designs.append(there.get("versions"))
        if path not in waiting and sha != known["content_sha256"]:
            problems.append(f"{path} is not the version its state names")
        if mode == "whole" and sha != there.get("sha256"):
            problems.append(f"{path} is not the service's newest version")
        if mode == "ended" and path in waiting and there.get("versions", 0) > known["number"]:
            if sha != there.get("sha256"):
                problems.append(f"{path} is neither the save nor the version stored")
    if mode == "whole":
        if waiting:
            problems.append(f"still waiting: {sorted(waiting)}")
        if sorted(designs) != [1, 2]:
            problems.append(f"the designs have {sorted(designs)} versions, not one and two")
    else:
        saved = [w for path, w in waiting.items() if path.endswith(".mitcad")]
        if [(w["state"], w["saves"]) for w in saved] != [("waiting", 1)]:
            problems.append(f"not one save waits: {saved}")
    print("\n".join(problems))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:4]))

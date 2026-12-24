# SPDX-License-Identifier: MIT
"""The stand-in's side of tools/ui-agent-content-cloud-test.sh (mitcad#6100).

  links STATE              the links of the steps, as shell exports, from the
                           stand-in's state (POST /fake/state)
  files STATE STORE DATA   the approvals' file STORE disables exactly the
                           designs opened without their instructions; every
                           file of the projects opened is on this computer
                           (under DATA) byte for byte as the stand-in has
                           it, and none was uploaded
"""
import hashlib
import json
from pathlib import Path
import sys

LINKS = (("MITCAD_LINK_PLAIN", "Gearbox", "housing.mitcad"), ("MITCAD_LINK_OWN", "Own plates", "plate.mitcad"),
         ("MITCAD_LINK_BRACKET", "Machine guards", "bracket.mitcad"),
         ("MITCAD_LINK_COVER", "Machine guards", "cover.mitcad"))
# The projects of the scenario with their files, the markers counted.
PROJECTS = {"Machine guards": 3, "Welding jigs": 3, "Own plates": 2}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def links(state):
    for variable, project, name in LINKS:
        at = next(i for path, i in state["project_ids"].items() if path.endswith("/" + project))
        of = next(f["id"] for f in state["files"] if f["path"].endswith("/" + project + "/" + name))
        print("export %s='mitcad://cloud/open?project=%s&file=%s'" % (variable, at, of))


def files(state, store, data):
    # The cover's instructions were enabled again; the bracket's, open while
    # the cover opened without them, were never disabled.
    disabled = {source.rsplit("/", 1)[-1]: sorted(scopes) for source, scopes in store["disabled"].items()}
    wanted = {name: ["design", "project"] for name in ("arm.mitcad", "base.mitcad")}
    if disabled != wanted or not all(source.startswith("design:") for source in store["disabled"]):
        sys.exit("disabled: %r, expected %r" % (store["disabled"], wanted))
    approved = sorted(approval["source"].split(":", 1)[0] for approval in store["approvals"])
    if approved != ["design", "project"]:
        sys.exit("approved: %r" % (store["approvals"],))
    print("ok   exactly the designs opened without their instructions are disabled")

    here = {hashlib.sha256(path.read_bytes()).hexdigest() for path in Path(data).rglob("*")
            if path.is_file() and (path.suffix == ".mitcad" or path.name == "project.json")}
    for project, count in PROJECTS.items():
        kept = [f for f in state["files"] if "/" + project + "/" in f["path"]]
        if len(kept) != count:
            sys.exit("the stand-in has %d files of %s, not %d" % (len(kept), project, count))
        for file in kept:
            if file["versions"] != 1:
                sys.exit(file["path"] + " was uploaded")
            if file["sha256"] not in here:
                sys.exit(file["path"] + " is not on this computer as the service has it")
    print("ok   the files are the service's, and nothing was uploaded")


if __name__ == "__main__":
    if sys.argv[1] == "links":
        links(read(sys.argv[2]))
    else:
        files(read(sys.argv[2]), read(sys.argv[3]), sys.argv[4])

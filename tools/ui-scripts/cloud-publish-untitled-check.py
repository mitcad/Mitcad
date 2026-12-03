# SPDX-License-Identifier: MIT
"""Publish Design to MitCad Cloud of an untitled design (owner 26.11.2026):
what the stand-in received.

Reads the stand-in's /fake/state answer (a file given as the first
argument) and checks that it holds one project named Hook whose only
design is Hook.mitcad; with the stand-in's /fake/community answer (the
second argument) that the project has one publication titled Hook with a
picture and a 3D view. Used by the Linux and macOS wrappers of
cloud-publish-untitled.mitcad-ui; the Windows wrapper checks the same in
PowerShell. Exit status 0 when it does; what was found is printed.
"""
import json
import sys


def main(path, community):
    with open(path, encoding="utf-8") as answer:
        state = json.load(answer)
    projects = [p for p in state.get("projects", []) if p.split("/")[-1] == "Hook"]
    files = sorted(
        f["path"] for f in state.get("files", []) if "/Hook/" in f["path"] and "/.mitcad/" not in f["path"]
    )
    print("\n".join(projects + files))
    ok = len(projects) == 1 and len(files) == 1 and files[0].endswith("/Hook/Hook.mitcad")
    with open(community, encoding="utf-8") as answer:
        gallery = json.load(answer)
    published = [p for p in gallery.get("publications", []) if p.get("project", "").split("/")[-1] == "Hook"]
    print(json.dumps(published))
    ok = ok and len(published) == 1
    if ok:
        made = published[0]
        ok = made.get("title") == "Hook" and made.get("pictures", 0) >= 1 and made.get("viewer") is True
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))

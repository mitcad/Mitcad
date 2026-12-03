# SPDX-License-Identifier: MIT
"""Publish Design to MitCad Cloud (mitcad#2470, mitcad#2480, mitcad#2487):
what the stand-in received.

Reads the stand-in's /fake/state answer (a file given as the first
argument) and checks that it holds one project named Bench whose only
design is Bench.mitcad (its .mitcad/ marker beside it), keeping the tags
typed on the Start page's add card (outdoor, slatted-seat), and nothing of
the project Garden it came from. With the stand-in's /fake/community answer
(a file given as the second argument) it also checks that the project was
published in one go: one publication of Bench titled Bench, with the
description, tags and category of the card, a picture and a 3D view. Used
by the Linux and macOS wrappers of cloud-publish-design.mitcad-ui; the
Windows wrapper checks the same in PowerShell. Exit status 0 when it does;
what was found is printed.
"""
import json
import sys


def main(path, community=None):
    with open(path, encoding="utf-8") as answer:
        state = json.load(answer)
    projects = [p for p in state.get("projects", []) if p.split("/")[-1] == "Bench"]
    files = sorted(
        f["path"] for f in state.get("files", []) if "/Bench/" in f["path"] and "/.mitcad/" not in f["path"]
    )
    garden = [f["path"] for f in state.get("files", []) if "/Garden/" in f["path"]]
    # The tags kept on the project Bench, by its path.
    tags = [kept for where, kept in state.get("tags", {}).items() if where.split("/")[-1] == "Bench"]
    print("\n".join(projects + files + garden + ["tags: " + " | ".join(kept) for kept in tags]))
    ok = len(projects) == 1 and len(files) == 1 and files[0].endswith("/Bench/Bench.mitcad") and not garden
    ok = ok and tags == [["outdoor", "slatted-seat"]]
    if community is not None:
        with open(community, encoding="utf-8") as answer:
            gallery = json.load(answer)
        published = [p for p in gallery.get("publications", []) if p.get("project", "").split("/")[-1] == "Bench"]
        print(json.dumps(published))
        ok = ok and len(published) == 1
        if ok:
            made = published[0]
            ok = (
                made.get("title") == "Bench"
                and made.get("description") == "A slatted garden bench."
                and made.get("tags") == ["outdoor", "slatted-seat"]
                and made.get("category") == "Mechanical"
                and made.get("pictures", 0) >= 1
                and made.get("viewer") is True
            )
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None))

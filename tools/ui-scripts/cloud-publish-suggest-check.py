# SPDX-License-Identifier: MIT
"""Suggest with AI in MitCad Cloud's publish form (mitcad#2609): what the
stand-in received.

Reads the stand-in's /fake/community answer (a file given as the first
argument) and checks that it holds one publication of the project Garden
Bench with the fields cloud_publish_suggest filled on the Start page's add
card: the title Garden Bench, the description with its last line
"Extra categories: Furniture, Garden", the tags outdoor, slatted-seat and
garden, and the category Household. Used by the Linux and macOS wrappers of
cloud-publish-suggest.mitcad-ui; the Windows wrapper checks the same in
PowerShell. Exit status 0 when it does; what was found is printed.
"""
import json
import sys

DESCRIPTION = "A slatted bench for the garden.\n\nExtra categories: Furniture, Garden"


def main(community):
    with open(community, encoding="utf-8") as answer:
        gallery = json.load(answer)
    published = [
        p for p in gallery.get("publications", []) if p.get("project", "").split("/")[-1] == "Garden Bench"
    ]
    print(json.dumps(published))
    if len(published) != 1:
        return 1
    made = published[0]
    ok = (
        made.get("title") == "Garden Bench"
        and made.get("description") == DESCRIPTION
        and made.get("tags") == ["outdoor", "slatted-seat", "garden"]
        and made.get("category") == "Household"
    )
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))

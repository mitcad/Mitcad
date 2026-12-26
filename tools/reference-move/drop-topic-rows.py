# SPDX-License-Identifier: MIT
"""Drops the rows of headings written in a topic file from manifest.tsv (mitcad#6632).

    python3 -I tools/reference-move/drop-topic-rows.py

The manifest is the list of the move: a heading of an old file and its topic.
A row with the source `-` was a copy of a heading written in a topic file
since; no check asks for one any more. Every other line stays as it is, byte
for byte. Run it again after a merge that brought such rows back.
"""

import os

MANIFEST = os.path.join(os.path.dirname(os.path.abspath(__file__)), "manifest.tsv")


def main():
    with open(MANIFEST, encoding="utf-8", newline="") as handle:
        lines = handle.read().splitlines(keepends=True)
    kept = [line for line in lines if not line.startswith("-\t")]
    if len(kept) < len(lines):
        with open(MANIFEST, "w", encoding="utf-8", newline="") as handle:
            handle.writelines(kept)
    print(f"drop-topic-rows: {len(lines) - len(kept)} rows dropped, {len(kept) - 1} left")


if __name__ == "__main__":
    main()

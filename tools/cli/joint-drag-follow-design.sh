#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Saves the case of joint drags that follow the pointer (mitcad#4053,
# mitcad#4150) as a design with its journal, to be stored in the private
# test files as MITCAD_MITCAD_REPORTED/joint-drag-follow/ (never committed
# here):
#   <out folder>/follow.mitcad      the design: a plate (Component1:1,
#                                   grounded) and a box (Component2:1) on it
#                                   with the planar joint Joint1
#   <out folder>/follow.mitcad.md   its journal: how it was made, its
#                                   SHA-256 and size, what it is for
# tools/cli/tests/joint_drag_follow.json builds it (the same script the UI
# test tools/ui-joint-drag-follow-test.sh runs when the stored design is
# not there); its last line expects Joint1 satisfied. Existing files of
# the same names in the out folder are overwritten.
#
# Usage: tools/cli/joint-drag-follow-design.sh <mitcad-cli> <out folder>

set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <mitcad-cli> <out folder>" >&2
  exit 2
fi
CLI=$1
OUT=$2
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
SCRIPT=$HERE/tests/joint_drag_follow.json
CHECK=$HERE/tests/joint_drag_follow_check.json

mkdir -p "$OUT"
DESIGN=$OUT/follow.mitcad
JOURNAL=$OUT/follow.mitcad.md

"$CLI" run "$SCRIPT" --save "$DESIGN" > "$OUT/follow-run.log" 2>&1 ||
  { cat "$OUT/follow-run.log" >&2; echo "the design was not saved: mitcad-cli run failed" >&2; exit 1; }
# The saved design opens again with its joint satisfied.
"$CLI" run "$CHECK" --open "$DESIGN" > "$OUT/follow-check.log" 2>&1 ||
  { cat "$OUT/follow-check.log" >&2; echo "the saved design does not open with Joint1 satisfied" >&2; exit 1; }

if command -v sha256sum > /dev/null 2>&1; then
  sum=$(sha256sum "$DESIGN" | cut -d' ' -f1)
else
  sum=$(shasum -a 256 "$DESIGN" | cut -d' ' -f1)
fi
size=$(wc -c < "$DESIGN" | tr -d ' ')
commit=$(git -C "$REPO" rev-parse --short=10 HEAD 2> /dev/null || echo "unknown")
branch=$(git -C "$REPO" rev-parse --abbrev-ref HEAD 2> /dev/null || echo "unknown")
day=$(date +%-d.%-m.%Y)

cat > "$JOURNAL" << EOF
# follow.mitcad (mitcad#4053, mitcad#4150)

The case of joint drags that follow the pointer (mitcad#4053: a drag
along a planar joint seen at an angle keeps the grabbed point under the
pointer), rebuilt with commands and kept as a file by mitcad#4150: saved
on $day by the command-line tool of $branch $commit with

    tools/cli/joint-drag-follow-design.sh <mitcad-cli> <out folder>

which runs

    mitcad-cli run tools/cli/tests/joint_drag_follow.json --save follow.mitcad
    mitcad-cli run tools/cli/tests/joint_drag_follow_check.json --open follow.mitcad

SHA-256 \`$sum\`
($size bytes; no \`.mitcad/\` store).

What it holds: a plate (Component1:1, 200 x 150 x 10 mm, grounded;
Component1's sketch F1 and extrude F2, Body1) and a box (Component2:1,
40 x 40 x 30 mm, placed at (80, 55, 10); Component2's sketch F3 and
extrude F4, Body2) standing on it, with a planar joint (Joint1, F5: the
box's bottom face on the plate's top face, flipped), satisfied.

Used by the Linux UI test \`ui-joint-drag-follow\`
(tools/ui-joint-drag-follow-test.sh): it opens this design when it is
here (else it rebuilds it with the same script), turns to the isometric
view, where the plate's top is not square to the view, and drags the box
across the plate: at each preview the grabbed point is shown within 2 px
of the pointer, and the release is one undo step. If a later version
saves the script's design differently, this file still opens to the same
plate, box and joint; keep it.
EOF

echo "saved $DESIGN ($size bytes, SHA-256 $sum) and $JOURNAL"

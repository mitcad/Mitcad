#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp core/model-api/src/threads.rs
# check-all sources: core/model/src/features/thread.rs geometry/src/thread.cpp tools/cli
# A cosmetic tapering taper pipe thread's rings in the view (mitcad#5546),
# the reported case of mitcad#5137, through the real UI on designs
# mitcad-cli makes: a 60 x 40 x 30 block (Sketch1 F1, Extrude1 F2) with
# a hole 22 across drilled 22 deep from its top at (30, 20) (Hole1 F3:
# its wall from z 30 down to 8), threaded with a cosmetic Rc 3/4 tapering
# 1:16 (Thread1 F4). Even cosmetic, the thread cuts its cone out of the
# wall: from its minor diameter where it starts (24.12, at its gauge
# plane), narrowing by 1/16 along it, wider than the hole all along.
#   1. Low End, 20 long: the cone from the hole's opening (z 30) to z 10.
#   2. High End, 20 long: the cone from the end of the wall (z 8, where
#      the thread starts) to z 28.
#   3. Full Length: the cone over the whole wall, from the opening (the
#      wall's free end) to z 8.
# mitcad-cli checks each design: the cone's face is there and the
# `threads` query spans it. Opened in the app, the view's rings (one per
# pitch, 25.4/14) lie over that cone: the first where the thread starts,
# on the cone's start radius (12.06), the last within a pitch of where it
# ends, on the cone's radius there; not on the bore past the cone (radius
# 11), where they lay before mitcad#5137.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-taper-rings-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-thread-taper-rings.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# design extra start end from_end: the block, Hole1 and Thread1 with
# `extra` (more fields of its definition), and the checks that its cone
# is there and the threads query spans it from `start` to `end`.
design() {
  cat << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "hole", "diameter": 22,
    "extent": {"type": "distance", "depth": 22},
    "placement": {"type": "plane", "plane": {"origin": [0, 0, 30], "normal": [0, 0, 1]},
      "points": [[30, 20, 30]]}}},
  {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F2.b0", "face": "F3:hole0.wall"}],
    "thread": {"standard": "iso_taper", "designation": "Rc 3/4"}, "taper": true$1}},
  {"expect": {"feature": "F4", "status": "ok"}},
  {"expect": {"body": "F2.b0", "has_face": "F4:thread_taper(F3:hole0.wall)"}},
  {"expect": {"query": {"query": "threads"},
    "result": [{"feature": "F4", "modeled": false, "taper": 0.0625,
                "start": $2, "end": $3, "taper_from_end": $4}]}}
]
EOF
}
design ', "length": 20, "location": "low_end"' '[30, 20, 30]' '[30, 20, 10]' false > "$WORK/low.json"
design ', "length": 20, "location": "high_end"' '[30, 20, 28]' '[30, 20, 8]' true > "$WORK/high.json"
design '' '[30, 20, 30]' '[30, 20, 8]' false > "$WORK/full.json"
for name in low high full; do
  "$CLI" run "$WORK/$name.json" --save "$WORK/$name.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli $name: the cone and the threads query's span"; }
  echo "ok   $name: the cone cut and spanned by the threads query"
done

# rings file description count first_z first_r last_z last_r: the design
# opened, the view's rings of Thread1 logged: `count` of them on the
# hole's axis (x 30, y 20), the first at z `first_z` on radius `first_r`,
# the last at `last_z` on `last_r` (within 0.02 mm).
rings() {
  local file=$1 description=$2 line values
  shift 2
  ui_start_app --open "$file"
  ui_expect_log "Cosmetic threads shown: 1" "$description: the thread drawn as rings"
  ui_expect_log "Cosmetic thread rings F4 on F2.b0: " "$description: its rings logged"
  line=$(grep -o "Cosmetic thread rings F4 on F2\.b0: .*" "$UI_LOG" | tail -1)
  values=$(sed -E 's/^Cosmetic thread rings F4 on F2\.b0: ([0-9]+), first at ([-0-9.]+),([-0-9.]+),([-0-9.]+) radius ([-0-9.]+), last at ([-0-9.]+),([-0-9.]+),([-0-9.]+) radius ([-0-9.]+)$/\1 \2 \3 \4 \5 \6 \7 \8 \9/' <<< "$line")
  awk -v got="$values" -v want="$*" 'BEGIN {
    n = split(got, g, " ");
    split(want, w, " ");
    if (n != 9) exit 1;
    if (g[1] != w[1]) exit 1;
    # On the axis: x 30, y 20 at both ends.
    split("2 3 6 7", axis, " ");
    split("30 20 30 20", place, " ");
    for (i = 1; i <= 4; i++) if (g[axis[i]] - place[i] > 0.02 || place[i] - g[axis[i]] > 0.02) exit 1;
    # z and radius of the first and the last ring.
    split("4 5 8 9", at, " ");
    for (i = 1; i <= 4; i++) if (g[at[i]] - w[i + 1] > 0.02 || w[i + 1] - g[at[i]] > 0.02) exit 1;
  }' || ui_fail "$description: the rings are not over the cone: $line (wanted $*: count, first z and radius, last z and radius)"
  echo "ok   $description: $line"
  ui_stop_app
}

ui_start_display

# Rc 3/4: its minor diameter where it starts 26.441 - 2 * 0.640327 * 25.4/14
# = 24.1175 (radius 12.0588), less 1/16 of the length along (a radius
# 1/32 of it); a ring every 1.8143.
echo "=== 1. Low End, 20 long: 12 rings from the opening down to z 10.04"
rings "$WORK/low.mitcad" "Low End" 12 30 12.06 10.04 11.44
echo "=== 2. High End, 20 long: 12 rings from the end of the wall up to z 27.96"
rings "$WORK/high.mitcad" "High End" 12 8 12.06 27.96 11.44
echo "=== 3. Full Length: 13 rings from the opening down to z 8.23"
rings "$WORK/full.mitcad" "Full Length" 13 30 12.06 8.23 11.38

ui_finish "UI cosmetic taper pipe thread rings over the cone"

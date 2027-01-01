#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/document/threads.rs app/MainWindow.cpp app/OcctViewer.hpp core/model-api/src/threads.rs
# check-all sources: app/MainWindowThreads.cpp app/view/ThreadRingsOverlay.cpp
# check-all sources: core/model/src/sheet/flat.rs core/model/src/document/flat_patterns.rs tools/cli
# A cosmetic tapped hole's rings on a sheet shown flat (mitcad#5757, the
# reported case: a tapped hole in a flange, the Flat Pattern shown), through
# the real UI on designs mitcad-cli makes: the contract L of
# cli.sheet_unfold_l (t 2, its flange's planar part at x in [3, 5], z in
# [3, 18]) with Hole1 (F5), an M5x0.8 6H cosmetic tapped hole through the
# flange along -x at (y 10, z 10), and its Flat Pattern with the base fixed.
#   1. Flat Pattern shown: the view shows the developed solid in the
#      folded body's place, and the thread's 3 rings (one per pitch, 0.8 mm,
#      over the 2 mm wall) lie at the hole in the flat sheet, on its axis
#      from (12.65, 10, -2) to (12.65, 10, 0), logged "on the Flat
#      Pattern"; not at the folded hole (x 5 to 3, z 10), where they
#      floated off the sheet before. A section that cuts another body (F6)
#      leaves the flat sheet whole, and its rings are not clipped
#      (mitcad#8186).
#   2. Flat Pattern hidden: the rings on the folded hole again, from
#      (5, 10, 10) to (3, 10, 10).
# Both are checked by mitcad-cli first: the threads query's `flat` while
# shown, none while hidden (cli.sheet_flat_cosmetic_thread_5757 checks it
# in more cases).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flat-thread-rings-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sheet-flat-thread-rings.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# design shown check: the L with Hole1 and its Flat Pattern, shown or not
# (`shown` true or false), and `check`, the threads query's expectation.
design() {
  cat << EOF
[
  {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
    "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "back",
    "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
    "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0], "width": 35, "height": 20},
  {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
    "profiles": [{"sketch": "F2", "region": "$RECT"}]}},
  {"cmd": "add_feature", "def": {"type": "sheet_flange", "body": "F3.b0",
    "boundary": {"panel": {"feature": "F3", "slot": 0},
                 "curve": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}},
    "angle": 1.5707963267948966, "length": {"mode": "tangent", "value": 15},
    "position": "inside", "offsets": {"start": 0, "end": 0}}},
  {"cmd": "add_feature", "def": {"type": "hole",
    "placement": {"type": "plane", "plane": {"origin": [5, 0, 0], "normal": [1, 0, 0]},
                  "points": [[5, 10, 10]]},
    "diameter": 5, "extent": {"type": "through_all"},
    "thread": {"designation": "M5x0.8", "class": "6H", "modeled": false}}},
  {"expect": {"feature": "F5", "status": "ok"}},
  {"cmd": "set_flat_pattern", "body": "F3.b0", "shown": $1},
  {"expect": {"query": {"query": "sheet_bodies"},
    "result": [{"body": "F3.b0", "flat_pattern": {"status": "valid", "shown": $1}}]}},
  $2
]
EOF
}
design true '{"expect": {"query": {"query": "threads", "cosmetic": true},
    "result": [{"feature": "F5", "start": [5, 10, 10], "end": [3, 10, 10],
                "flat": {"start": [12.654866776461628, 10, -2], "end": [12.654866776461628, 10, 0]}}],
    "tolerance": 1e-5}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [60, 10], "diameter": 20, "height": 10,
    "operation": "new_body"}},
  {"expect": {"feature": "F6", "status": "ok"}},
  {"cmd": "add_analysis", "name": "Section1", "def": {"type": "section", "plane": "yz", "offset": 60}}' > "$WORK/shown.json"
design false '{"expect": {"query": {"query": "threads", "cosmetic": true}, "none": {"flat": {}}}}' > "$WORK/hidden.json"
for name in shown hidden; do
  "$CLI" run "$WORK/$name.json" --save "$WORK/$name.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli $name: the threads query's span on the Flat Pattern"; }
  echo "ok   $name: the threads query's span"
done

# rings file description flat first_x first_z last_x last_z: the design
# opened, the view's rings of Hole1 logged: 3 of them on radius 2.07 at
# y 10, the first at (first_x, first_z), the last at (last_x, last_z)
# (within 0.02 mm), with ", on the Flat Pattern" when `flat` is yes.
rings() {
  local file=$1 description=$2 flat=$3 line values suffix
  shift 3
  ui_start_app --open "$file"
  ui_expect_log "Cosmetic threads shown: 1" "$description: the thread drawn as rings"
  ui_expect_log "Cosmetic thread rings F5 on F3.b0: " "$description: its rings logged"
  line=$(grep -o "Cosmetic thread rings F5 on F3\.b0: .*" "$UI_LOG" | tail -1)
  suffix=${line##*radius }
  case "$flat:$suffix" in
    yes:*", on the Flat Pattern") ;;
    no:*", on the Flat Pattern") ui_fail "$description: the rings are on the Flat Pattern: $line" ;;
    no:*) ;;
    *) ui_fail "$description: the rings are not on the Flat Pattern: $line" ;;
  esac
  values=$(sed -E 's/^Cosmetic thread rings F5 on F3\.b0: ([0-9]+), first at ([-0-9.]+),([-0-9.]+),([-0-9.]+) radius ([-0-9.]+), last at ([-0-9.]+),([-0-9.]+),([-0-9.]+) radius ([-0-9.]+).*$/\1 \2 \3 \4 \5 \6 \7 \8 \9/' <<< "$line")
  awk -v got="$values" -v want="$*" 'BEGIN {
    n = split(got, g, " ");
    split(want, w, " ");
    if (n != 9) exit 1;
    if (g[1] != 3) exit 1;
    # y 10 at both ends, radius 2.07 (M5x0.8 minor diameter 4.134).
    split("3 7 5 9", fixed, " ");
    split("10 10 2.07 2.07", place, " ");
    for (i = 1; i <= 4; i++) if (g[fixed[i]] - place[i] > 0.02 || place[i] - g[fixed[i]] > 0.02) exit 1;
    # x and z of the first and the last ring.
    split("2 4 6 8", at, " ");
    for (i = 1; i <= 4; i++) if (g[at[i]] - w[i] > 0.02 || w[i] - g[at[i]] > 0.02) exit 1;
  }' || ui_fail "$description: the rings are not at the hole: $line (wanted 3 rings, first x z and last x z $*)"
  echo "ok   $description: $line"
  if [ "$flat" = yes ]; then
    ui_expect_log "Section caps: 1 face(s) at " "$description: the section cuts the other body"
    ui_sync
    ui_expect_none "Cosmetic thread rings clipped at: " "$description: the flat sheet's rings whole beside it"
  fi
  ui_stop_app
}

ui_start_display

echo "=== 1. Flat Pattern shown: the rings at the hole in the flat sheet"
rings "$WORK/shown.mitcad" "Flat Pattern shown" yes 12.65 -2 12.65 -0.4
echo "=== 2. Flat Pattern hidden: the rings on the folded hole"
rings "$WORK/hidden.mitcad" "Flat Pattern hidden" no 5 10 3.4 10

ui_finish "UI cosmetic thread rings on a sheet shown flat"

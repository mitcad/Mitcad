#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/DocumentSession.cpp
# A held sketch drag reads no regions and keeps the last snapshot of the
# document (mitcad#6624): each step of a drag read the whole document on the
# window's thread, the regions among it, of which it showed nothing until
# the release. In a saved design of one sketch, a dimensioned 40 x 20
# rectangle and a free line across it (a short one above both keeps the
# place it is dragged to in the fitted view), with MITCAD_LOG_TIMING:
#   - the open sketch has two regions, one on each side of the line;
#   - the line dragged up past the rectangle: between the press and the
#     release no "Timing profiles read" (each read of the `profiles` query
#     from the model on the window's thread) and no region face made, though
#     every step moved the line on the view;
#   - after the release the sketch has one region, its face made;
#   - the line dragged back: again none read, and two regions after it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-drag-regions-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-drag-regions.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

cat > "$work/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 20},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, 10], "end": [50, 10]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [45, 40], "end": [50, 40]}
]
EOF
"$cli" run "$work/model.json" --save "$work/regions.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli did not make the design"; exit 1; }

# regions: how many the last refresh that showed them had.
regions() {
  sed -n 's/^Timing profiles query: [0-9.]* ms, \([0-9]*\) profiles$/\1/p' "$UI_LOG" | tail -1
}

# drag_line what y0 y1 count: the line dragged from y0 to y1, `count`
# regions after the release, none read before it.
drag_line() {
  local drop steps moved reads faces after others
  ui_mark
  ui_step "drag the line $1" ui_sketch_drag 12 "$2" 12 "$3"
  ui_expect_new "Dragged c" "the line dragged $1"
  ui_sync
  drop=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
  steps=$(sed -n "$((UI_MARK + 1)),$((drop - 1))p" "$UI_LOG")
  # The drag's steps ran, each with its refresh.
  moved=$(printf '%s\n' "$steps" | grep -c '^Timing refresh sketch entities: .*held drag')
  [ "$moved" -ge 2 ] || ui_fail "the drag $1 had only $moved held step(s)"
  reads=$(printf '%s\n' "$steps" | grep '^Timing profiles read: ')
  [ -z "$reads" ] || ui_fail "the held drag $1 read the regions: $(printf '%s' "$reads" | tr '\n' ';')"
  faces=$(printf '%s\n' "$steps" | grep '^Timing profile faces: ')
  [ -z "$faces" ] || ui_fail "the held drag $1 made region faces: $(printf '%s' "$faces" | tr '\n' ';')"
  echo "ok   $moved held step(s) of the drag $1 read no regions"
  # A held step refreshes the edited sketch only (mitcad#4899).
  others=$(printf '%s\n' "$steps" |
    grep -E '^Timing (refresh (bodies|profiles|datums|browser|actions commands)|bodies instances|datums query): ')
  [ -z "$others" ] || ui_fail "a held step of the drag $1 refreshed more: $(printf '%s' "$others" | head -5 | tr '\n' ';')"
  # The release's refresh: the regions as the line lies now, their faces made.
  after=$(tail -n +"$drop" "$UI_LOG")
  [ "$(regions)" = "$4" ] || ui_fail "$(regions) region(s) after the drag $1, not $4"
  printf '%s\n' "$after" | grep -qE '^Timing profile faces: [0-9.]+ ms, [1-9][0-9]* built' ||
    ui_fail "no region face was made after the drag $1"
  echo "ok   $4 region(s) after the drag $1"
}

ui_start_display
ui_start_app --open "$work/regions.mitcad" --no-native-dialogs

echo "--- A sketch with a line across a rectangle"
ui_expect_log "Opened" "the design opened"
ui_step "edit Sketch1 (double-click)"    ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1" "the sketch edited"
ui_sync
ui_mark
ui_step "fit (F6)"                       ui_key F6
ui_sync
ui_expect_new "Sketch view " "the fitted sketch view logged"
[ "$(regions)" = 2 ] || ui_fail "the sketch has $(regions) region(s) before the drag, not 2"
echo "ok   two regions, one on each side of the line"

echo "--- The line dragged out of the rectangle and back"
drag_line "up past the rectangle" 10 30 1
drag_line "back across it" 30 10 2

ui_finish 'UI sketch drag without region reads'

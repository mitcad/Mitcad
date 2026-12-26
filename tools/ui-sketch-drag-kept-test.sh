#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowSketch3d.cpp app/framework/ModelShapes.cpp
# check-all sources: app/OcctViewer.hpp app/sketch/SketchController.cpp
# A sketch drag's step builds only what the drag changed (mitcad#4813,
# after mitcad#4603; GitHub mitcad/Mitcad#1440). Refresh sketches was the
# steady step's largest part: every shown sketch's entities were built
# again at each step. In a saved design of two sketches, the first a
# dimensioned rectangle, the second four free lines (sketch.add_rectangle's
# rectangle has a fixed corner and both dimensions, so none of its lines
# can be dragged), the second edited, with MITCAD_LOG_TIMING:
#   - the second sketch's bottom line dragged up: each held step builds
#     only the edited sketch's entities the drag changed ("Timing refresh
#     sketch entities: …, F2 3 of 12 built, held drag: 8 of other sketches
#     kept"): fewer than all of them, and the first sketch's entities kept,
#     the same number at every step; the first sketch stays drawn (every
#     "Sketch colours" line names it);
#   - the drop's refresh is a whole one again (no "held drag"), the line is
#     where it was dropped, and both sketches are shown;
#   - Undo takes the drag back as one step, and its refresh is a whole one;
#   - a held step refreshes nothing else (mitcad#4899: the bodies, the
#     datums, the Browser and every command's availability were a third of
#     each step): "Timing refresh: …, held drag: the edited sketch only" at
#     every step and no line of those parts, which the drop's refresh has;
#   - the line selected and dragged again: each step refreshes the
#     selection's highlight and card, and still nothing else.
# The drag's timings themselves: tools/sketch-drag-timing.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-drag-kept-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Overwritten by the next run.
work=$root/build/ui-sketch-drag-kept
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT

# since_mark pattern: the lines logged since ui_mark that match the
# extended regular expression.
since_mark() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E -- "$1"
}

# held_only steps what: every refresh among the log lines `steps` is a held
# step's own, with none of the parts a drag cannot change (mitcad#4899).
held_only() {
  local refreshes own others
  refreshes=$(printf '%s\n' "$1" | grep -c '^Timing refresh: ')
  own=$(printf '%s\n' "$1" | grep -cE '^Timing refresh: [0-9.]+ ms, held drag: the edited sketch only$')
  [ "$refreshes" -ge 2 ] && [ "$own" -eq "$refreshes" ] ||
    ui_fail "$2: $own of $refreshes refresh(es) showed the edited sketch only"
  others=$(printf '%s\n' "$1" |
    grep -E '^Timing (refresh (bodies|profiles|datums|browser|actions commands)|bodies instances|datums query): ')
  [ -z "$others" ] || ui_fail "$2: a held step refreshed more: $(printf '%s' "$others" | head -5 | tr '\n' ';')"
  echo "ok   $2: $own held step(s) refreshed the edited sketch only"
}

cat > "$work/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 20},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 30], "end": [40, 30]},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [40, 32], "end": [40, 40]},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [40, 40], "end": [0, 40]},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 40], "end": [0, 32]}
]
EOF
"$cli" run "$work/model.json" --save "$work/kept.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli did not make the design"; exit 1; }

ui_start_display
ui_start_app --open "$work/kept.mitcad" --no-native-dialogs

echo "--- The second sketch edited, the first shown beside it"
ui_expect_log "Opened" "the design opened"
ui_step "edit Sketch2 (double-click)"    ui_double_click_logged "Timeline Sketch2"
ui_expect_log "Editing sketch F2" "the second sketch edited"
ui_sync
ui_mark
ui_step "fit (F6)"                       ui_key F6
ui_sync
ui_expect_new "Sketch view " "the fitted sketch view logged"
SHOWN=$(grep '^Sketches shown: ' "$UI_LOG" | tail -1)
[ "$SHOWN" = "Sketches shown: F2, F1" ] || ui_fail "both sketches shown before the drag, not '$SHOWN'"
echo "ok   both sketches shown, the edited one first"

echo "--- The edited sketch's bottom line dragged up"
ui_mark
ui_step "drag the bottom line up"        ui_sketch_drag 20 30 20 34
ui_expect_new "Dragged c" "the line dragged"
ui_sync
DROP=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
STEPS=$(sed -n "$((UI_MARK + 1)),$((DROP - 1))p" "$UI_LOG")
HELD=$(printf '%s\n' "$STEPS" |
  sed -n 's/^Timing refresh sketch entities: [0-9.]* ms, F2 \([0-9]*\) of \([0-9]*\) built, held drag: \([0-9]*\) of other sketches kept$/\1 \2 \3/p')
[ -n "$HELD" ] || ui_fail "no held drag step built only the edited sketch"
COUNT=$(printf '%s\n' "$HELD" | wc -l)
# Fewer than all of the edited sketch's entities built again at some step,
# and the other sketch's entities kept, as many at every step.
FEWER=$(printf '%s\n' "$HELD" | awk '$1 < $2 { n++ } END { print n + 0 }')
[ "$FEWER" -ge 1 ] || ui_fail "every held step built all of the edited sketch's entities again: $(printf '%s' "$HELD" | tr '\n' ';')"
KEPT=$(printf '%s\n' "$HELD" | awk '{ print $3 }' | sort -u)
[ "$(printf '%s\n' "$KEPT" | wc -l)" -eq 1 ] && [ "$KEPT" -ge 4 ] ||
  ui_fail "the other sketch's entities were not kept alike at every step: $(printf '%s' "$KEPT" | tr '\n' ' ')"
echo "ok   $COUNT held step(s) built only what the drag changed ($FEWER with fewer than all), $KEPT of the other sketch's entities kept"
WHOLE=$(printf '%s\n' "$STEPS" | grep -E '^Timing refresh sketch entities: ' | grep -vc 'held drag' || true)
[ "$WHOLE" -eq 0 ] || ui_fail "$WHOLE refresh(es) during the held drag built every sketch again"
LOST=$(printf '%s\n' "$STEPS" | grep -E '^Sketch colours: ' | grep -vc ' F1 ' || true)
[ "$LOST" -eq 0 ] || ui_fail "the first sketch was not drawn during the drag ($LOST colour line(s) without it)"
echo "ok   the first sketch drawn at every step"
held_only "$STEPS" "the line dragged"

# The drop: a whole refresh, the line where it was dropped.
AFTER=$(tail -n +"$DROP" "$UI_LOG" | grep -m 1 '^Timing refresh sketch entities: ')
case $AFTER in
*"held drag"*) ui_fail "the drop's refresh kept the other sketches: $AFTER" ;;
"Timing refresh sketch entities: "*", F2 "*" built") ;;
*) ui_fail "the drop's refresh did not build the edited sketch: '$AFTER'" ;;
esac
for part in 'refresh bodies' 'refresh datums' 'refresh browser' 'refresh actions commands'; do
  tail -n +"$DROP" "$UI_LOG" | grep -q "^Timing $part: " || ui_fail "the drop's refresh had no '$part'"
done
echo "ok   the drop's refresh has the parts the held steps leave out"
DRAGGED=$(sed -n "${DROP}p" "$UI_LOG")
awk -v line="$DRAGGED" 'BEGIN {
  if (match(line, /, -?[0-9.]+\)$/) == 0) exit 1
  y = substr(line, RSTART + 2, RLENGTH - 3) + 0
  exit !(y > 33 && y < 35) }' || ui_fail "the line was not dropped near y = 34: $DRAGGED"
SHOWN=$(grep '^Sketches shown: ' "$UI_LOG" | tail -1)
[ "$SHOWN" = "Sketches shown: F2, F1" ] || ui_fail "both sketches shown after the drop, not '$SHOWN'"
echo "ok   the drop's refresh whole, the line at the drop ($DRAGGED), both sketches shown"

echo "--- Undo takes the drag back"
ui_mark
ui_step "undo the drag (Ctrl+Z)"         ui_key ctrl+z
ui_expect_new "Undo: Drag in Sketch2" "the drag undone as one step"
ui_expect_new "Timing refresh sketch entities: " "the sketch shown again"
ui_sync
UNDONE=$(since_mark '^Timing refresh sketch entities: ' | head -1)
case $UNDONE in
*"held drag"*) ui_fail "the undo's refresh kept the other sketches: $UNDONE" ;;
*", F2 "*" built") ;;
*) ui_fail "the undo's refresh did not build the edited sketch: '$UNDONE'" ;;
esac
echo "ok   the undo's refresh whole"

echo "--- The line selected and dragged again"
ui_mark
ui_step "select the bottom line"         ui_sketch_click 20 30
ui_expect_new "Selected: 1 sketch curve" "the line selected"
ui_sync
ui_mark
ui_step "drag the selected line up"      ui_sketch_drag 20 30 20 34
ui_expect_new "Dragged c" "the selected line dragged"
ui_sync
DROP=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
STEPS=$(sed -n "$((UI_MARK + 1)),$((DROP - 1))p" "$UI_LOG")
held_only "$STEPS" "the selected line dragged"
HELD=$(printf '%s\n' "$STEPS" | grep -c '^Timing refresh: ')
SELECTIONS=$(printf '%s\n' "$STEPS" | grep -c '^Timing refresh actions selection: ')
[ "$SELECTIONS" -eq "$HELD" ] ||
  ui_fail "the selection's highlight and card followed $SELECTIONS of $HELD held step(s)"
echo "ok   the selection's highlight and card refreshed at every held step"

ui_finish 'UI sketch drag steps build only what the drag changed'

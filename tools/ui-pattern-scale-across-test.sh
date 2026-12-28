#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternOptions.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/pattern.rs core/model-base/src/transform.rs tools/cli
# Rectangular Pattern's Scale Across the Pattern Only (mitcad#5710,
# mitcad#5715) through the real UI, in the Docked and the Floating layout.
# Design (mitcad-cli): a 40 x 30 x 3 mm plate (F1, Body F1.b0, z from 0 to
# 3), a 4 mm circle at (5, 5) on XY (F2) cut 3 mm up through it (F3,
# Extrude1). Each layout gets its own copy:
#   1. The cut selected in the timeline, Rectangular Pattern of it:
#      Direction 1 the X axis, 3 copies 10 mm apart at Size per Step 80 %:
#      the check box is hidden with one direction; Direction 2 the Y axis,
#      2 copies 10 mm apart: the box is shown, unticked; ticked, the
#      preview follows; OK adds the pattern "sized across the pattern
#      only". Saved: mitcad-cli reads `size_step_mode: "in_plane"` and the
#      plate's volume with every copy through, 3600 - 3 * 2 * pi * (2^2 +
#      1.6^2 + 1.28^2) mm3.
#   2. Opened again and edited: the box is ticked. Direction 2 cleared and
#      the X axis picked into it, parallel to Direction 1: the preview
#      fails, the panel says in words that the two directions must not be
#      parallel and OK is refused; the Y axis back, the preview is ok;
#      Cancel leaves the pattern as it was.
#   3. Edited again, the box ticked: Direction 2 cleared: the box is hidden,
#      the preview stays ok with no message, and OK stores a pattern of one
#      direction without the key (the box's option needs Direction 2: the
#      panel does not send it, so no broken pattern is left); saved,
#      mitcad-cli reads it. One Undo.
#   4. Edited again: unticked, the preview follows; OK, saved: the key is
#      gone and the copies scale in every direction again (each copy's cut
#      3 * 0.8^i deep, only the first column through). A last edit shows the
#      box unticked; Cancel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pattern-scale-across-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-pattern-scale-across.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
PANEL="Panel Rectangular Pattern"
BOX="$PANEL input size_step_in_plane"

# The plate's volumes (mm3): the copies' radii 2 * 0.8^i (i = 0, 1, 2 along
# X), two rows along Y. Across the pattern only every copy is 3 mm deep; in
# every direction copy i is 3 * 0.8^i deep.
ACROSS=3445.4638007328567
UNIFORM=3466.23269383655
ONE_DIRECTION=3533.116346918275

cat > "$WORK/plate.json" << 'EOF'
[
  {"cmd": "add_feature", "uid": "F1", "def": {"type": "box",
    "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "corner": [0, 0], "length": 40, "width": 30, "height": 3, "operation": "new_body"}},
  {"cmd": "add_feature", "uid": "F2", "def": {"type": "sketch", "plane": "xy", "entities": [
    {"id": "p1", "type": "point", "at": [5, 5], "fixed": true},
    {"id": "c2", "type": "circle", "center": "p1", "radius": 2}]}},
  {"cmd": "add_feature", "uid": "F3", "def": {"type": "extrude",
    "profiles": [{"sketch": "F2", "region": "r{c2}"}],
    "extent": {"type": "distance", "distance": 3}, "operation": "cut"}},
  {"expect": {"feature": "F3", "status": "ok"}},
  {"expect": {"body": "F1.b0", "volume": 3562.3008881569226}}
]
EOF
"$CLI" run "$WORK/plate.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
printf '%s\n' '{"query": "feature", "uid": "F4"}' > "$WORK/feature-query.json"

# expect_hidden / expect_shown "Panel <command> input <id>" description: the
# input's last logged place says it is hidden or shown (as
# tools/ui-circular-pattern-join-test.sh).
expect_hidden() {
  for _ in $(seq 1 30); do
    grep -F "$1 at " "$UI_LOG" | tail -1 | grep -q '(hidden)$' && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: the last place of '$1' is not hidden"
}
expect_shown() {
  for _ in $(seq 1 30); do
    grep -F "$1 at " "$UI_LOG" | tail -1 | grep -q '[0-9]$' && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: the last place of '$1' is not shown"
}

# panel_errors: the panel's messages since the mark.
panel_errors() {
  local since
  since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
  grep -F "$PANEL error: " <<< "$since" || true
}

# expect_panel_error words description: the panel says the words (any
# case) since the mark.
expect_panel_error() {
  for _ in $(seq 1 30); do
    grep -qiF -- "$1" <<< "$(panel_errors)" && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: the panel does not say '$1' (it says: $(panel_errors | tail -3))"
}

# edit_timeline "Timeline <name>": the cell clicked once and the layout let
# settle before the double-click (as tools/ui-pattern-options-test.sh).
# Nothing selected first: OK leaves the edited feature selected in the
# timeline, and one click on the only one selected is the slow second click
# that renames it (mitcad#4576).
edit_timeline() {
  ui_key Escape
  ui_wait_idle
  ui_sync
  ui_click_logged "$1"
  ui_wait_idle
  sleep 0.5
  ui_sync
  ui_double_click_logged "$1"
}

# edit_pattern CHECK: RectangularPattern1 edited; its panel shows the box
# ticked (on) or not (off).
edit_pattern() {
  ui_mark
  ui_step "edit RectangularPattern1"       edit_timeline "Timeline RectangularPattern1"
  ui_expect_new "Editing F4 with Rectangular Pattern" "editing the pattern"
  ui_expect_new "size_step_in_plane=$1" "Scale Across the Pattern Only $1"
  ui_expect_new "Preview Rectangular Pattern: ok" "the stored pattern previewed" 30
}

# check_saved FILE WHAT VOLUME MODE SECOND: the saved design read by
# mitcad-cli: one body, the plate with VOLUME mm3; the pattern built (ok or
# a warning), its size_step_mode MODE (uniform: the key left out) and
# Direction 2 there (True) or not (False).
check_saved() {
  local file=$1 what=$2 volume=$3 mode=$4 second=$5 found
  cat > "$WORK/check.json" << EOF
[
  {"expect": {"bodies": 1}},
  {"expect": {"body": "F1.b0", "volume": $volume, "tolerance": 1e-6}}
]
EOF
  "$CLI" run "$WORK/check.json" --open "$file" --query "$WORK/feature-query.json" "$WORK/feature.json" \
    > "$WORK/check.log" 2>&1 || { cat "$WORK/check.log"; ui_fail "$what: the saved design"; }
  found=$(python3 -I -c '
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    feature = json.load(f)
definition = feature.get("def") or {}
print(feature.get("type"), feature.get("status") in ("ok", "warning"),
      definition.get("size_step_mode", "uniform"), "direction2" in definition)
' "$WORK/feature.json") || ui_fail "$what: the pattern's answer is not read"
  [ "$found" = "rectangular_pattern True $mode $second" ] ||
    ui_fail "$what: the saved pattern reads '$found', not 'rectangular_pattern True $mode $second'"
  echo "ok   $what: saved with size_step_mode $mode, the plate $volume mm3"
}

# save: Ctrl+S, waited for.
save() {
  ui_mark
  ui_step "save (Ctrl+S)"                  ui_key ctrl+s
  ui_expect_new "Saved " "saved" 30
}

# scale_across LAYOUT [app arguments...]: the whole story in one layout.
scale_across() {
  local layout=$1 file
  shift
  file="$WORK/plate-$layout.mitcad"
  cp "$WORK/plate.mitcad" "$file"
  echo "=== Scale Across the Pattern Only, $layout"
  ui_start_app --open "$file" "$@"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: F1.b0" "the plate shown"

  echo "--- 1. The cut patterned in two directions, across the pattern only"
  ui_mark
  ui_step "select Extrude1 in the timeline" ui_click_logged "Timeline Extrude1"
  ui_expect_new "Selected: 1 feature [feature F3" "the cut selected"
  ui_mark
  ui_step "rectangular pattern (search)"   ui_command "Rectangular Pattern"
  ui_expect_new "Command Rectangular Pattern started" "Rectangular Pattern started"
  ui_expect_new "$PANEL choices: object_type=features," "Pattern Type Features"
  ui_expect_new "Rectangular Pattern Objects: 1 feature [feature F3]" "the cut in Objects"
  ui_expect_new "size_step_in_plane=off" "Scale Across the Pattern Only off by default"
  ui_step "the direction input"            ui_click_logged "$PANEL input direction1"
  ui_mark
  ui_pick_origin_row X
  ui_expect_new "Rectangular Pattern Direction 1: 1 axis [axis x]" "X picked"
  ui_step "quantity 3"                     ui_type_in "$PANEL input quantity1" "3"
  ui_step "spacing 10"                     ui_type_in "$PANEL input distance1" "10"
  ui_step "Size per Step 80"               ui_type_in "$PANEL input size_step1" "80"
  expect_hidden "$BOX" "the box hidden with one direction"
  ui_step "the second direction input"     ui_click_logged "$PANEL input direction2"
  ui_mark
  ui_pick_origin_row Y
  ui_expect_new "Rectangular Pattern Direction 2: 1 axis [axis y]" "Y picked"
  ui_step "quantity 2"                     ui_type_in "$PANEL input quantity2" "2"
  ui_mark
  ui_step "spacing 10"                     ui_type_in "$PANEL input distance2" "10"
  ui_expect_new "Preview Rectangular Pattern: ok" "the copies scaled in every direction previewed" 30
  expect_shown "$BOX" "the box shown with Direction 2"
  ui_mark
  ui_step "Scale Across the Pattern Only"  ui_click_logged "$BOX"
  ui_expect_new "Rectangular Pattern: Scale Across the Pattern Only = on" "ticked"
  ui_expect_new "Preview Rectangular Pattern: ok" "the preview follows" 30
  [ -n "$SHOT" ] && [ "$layout" = Docked ] && ui_capture "$SHOT"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "sized across the pattern only" "the added line says so" 30
  ui_expect_new "Added Rectangular Pattern as F4" "RectangularPattern1 added" 30
  save
  check_saved "$file" "across the pattern only" "$ACROSS" in_plane True

  echo "--- 2. Opened again: ticked; two parallel directions refused in words"
  ui_stop_app
  ui_start_app --open "$file" "$@"
  edit_pattern on
  ui_mark
  ui_step "clear Direction 2 (✕)"          ui_click_logged "$PANEL input direction2.clear"
  ui_expect_new "Rectangular Pattern Direction 2: nothing" "Direction 2 cleared"
  ui_mark
  ui_pick_origin_row X
  ui_expect_new "Rectangular Pattern Direction 2: 1 axis [axis x]" "X picked as Direction 2 too"
  ui_expect_new "Preview Rectangular Pattern: failed: " "the preview refused" 30
  expect_panel_error "two directions that are not parallel" "the panel says the directions must not be parallel"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Rectangular Pattern: OK refused" "OK refused"
  ui_mark
  ui_step "clear Direction 2 (✕)"          ui_click_logged "$PANEL input direction2.clear"
  ui_expect_new "Rectangular Pattern Direction 2: nothing" "Direction 2 cleared"
  ui_mark
  ui_pick_origin_row Y
  ui_expect_new "Rectangular Pattern Direction 2: 1 axis [axis y]" "Y back as Direction 2"
  ui_expect_new "Preview Rectangular Pattern: ok" "previewed again" 30
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Rectangular Pattern cancelled" "left as it was"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

  echo "--- 3. One direction with the box ticked: no broken pattern; one Undo"
  edit_pattern on
  ui_mark
  ui_step "clear Direction 2 (✕)"          ui_click_logged "$PANEL input direction2.clear"
  ui_expect_new "Rectangular Pattern Direction 2: nothing" "Direction 2 cleared"
  expect_hidden "$BOX" "the box hidden with one direction"
  ui_expect_new "Preview Rectangular Pattern: ok" "one direction previewed" 30
  [ -z "$(panel_errors)" ] || ui_fail "the panel shows a message with one direction: $(panel_errors | tail -1)"
  echo "ok   no message with one direction"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F4" "the pattern edited" 30
  save
  check_saved "$file" "one direction" "$ONE_DIRECTION" uniform False
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_expect_new "Undo: Edit RectangularPattern1" "both directions again" 30
  ui_wait_idle

  echo "--- 4. Unticked: the scale in every direction again"
  edit_pattern on
  ui_mark
  ui_step "Scale Across the Pattern Only"  ui_click_logged "$BOX"
  ui_expect_new "Rectangular Pattern: Scale Across the Pattern Only = off" "unticked"
  ui_expect_new "Preview Rectangular Pattern: ok" "the preview follows" 30
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F4" "the pattern edited" 30
  save
  check_saved "$file" "unticked" "$UNIFORM" uniform True
  edit_pattern off
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Rectangular Pattern cancelled" "left as it was"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app
}

ui_start_display
if ui_layout_part docked; then
  scale_across Docked
fi
scale_across Floating --chrome=floating
ui_finish "UI pattern scale across test"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CutTargetsPanel.cpp app/framework/CutTargetsPanel.hpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/CommandSupport.hpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/extrude_scope.rs tools/cli
# A part's new Extrude Cut starts with its own component alone
# (mitcad#4588, GitHub mitcad/Mitcad#1603), through the real UI, in the
# Floating and the Docked layout: Part A and Part B are modeled at the
# origin and overlap there, each a 20 x 20 x 10 block; Part A's sketch has
# a 4 x 4 square inside its block. With Part A active, a new cut from it:
#   - lists Part A checked and Part B unchecked but eligible;
#   - commits cutting Part A's block only, saved with an explicit scope that
#     includes Part A alone;
#   - edited, Select none leaves nothing checked, and checking Part A again
#     saves the same scope;
#   - edited again, checking Part B cuts it too and saves both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cut-owner-only-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-cut-owner-only.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# Part A (C1, O1): Box F1.b0, 20 x 20 x 10, at the origin; Part B (C2, O2):
# Box F2.b0, the same, also at the origin. Sketch F3 in Part A: a 4 x 4
# square inside both blocks. Saved with Part A active.
cat > "$WORK/model.json" << 'EOF'
[{"cmd": "create_component", "name": "Part A"},
 {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 20, "width": 20,
  "height": 10, "operation": "new_body"}},
 {"cmd": "activate_component", "component": "C0"},
 {"cmd": "create_component", "name": "Part B"},
 {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 20, "width": 20,
  "height": 10, "operation": "new_body"}},
 {"cmd": "activate_component", "component": "C1"},
 {"cmd": "sketch.create"},
 {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [8, 8], "width": 4, "height": 4}]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# expect_scope file 'jq condition' description: on the saved cut's cut_scope.
expect_scope() {
  jq -e "[.features[] | select(.cut_scope != null)] | length == 1 and (.[0].cut_scope | $2)" "$1" > /dev/null ||
    ui_fail "$3: $(jq -c '[.features[] | select(.cut_scope != null) | .cut_scope]' "$1")"
  echo "ok   $3"
}

# expect_none "text" description: not logged since the mark.
expect_none() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2: '$1' logged"
  echo "ok   $2"
}

# toggle_row target: selects a row of Affected components and checks or
# unchecks it with Space.
toggle_row() {
  ui_step "select the row $1"              ui_click_logged "Cut target row $1"
  ui_step "Space"                          ui_key space
}

# owner_only name chrome-option: the whole run in one layout, on a copy of
# the design.
owner_only() {
  local name=$1 file="$WORK/$1.mitcad"
  shift
  cp "$WORK/design.mitcad" "$file"
  # (Each start writes a new log: a mark of the run before would skip the
  # new one's first lines, so these are looked for in the whole log.)
  ui_start_app "$@" --open "$file"
  # As high as the screen takes (the Floating card starts below the
  # orientation cube's axis triad since mitcad#5669, 19 px lower than
  # before). Extrude's Along row (mitcad#5760) made the panel scroll there:
  # Part B's row comes at the view's last pixels, under the OK row, and
  # the clicks on the rows (ui_click_logged) scroll it into the view first
  # (ui_panel_reveal, mitcad#5866).
  ui_step "$name: a high window"         xdotool windowsize "$UI_WINDOW" 1400 1300
  eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
  ui_step "$name: fit (F6)"              ui_key F6
  ui_expect_log "Bodies shown: " "$name: the design is shown"
  ui_expect_log "Opened with C1 active, as saved (unmodified)" "$name: Part A is active"

  echo "--- $name: a new cut from Part A's square, Part B overlapping"
  ui_mark
  ui_step "$name: Extrude (search)"      ui_command "Extrude"
  ui_expect_new "Command Extrude started" "$name: Extrude started"
  ui_expect_new "Extrude Profiles: 1 profile" "$name: the square taken"
  ui_mark
  ui_step "$name: distance 50"           ui_type_in "Panel Extrude input distance" "50"
  ui_expect_new "Preview Extrude: " "$name: previewed"
  local operation downs
  operation=$(grep -o "Extrude: \(automatic \)\?Operation = [A-Za-z ]*" "$UI_LOG" | tail -1 | sed 's/.*= //')
  case ${operation:-New Body} in
  "New Body") downs=2 ;;
  Join) downs=1 ;;
  Cut) downs=0 ;;
  *) ui_fail "$name: unexpected operation '$operation'" ;;
  esac
  if [ "$downs" -gt 0 ]; then
    ui_mark
    ui_step "$name: Cut"                 ui_choose "Panel Extrude input operation" "$downs"
    ui_expect_new "Extrude: Operation = Cut" "$name: Cut chosen"
  fi
  ui_expect_log "Cut target C1@O1: eligible, checked, intersects" "$name: Part A checked"
  ui_expect_log "Cut target C2@O2: eligible, unchecked, intersects" "$name: Part B unchecked, can be checked"
  ui_expect_log "Preview Extrude: ok" "$name: the cut previews"
  ui_expect_log "Cut target row C1@O1 at " "$name: Part A's row laid out"
  ui_sync
  ui_mark
  ui_step "$name: OK"                    ui_click_logged "Panel Extrude OK"
  ui_expect_new "Added extrude (Cut)" "$name: the cut added" 30
  # The square through Part A's block, 4 x 4 x 10 mm, went; Part B's stays.
  ui_expect_volume "(F1.b0): volume 4000.000 -> \([0-9.]*\) mm3" 3840 "$name: Part A's block cut"
  expect_none "(F2.b0): volume" "$name: Part B's block not cut"
  ui_mark
  ui_step "$name: save (Ctrl+S)"         ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved"
  expect_scope "$file" '.context == {"component": "C1", "occurrence": "O1"}' "$name: Part A:1 is the context"
  expect_scope "$file" '.targets.type == "explicit"' "$name: an explicit scope"
  expect_scope "$file" '.targets.included == [{"component": "C1", "occurrence": "O1"}]' "$name: Part A alone"

  echo "--- $name: Select none, then Part A checked again"
  ui_mark
  ui_step "$name: edit the cut"          ui_double_click_logged "Timeline Extrude1"
  ui_expect_new "Cut target C1@O1: eligible, checked, intersects" "$name: Part A still checked"
  ui_expect_new "Cut target C2@O2: eligible, unchecked, intersects" "$name: Part B still unchecked"
  ui_sync
  ui_mark
  ui_step "$name: Select none"           ui_click_logged "Panel Extrude input cut_scope.none"
  ui_expect_new "Cut target C1@O1: eligible, unchecked, intersects" "$name: nothing checked"
  ui_sync
  ui_mark
  toggle_row C1@O1
  ui_expect_new "Cut target C1@O1: eligible, checked, intersects" "$name: Part A checked again"
  ui_expect_new "Preview Extrude: ok" "$name: previewed with Part A"
  ui_sync
  ui_mark
  ui_step "$name: OK"                    ui_click_logged "Panel Extrude OK"
  ui_expect_new "Edited F4" "$name: the cut edited" 30
  expect_none "(F2.b0): volume" "$name: Part B's block still not cut"
  ui_mark
  ui_step "$name: save (Ctrl+S)"         ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved again"
  expect_scope "$file" '.targets.type == "explicit"' "$name: still an explicit scope"
  expect_scope "$file" '.targets.included == [{"component": "C1", "occurrence": "O1"}]' "$name: Part A alone again"

  echo "--- $name: Part B checked by hand"
  ui_mark
  ui_step "$name: edit the cut"          ui_double_click_logged "Timeline Extrude1"
  ui_expect_new "Cut target C2@O2: eligible, unchecked, intersects" "$name: Part B unchecked"
  ui_sync
  ui_mark
  toggle_row C2@O2
  ui_expect_new "Cut target C2@O2: eligible, checked, intersects" "$name: Part B checked"
  ui_expect_new "Preview Extrude: ok" "$name: previewed with both"
  ui_sync
  ui_mark
  ui_step "$name: OK"                    ui_click_logged "Panel Extrude OK"
  ui_expect_new "Edited F4" "$name: the cut edited again" 30
  ui_expect_volume "(F2.b0): volume 4000.000 -> \([0-9.]*\) mm3" 3840 "$name: Part B's block cut too"
  ui_mark
  ui_step "$name: save (Ctrl+S)"         ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved with both"
  expect_scope "$file" '.targets.included == [{"component": "C1", "occurrence": "O1"}, {"component": "C2", "occurrence": "O2"}]' \
    "$name: Part A and Part B included"
  ui_crashed && ui_fail "$name: the application crashed"
  ui_stop_app
}

# A screen high enough for the window below (Extrude's Sketch and Manual
# Profile Selection rows, mitcad#3642, made the panel taller; the Floating
# card starts lower since mitcad#5669).
UI_SCREEN_HEIGHT=1320
ui_start_display
owner_only "Floating" --chrome=floating
owner_only "Docked" --chrome=docked

ui_finish "UI cut owner only test"

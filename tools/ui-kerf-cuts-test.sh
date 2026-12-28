#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BoardResultLines.cpp app/commands/KerfCutsCommands.cpp app/commands/ModifyCommands.cpp
# check-all sources: core/model/src/features/kerf_cuts.rs core/model/src/features/kerf_cuts core/model-leaves/src/features/kerf_cuts core/model-api/src/kerf_cuts.rs tools/cli
# Kerf Cuts (mitcad/Mitcad#964) through the real UI, on a design mitcad-cli
# makes in inches: a board 2000 x 100 x 20 mm (Box1, F1, Body1),
# 4000000 mm3. Kerf Cuts, its top picked as Face and its end edge at x = 0
# as From, Distance 100 mm, Radius 300 mm outside, Angle 90°, a 2 mm kerf,
# 3 mm of wood left, typed in millimetres, Kerfs Close Glue Gap (empty:
# blocklayer's spacing): the result line in inches (16 cuts of 0.079 in at
# 1.237 in centers, 1.158 in of wood between, the kerfs 0.013 in open at
# 90°), OK, 16 kerfs 2 x 17 mm across the 100 mm board cut
# (tools/cli/tests/kerf_cuts.json works it out: 3945600 mm3) and KerfCuts1 in
# the timeline; KerfCuts1 edited again: its picks, values and result line
# loaded, and at 5° one kerf, said to stay 0.02 in open. Then Specify By
# Helix: Radius + Rise (Kerf Angle hidden, Hand, Rise per Turn and Turns
# shown), radius 150 mm, rise 120 mm, 1.5 turns, a 3 mm kerf, Touching: the
# helix line (turns: 1.5, rises 4.724 in a turn, kerfs at 7.3°), OK; edited
# again: the helix loaded; Radius + Angle: Kerf Angle shown, Hand hidden at
# 0° and shown at 30°.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-kerf-cuts-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

# The space between a size and its unit in the result lines.
NBSP=$'\xc2\xa0'

# kerf_input shown|hidden <id>: whether the panel's input is laid out shown
# or hidden (the last "Panel Kerf Cuts input <id> at x,y[ (hidden)]" line).
kerf_input() {
  local line
  for _ in $(seq 1 30); do
    line=$(grep -F -- "Panel Kerf Cuts input $2 at " "$UI_LOG" | tail -1)
    if [ "$1" = hidden ] && [[ $line == *"(hidden)" ]]; then echo "ok   $2 hidden"; return; fi
    if [ "$1" = shown ] && [ -n "$line" ] && [[ $line != *"(hidden)" ]]; then echo "ok   $2 shown"; return; fi
    sleep 0.2
  done
  ui_fail "$2 is not $1: '$line'"
}

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-kerf-cuts.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "set_units", "length": "in"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": "2000 mm", "width": "100 mm", "height": "20 mm",
    "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/model.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model"; }

ui_start_display
ui_start_app --open "$WORK/model.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the board shown"

echo "--- Kerf Cuts on the board's top, from its end"
ui_mark
ui_step "Kerf Cuts"                        ui_command "Kerf Cuts"
ui_expect_new "Command Kerf Cuts started" "the panel opened" 30
ui_mark
ui_step "Face"                             ui_click_logged "Panel Kerf Cuts input face"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the top"                    ui_click_pick "face F1.b0/F1:top at"
ui_mark
ui_step "From"                             ui_click_logged "Panel Kerf Cuts input from"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the end edge"               ui_click_pick "edge F1.b0/E{F1:side3|F1:top} at"
ui_expect_new "Preview Kerf Cuts: ok" "the kerfs previewed" 30
ui_expect_log "Preview Kerf Cuts tool drawn as: cut" "the kerfs drawn as a cut, red (mitcad#4891)"
ui_expect_log "Preview Kerf Cuts removes: F" "what they take off the board marked red (mitcad#6251)"
# In millimetres: an inch design's panel starts at round inch values.
ui_step "Distance 100 mm"                  ui_type_in "Panel Kerf Cuts input distance" "100 mm"
ui_step "Radius 300 mm"                    ui_type_in "Panel Kerf Cuts input radius" "300 mm"
ui_step "Kerf Width 2 mm"                  ui_type_in "Panel Kerf Cuts input kerf_width" "2 mm"
ui_step "Min Thickness 3 mm"               ui_type_in "Panel Kerf Cuts input min_thickness" "3 mm"
ui_mark
ui_step "Kerfs Close: Glue Gap"            ui_choose "Panel Kerf Cuts input kerfs_close" 1
ui_expect_new "Preview Kerf Cuts: ok" "the kerfs previewed with blocklayer's spacing" 30
# The count is a %n text: "16 cuts" with the English plurals, the rest the
# same either way.
ui_expect_log "Panel Kerf Cuts note result: 16 cut" "the result line's count"
ui_expect_log " of 0.079${NBSP}in at 1.237${NBSP}in centers · 1.158${NBSP}in wood between · kerfs 0.013${NBSP}in open at 90°" \
  "the result line in inches"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added kerf cuts (Saw / Straight Bit), 16 kerfs" "the kerfs added" 30
ui_expect_volume "Body Body1 (F1.b0): volume 4000000.000 -> \([0-9.]*\) mm3" 3945600 "16 kerfs cut"
ui_expect_log "Timeline KerfCuts1 at" "KerfCuts1 in the timeline"

echo "--- KerfCuts1 edited: its picks and values loaded"
ui_double_click_expect "Timeline KerfCuts1" "Editing F2 with Kerf Cuts" "editing KerfCuts1"
ui_expect_new "Kerf Cuts From: 1 edge [edge E{F1:side3|F1:top} of F1.b0]" "From loaded as the end edge" 30
ui_expect_new "Preview Kerf Cuts: ok" "the loaded kerfs previewed" 30
ui_expect_new "Panel Kerf Cuts note result: 16 cut" "the loaded result line" 30
# 5°: one kerf, still 0.52 mm (0.02 in) open at the bend.
ui_mark
ui_step "Angle 5°"                         ui_type_in "Panel Kerf Cuts input angle" "5 deg"
ui_expect_new "Panel Kerf Cuts note result: 1 cut of 0.079${NBSP}in, 0.02${NBSP}in open at 5°" "one kerf, said open" 30

echo "--- Helix: Radius + Rise"
ui_step "Specify By: Helix: Radius + Rise" ui_choose "Panel Kerf Cuts input specify_by" 2
kerf_input hidden kerf_angle
kerf_input hidden angle
kerf_input shown hand
kerf_input shown turns
kerf_input shown rise
kerf_input hidden turn_gap
kerf_input hidden helix_height
ui_mark
ui_step "Radius 150 mm"                    ui_type_in "Panel Kerf Cuts input radius" "150 mm"
ui_step "Rise per Turn 120 mm"             ui_type_in "Panel Kerf Cuts input rise" "120 mm"
ui_step "Turns 1.5"                        ui_type_in "Panel Kerf Cuts input turns" "1.5"
ui_step "Kerf Width 3 mm"                  ui_type_in "Panel Kerf Cuts input kerf_width" "3 mm"
ui_step "Kerfs Close: Touching"            ui_choose "Panel Kerf Cuts input kerfs_close" -1
ui_expect_new "turns: 1.5" "the helix line has the turns" 30
ui_expect_log "rises 4.724${NBSP}in a turn" "the helix line has the rise"
ui_expect_log "kerfs at 7.3°" "the helix line has the kerf angle"
ui_expect_log "on the center line" "the centres are on the center line"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_wait_idle
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- The helix edited again: loaded, then Radius + Angle"
ui_double_click_expect "Timeline KerfCuts1" "Editing F2 with Kerf Cuts" "editing KerfCuts1 again"
ui_expect_new "Panel Kerf Cuts note result: " "the loaded result line" 30
kerf_input shown rise
kerf_input shown turns
kerf_input shown hand
ui_expect_log "rises 4.724${NBSP}in a turn" "the helix loaded"
ui_step "Specify By: Radius + Angle"       ui_choose "Panel Kerf Cuts input specify_by" -2
kerf_input shown kerf_angle
kerf_input shown angle
kerf_input hidden rise
kerf_input hidden turns
kerf_input hidden hand
ui_step "Kerf Angle 30°"                   ui_type_in "Panel Kerf Cuts input kerf_angle" "30 deg"
kerf_input shown hand
ui_step "Cancel (Esc)"                     ui_key Escape
ui_wait_idle
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI kerf cuts test"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ParameterField.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp
# check-all sources: app/commands/PatternCommands.cpp app/MainWindowJobs.cpp tools/cli
# A pattern's Quantity stepped by its step buttons with the system's own
# mouse events (xdotool, so the app sees spontaneous presses and releases)
# while the preview computes (mitcad#2895, after mitcad#2873, GitHub
# mitcad/Mitcad#917: the Quantity ran away after about twelve quick clicks
# on its up button and the window froze). Every preview is made slower
# (MITCAD_TEST_RECOMPUTE_DELAY_MS: 600 ms, longer than the 400 ms after
# which a wait shows its progress dialog). In Rectangular Pattern and in
# Circular Pattern of a 10 mm cube, through the real UI:
#   1. twelve rapid clicks on Quantity's up button: twelve steps of one
#      each, from the default to twelve more, none of them a held repeat;
#      nothing steps after the last release and the field keeps the value;
#   2. the up button held 1.5 s: one step at the press, held repeats while
#      it is held, none after the release;
#   3. and 4. the same with the down button;
#   5. Cancel clicked closes the command and adds nothing.
# The step lines are the field's (`Value field <command> Quantity: Up
# button stepped 3 to 4`, `... Up button held stepped ...`, `... button held
# stopped: <why>`, app/COMMANDS.md). A held repeat stopped because the press
# went elsewhere (a progress dialog that took the release: "the button was
# released elsewhere", "a dialog took the mouse") is reported when it
# happens, not required: the previews compute without a progress dialog
# (mitcad#634).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pattern-quantity-steps-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

root=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-pattern-quantity-steps.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Each preview 600 ms longer: the clicks come while it computes.
export MITCAD_TEST_RECOMPUTE_DELAY_MS=preview=600

# A 10 mm cube 60 mm from the Z axis (Sketch1 F1, Extrude1 F2, Body1
# F2.b0): its copies along X (20 mm apart) and about Z stay apart at any
# quantity the test reaches, so no message moves the panel's rows.
cat > "$WORK/cube.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [60, -5], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"expect": {"feature": "F2", "status": "ok"}}
]
EOF
"$CLI" run "$WORK/cube.json" --save "$WORK/cube.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# quantity_steps command Up|Down: the lines of Quantity's up or down button
# since the mark, a step or a step refused (at the minimum), held or not.
quantity_steps() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    grep -E "^Value field $1 Quantity: $2 button( held)? (stepped|not stepped)"
}

# step_count command Up|Down: how many quantity_steps there are.
step_count() {
  quantity_steps "$1" "$2" | wc -l
}

# wait_steps command Up|Down count description: waits until that many step
# lines were logged since the mark (the time the app computes not counted).
wait_steps() {
  local i=0 busy=0
  while [ "$i" -lt 60 ]; do
    [ "$(step_count "$1" "$2")" -ge "$3" ] && return 0
    if ui_wait_busy "$busy"; then
      busy=$((busy + 1))
      continue
    fi
    i=$((i + 1))
    sleep 0.2
  done
  ui_fail "$4: $(step_count "$1" "$2") of $3 steps logged"
}

# settle: the input sent so far handled, the previews computed, and longer
# than a held button's first repeat (the platform's spin box delay, about
# half a second) twice over, so that a repeat left running would have
# stepped by now.
settle() {
  ui_sync
  ui_wait_idle
  sleep 1.2
  ui_sync
  ui_wait_idle
}

# step_place command up|down input: the screen place of the field's step
# button; the field is scrolled into the panel's view first.
step_place() {
  local at
  at=$(ui_logged_at "Panel $1 input $3") || ui_failed_within "$at"
  at=$(ui_logged_at "Panel $1 step-$2 $3") || ui_failed_within "$at"
  echo "$at"
}

# last_stepped command Up|Down: the value the last step since the mark
# stepped to (empty without one).
last_stepped() {
  quantity_steps "$1" "$2" | sed -n 's/.* stepped [0-9]* to \([0-9]*\)$/\1/p' | tail -1
}

# expect_field command input value description: after the steps, the
# command's last evaluation of Quantity is of the value ("<command>
# Quantity: <value> = ..."), and so is the field's last text when the
# steps logged it (MITCAD_LOG_TYPED_TEXT's "Panel field <input>: <text>").
expect_field() {
  local evaluated typed
  evaluated=$(grep -E "^$1 Quantity: " "$UI_LOG" | tail -1)
  [[ $evaluated == "$1 Quantity: $3 = "* ]] || ui_fail "$4: the last evaluation is '$evaluated'"
  typed=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Panel field $2: " | tail -1)
  [ -z "$typed" ] || [ "$typed" = "Panel field $2: $3" ] ||
    ui_fail "$4: the field has '${typed#"Panel field $2: "}', not $3"
  echo "ok   $4"
}

# rapid_clicks command Up|Down input start: twelve rapid clicks on the
# button (100 ms apart, each a press and its release at once; every second
# press comes as a double click); twelve steps of one from start, none held,
# none after the last release. Sets VALUE to where they ended.
rapid_clicks() {
  local cmd=$1 dir=$2 input=$3 start=$4 half at lines expected="" i from to
  half=$(echo "$dir" | tr '[:upper:]' '[:lower:]')
  at=$(step_place "$cmd" "$half" "$input") || ui_fail "no place of Quantity's $half button: $at"
  ui_mark
  # Not ui_step: the clicks come while the previews compute.
  # shellcheck disable=SC2086
  xdotool mousemove $at click --repeat 12 --delay 100 1
  wait_steps "$cmd" "$dir" 12 "$cmd: twelve rapid clicks on the $half button"
  settle
  ui_crashed && ui_fail "crashed during the rapid clicks"
  for i in $(seq 1 12); do
    if [ "$dir" = Up ]; then
      from=$((start + i - 1)) to=$((start + i))
    else
      from=$((start - i + 1)) to=$((start - i))
    fi
    expected+="Value field $cmd Quantity: $dir button stepped $from to $to;"
  done
  lines=$(quantity_steps "$cmd" "$dir" | tr '\n' ';')
  [ "$lines" = "$expected" ] ||
    ui_fail "$cmd: twelve rapid clicks on the $half button stepped otherwise: $lines"
  echo "ok   $cmd: twelve rapid clicks on the $half button stepped $start to $to, one each, none held"
  VALUE=$to
  expect_field "$cmd" "$input" "$VALUE" "$cmd: Quantity stays $VALUE after the clicks"
}

# hold command Up|Down input start: the button held 1.5 s, then released:
# a step at the press from start, held repeats while it is held, none after
# the release. Sets VALUE to where they ended.
hold() {
  local cmd=$1 dir=$2 input=$3 start=$4 half at lines first held released after
  half=$(echo "$dir" | tr '[:upper:]' '[:lower:]')
  at=$(step_place "$cmd" "$half" "$input") || ui_fail "no place of Quantity's $half button: $at"
  ui_mark
  # shellcheck disable=SC2086
  xdotool mousemove $at mousedown 1
  sleep 1.5
  xdotool mouseup 1
  # The release handled (the sync key comes after it), then what was
  # logged up to it.
  ui_sync
  released=$(step_count "$cmd" "$dir")
  settle
  ui_crashed && ui_fail "crashed during the hold"
  after=$(step_count "$cmd" "$dir")
  [ "$after" = "$released" ] ||
    ui_fail "$cmd: the $half button repeated after its release ($released steps at the release, $after later)"
  lines=$(quantity_steps "$cmd" "$dir")
  first=$(head -1 <<< "$lines")
  if [ "$dir" = Up ]; then
    [ "$first" = "Value field $cmd Quantity: Up button stepped $start to $((start + 1))" ] ||
      ui_fail "$cmd: the up button's press stepped otherwise: $first"
  else
    [ "$first" = "Value field $cmd Quantity: Down button stepped $start to $((start - 1))" ] ||
      ui_fail "$cmd: the down button's press stepped otherwise: $first"
  fi
  held=$(tail -n +2 <<< "$lines" | grep -c " $dir button held stepped ")
  [ "$held" -ge 1 ] || ui_fail "$cmd: the $half button held did not repeat"
  # After the press's step, only held repeats (no second press).
  [ "$(tail -n +2 <<< "$lines" | grep -vc " $dir button held ")" = 0 ] ||
    ui_fail "$cmd: a step that was no held repeat during the hold: $(tail -n +2 <<< "$lines" | grep -v " $dir button held " | head -1)"
  VALUE=$(last_stepped "$cmd" "$dir")
  echo "ok   $cmd: the $half button held stepped $start to $VALUE ($held repeats), none after the release"
  expect_field "$cmd" "$input" "$VALUE" "$cmd: Quantity stays $VALUE after the release"
}

# quantity_session command input default: rapid clicks and a hold on each
# button of the running command's Quantity, from its default; then Cancel.
quantity_session() {
  local cmd=$1 input=$2
  VALUE=$3
  echo "--- $cmd: rapid clicks and a hold on Quantity's up button"
  rapid_clicks "$cmd" Up "$input" "$VALUE"
  hold "$cmd" Up "$input" "$VALUE"
  echo "--- $cmd: rapid clicks and a hold on Quantity's down button"
  rapid_clicks "$cmd" Down "$input" "$VALUE"
  hold "$cmd" Down "$input" "$VALUE"
  echo "--- $cmd: Cancel closes the command"
  ui_mark
  ui_step "Cancel"                         ui_click_logged "Panel $cmd Cancel"
  ui_expect_new "Command $cmd cancelled" "$cmd: Cancel closed the command"
  sleep 0.5
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Added " && ui_fail "$cmd: something was added after Cancel"
  echo "ok   $cmd: nothing added"
}

ui_start_display
ui_start_app --open "$WORK/cube.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- Rectangular Pattern of the cube along X, previewed"
ui_mark
ui_step "rectangular pattern (search)"     ui_command "Rectangular Pattern"
ui_expect_new "Command Rectangular Pattern started" "Rectangular Pattern started"
ui_step "pick the cube"                    ui_click_logged "Body F2.b0"
ui_expect_new "Rectangular Pattern Objects: 1 body [body F2.b0]" "the cube picked"
ui_step "the direction input"              ui_click_logged "Panel Rectangular Pattern input direction1"
ui_pick_origin_row X
ui_expect_new "Preview Rectangular Pattern: ok" "previewed" 30
ui_wait_idle
quantity_session "Rectangular Pattern" quantity1 3

echo "--- Circular Pattern of the cube about Z, previewed"
ui_mark
ui_step "circular pattern (search)"        ui_command "Circular Pattern"
ui_expect_new "Command Circular Pattern started" "Circular Pattern started"
ui_step "pick the cube"                    ui_click_logged "Body F2.b0"
ui_expect_new "Circular Pattern Objects: 1 body [body F2.b0]" "the cube picked"
ui_step "the axis input"                   ui_click_logged "Panel Circular Pattern input axis"
ui_pick_origin_row Z
ui_expect_new "Circular Pattern Axis: 1 axis [axis z]" "Z picked"
ui_expect_new "Preview Circular Pattern: ok" "previewed" 30
ui_wait_idle
quantity_session "Circular Pattern" quantity 4

# What the progress dialog and the stops did, for the report: none is
# required (see the header).
stops=$(grep -c "^Value field .* Quantity: .* button held stopped: " "$UI_LOG")
dialogs=$(grep -c "^Progress dialog shown: " "$UI_LOG")
echo "note: $dialogs progress dialogs shown; $stops held repeats stopped because the press went elsewhere"
grep "^Value field .* Quantity: .* button held stopped: " "$UI_LOG" | sort | uniq -c | sed 's/^/note: /'
ui_crashed && ui_fail "crashed"
ui_finish "UI pattern Quantity stepped by rapid clicks and holds of its step buttons"

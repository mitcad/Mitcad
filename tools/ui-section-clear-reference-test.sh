#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/commands/InspectCommands.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSection.cpp tools/cli
# Section Analysis with its Faces/Plane cleared by the ✕ beside it
# (mitcad#4552). The cut went with the panel's result but stayed in the
# view: the bodies stayed cut at the cleared reference. Now the bodies are
# whole again (no caps), and Faces/Plane takes the next pick. A design
# mitcad-cli makes: a 40 x 40 x 10 mm block (Body1, F2.b0) with a 20 mm
# hole along Z through its middle (Extrude2, F4; its round face
# F4:side(c1)).
#   1. Floating (the reporter's layout): the hole's round face, the top
#      face, a circular and a straight edge of the block, and YZ, each
#      picked and cleared: the cut goes each time (the caps too after YZ at
#      x = 5); YZ picked again cuts again.
#   2. Floating, each view round made to wait 3 s
#      (MITCAD_TEST_SECTION_DELAY_MS): Faces/Plane cleared while the clips
#      and the measurement of x = 35 are in flight; neither is shown later.
#      XY picked next shows only its own cut and totals.
#   3. Floating and Docked: Edit Section Analysis of a kept Section1 (YZ at
#      x = 5): cleared, the cut goes; Cancel shows the saved cut again, and
#      so does OK with Faces/Plane empty, Section1 unchanged. Cleared, YZ
#      picked again at x = 35 and OK: Section1 edited, saved with 35.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-clear-reference-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-section-clear-reference.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
HOLE='F4:side(c1)'
AT5='Section analysis at {"plane":{"normal":[1,0,0],"origin":[5,0,0]}}'
AT35='Section analysis at {"plane":{"normal":[1,0,0],"origin":[35,0,0]}}'

cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [20, 20], "diameter": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "through_all"}, "operation": "cut"}},
  {"expect": {"feature": "F4", "status": "ok"}}
]
EOF
for name in floating floating-late docked; do
  ui_layout_part "$name" || continue
  "$CLI" run "$WORK/model.json" --save "$WORK/$name.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli run"; }
done

# start layout file [delay]: MitCad in the layout on the file, the block
# fitted; with a delay, each section view round waits that many ms before
# it clips.
start() {
  local layout=$1 file=$2
  ui_stop_app
  if [ -n "${3:-}" ]; then
    export MITCAD_TEST_SECTION_DELAY_MS=$3
  else
    unset MITCAD_TEST_SECTION_DELAY_MS
  fi
  ui_start_app "--chrome=$layout" --open "$file"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: F2.b0" "$layout: the block shown"
}

# open_panel: a new Section Analysis; its pick places of the whole block
# are kept in PLACES (each clear below shows the block whole again).
open_panel() {
  ui_mark
  ui_step "section analysis (search)"      ui_command "Section Analysis"
  ui_expect_new "Command Section Analysis started" "Section Analysis started"
  ui_expect_new "Pick face F2.b0/$HOLE at" "the hole's round face can be picked"
  ui_wait_idle
  PLACES=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Pick ")
}

# pick what kind word... : clicks the last pick place of PLACES of the kind
# (face, edge) with every word in it (a word starting with "!" must not be
# in it), and waits for the cut it shows.
pick() {
  local what=$1 kind=$2 lines word place px py
  shift 2
  lines=$(printf '%s\n' "$PLACES" | grep -F -- "Pick $kind F2.b0/")
  for word in "$@"; do
    case $word in
      '!'*) lines=$(printf '%s\n' "$lines" | grep -vF -- "${word#!}") ;;
      *) lines=$(printf '%s\n' "$lines" | grep -F -- "$word") ;;
    esac
  done
  place=$(printf '%s\n' "$lines" | grep -F ' at ' | tail -1 | sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p')
  [ -n "$place" ] || ui_fail "$what: no pick place logged for it"
  read -r px py <<< "$place"
  ui_mark
  ui_step "pick the $what" xdotool mousemove $((X + px * UI_SCALE)) $((Y + py * UI_SCALE)) click 1
  ui_expect_new "Section Analysis Faces/Plane: 1 $kind [" "the $what picked"
  ui_expect_new "Section analysis at " "$what: the bodies cut" 10
  ui_wait_idle
}

# clear what [in-flight]: the ✕ beside Faces/Plane; the cut goes, nothing of
# it comes back, and Faces/Plane is empty. CLEARED is the log line of the
# clear (the emptied Faces/Plane); what came before it is not checked.
# in-flight: clicked while the clips still run (ui_step would wait for
# them to end first, and their totals would land before the clear).
clear_reference() {
  local since last n
  ui_mark
  if [ "${2:-}" = in-flight ]; then
    ui_busy || ui_fail "$1: the clips ended before the clear"
    ui_click_logged "Panel Section Analysis input plane.clear"
    ui_sync
    ui_crashed && ui_fail "crashed during the clear"
    ui_busy || echo "note: the clips had ended by the clear's sync"
    echo "ok   clear Faces/Plane (✕) while the clips run"
  else
    ui_step "clear Faces/Plane (✕)"        ui_click_logged "Panel Section Analysis input plane.clear"
  fi
  ui_expect_new "Section analysis off" "$1: cleared, the bodies whole again"
  ui_wait_idle
  ui_sync
  since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
  last=$(echo "$since" | grep -F "Section Analysis Faces/Plane: " | tail -1)
  [ -n "$last" ] || ui_fail "$1: Faces/Plane did not change"
  [[ $last != *"["* ]] || ui_fail "$1: Faces/Plane still lists something: $last"
  n=$(echo "$since" | grep -nF "Section Analysis Faces/Plane: " | tail -1 | cut -d: -f1)
  CLEARED=$((UI_MARK + n))
  since=$(tail -n +$((CLEARED + 1)) "$UI_LOG")
  echo "$since" | grep -F "Section analysis at " && ui_fail "$1: a cut came back after the clear"
  echo "$since" | grep -F "Inspect Section Analysis: area " && ui_fail "$1: totals came after the clear"
  echo "ok   $1: Faces/Plane empty, no cut and no totals after it"
}

# yz offset: YZ from the browser, Distance typed; the cut through the block
# beside the hole (40 x 10 mm).
yz() {
  ui_mark
  ui_pick_origin_row YZ
  ui_expect_new "Section Analysis Faces/Plane: 1 plane [plane yz]" "YZ picked"
  ui_step "$1 along X"                     ui_type_in "Panel Section Analysis input offset" "$1"
  ui_expect_new "Inspect Section Analysis: area 400, length 100" "the cut at x = $1" 10
}

echo "=== 1. Floating: each kind of reference picked and cleared"
ui_start_display
start floating "$WORK/floating.mitcad"
open_panel
pick "hole's round face" face "$HOLE"
clear_reference "round face"
pick "top face" face "F2:end("
clear_reference "planar face"
pick "hole's circular edge" edge "E{" "$HOLE" "F2:"
clear_reference "circular edge"
pick "block's straight edge" edge "E{" "F2:end(" "!F4:"
clear_reference "straight edge"
ui_mark
yz 5
ui_expect_new "Section caps: 1 face(s) at" "the caps at x = 5"
clear_reference "plane"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Section caps: none" || ui_fail "the caps stayed after the clear"
echo "ok   the caps gone"
yz 5
ui_expect_new "$AT5" "YZ picked again: Faces/Plane took the pick, the cut at x = 5 again"
ui_mark
ui_step "cancel (Escape)"                  ui_key Escape
ui_expect_new "Command Section Analysis cancelled" "closed"
ui_expect_new "Section analysis off" "the bodies whole"

echo "=== 2. Floating: cleared while the clips and the measurement run"
start floating "$WORK/floating-late.mitcad" 3000
open_panel
yz 5
ui_mark
ui_step "35 along X"                       ui_type_in "Panel Section Analysis input offset" "35"
ui_expect_new "Computing section view started" "the clips at x = 35 run" 10
clear_reference "in flight" in-flight
# Longer than the round's wait: what it clipped and measured would land now.
sleep 4
ui_wait_idle
ui_sync
since=$(tail -n +$((CLEARED + 1)) "$UI_LOG")
echo "$since" | grep -F "Section view ready at" && ui_fail "the cleared plane's clips were shown"
echo "$since" | grep -F "Section caps: 1 face(s) at" && ui_fail "the cleared plane's caps were shown"
echo "$since" | grep -F "Inspect Section Analysis: area " && ui_fail "the cleared plane's totals were shown"
echo "$since" | grep -qF "Section caps: none" || ui_fail "the caps of x = 5 stayed"
echo "ok   nothing of the cleared plane landed"
ui_mark
ui_pick_origin_row XY
ui_expect_new "Section Analysis Faces/Plane: 1 plane [plane xy]" "XY picked"
ui_step "5 along Z"                        ui_type_in "Panel Section Analysis input offset" "5"
ui_expect_new '"origin":[0,0,5]' "cut at z = 5" 10
ui_expect_new "Inspect Section Analysis: area 1285.8" "the block's area less the hole's at z = 5" 15
ui_wait_idle
ui_sync
since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
echo "$since" | grep -F "$AT35" && ui_fail "the cleared plane came back"
echo "$since" | grep -F "Inspect Section Analysis: area 400" && ui_fail "the cleared plane's totals came back"
echo "ok   only the new reference's cut and totals"
ui_step "cancel (Escape)"                  ui_key Escape
ui_expect_new "Command Section Analysis cancelled" "closed"

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== 3. $layout: Edit Section Analysis"
  file=$WORK/$layout.mitcad
  start "$layout" "$file"
  open_panel
  yz 5
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Kept Section Analysis as Section1" "$layout: kept"
  ui_expect_new "Browser Root/Analysis/Section1 at" "$layout: listed in the Analysis folder"

  ui_double_click_expect "Browser Root/Analysis/Section1" "Editing analysis Section1 with Section Analysis" \
    "$layout: the edit opens"
  ui_expect_new "Inspect Section Analysis: area 400, length 100" "$layout: at x = 5" 10
  clear_reference "$layout edit"
  ui_mark
  ui_step "cancel (Escape)"                ui_key Escape
  ui_expect_new "Command Section Analysis cancelled" "$layout: cancelled"
  ui_expect_new "$AT5" "$layout: the saved cut shown again"

  ui_double_click_expect "Browser Root/Analysis/Section1" "Editing analysis Section1 with Section Analysis" \
    "$layout: the edit opens again"
  ui_expect_new "Inspect Section Analysis: area 400, length 100" "$layout: Section1 unchanged, at x = 5" 10
  clear_reference "$layout edit"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "$AT5" "$layout: OK with Faces/Plane empty shows the saved cut again"
  ui_wait_idle
  ui_sync
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Edited analysis Section1" &&
    ui_fail "$layout: Section1 edited with Faces/Plane empty"
  echo "ok   $layout: Section1 left as it was"

  ui_double_click_expect "Browser Root/Analysis/Section1" "Editing analysis Section1 with Section Analysis" \
    "$layout: the edit opens a third time"
  ui_expect_new "Inspect Section Analysis: area 400, length 100" "$layout: still at x = 5" 10
  clear_reference "$layout edit"
  yz 35
  ui_expect_new "$AT35" "$layout: cut at x = 35 in the edit"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited analysis Section1" "$layout: Section1 edited with YZ picked again"
  # OK keeps the cut at x = 35 shown: no new line for an unchanged plane,
  # and neither the bodies whole nor the old x = 5 cut after it.
  ui_wait_idle
  ui_sync
  since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
  echo "$since" | grep -F "Section analysis off" && ui_fail "$layout: the cut went with OK"
  echo "$since" | grep -F "$AT5" && ui_fail "$layout: the old cut at x = 5 came back with OK"
  echo "ok   $layout: still shown at x = 35"
  ui_step "save (Ctrl+S)"                  ui_key ctrl+s
  ui_expect_new "Saved $file" "$layout: saved"
  analyses=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["analyses"])' "$file") ||
    ui_fail "$layout: no analyses in the file"
  [ "$analyses" = "[{'name': 'Section1', 'type': 'section', 'plane': 'yz', 'offset': 35.0}]" ] ||
    ui_fail "$layout: the file's analyses: $analyses"
  echo "ok   $layout: saved with x = 35"
done

ui_finish "UI section clear reference test"

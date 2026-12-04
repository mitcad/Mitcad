#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/framework/PanelTree.hpp tools/cli
# The Browser's fold control (mitcad#3257), through the real UI, in the
# Docked and the Floating layout, at device pixel ratio 1 and again at 2
# (UI_SCALE: QT_SCALE_FACTOR, as a larger Interface size sets it), on a
# synthetic design with a nested component (Root > Frame > Bracket), a
# folder (Bodies) and a feature row with a row under it (Sketch1 with
# Extrude1):
#   - Each of the three rows has a fold control: its indentation step and
#     half a step before it (24 x the row's height at the 16 px step). A
#     click on the added half step folds or opens the row once, and a
#     click on the arrow (the area that folded it before) once more; only
#     that row changes, the selection does not.
#   - The pointer on the control shows it in the rect it clicks in
#     ("Browser fold hover" equals "Browser fold area"); moving on, the
#     rows stay where they were.
#   - A leaf row (Body1) has no fold control: a click before its icon
#     selects it and folds nothing.
#   - A click on a name still selects its row, Ctrl+click adds a row.
#   - The context menu of a row with children has Expand or Collapse
#     before Collapse All, as the row is, and it folds that row alone; a
#     leaf row's menu has neither.
#   - With the Browser focused, - and + (Shift+= on this keyboard) and the
#     keypad's - and + fold and open the current row; the Left and Right
#     arrow keys still do. Typed into a rename, + and - are characters of
#     the name; with the 3D view focused they fold nothing.
#   - A double-click on a feature's row still edits the feature.
#   - At the Compact and Comfortable row spacing the control is as high as
#     the row and a click on its added half step folds the row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-fold-test.sh

if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-browser-fold.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/fold.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Sketch1 (F1) 30 x 20 on XY, Extrude1 (F2) 10 up: Body1 in the root; Frame
# (C1) in the root, Bracket (C2) in Frame with a cylinder (F3).
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Frame", "transform": {"translation": [50, 0, 0]}},
  {"cmd": "create_component", "name": "Bracket"},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The rows with children and a row under each, which shows while it is open.
BRANCHES=("Root/Frame:1/Bracket:1" "Root/Bodies" "Root/Sketches/Sketch1")
declare -A CHILD=(
  ["Root/Frame:1/Bracket:1"]="Root/Frame:1/Bracket:1/Bodies"
  ["Root/Bodies"]="Root/Bodies/Body1"
  ["Root/Sketches/Sketch1"]="Root/Sketches/Sketch1/Extrude1"
)
# Their parents, opened first where they are folded.
PARENTS=("Root" "Root/Frame:1" "Root/Sketches")
LEAF="Root/Bodies/Body1"

# new_lines: the lines logged since the mark.
new_lines() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# folds_since_mark: the rows opened and folded since the mark, one a line.
folds_since_mark() { new_lines | grep -E '^Browser row (expanded|collapsed): ' || true; }

# expect_fold ROW expanded|collapsed description: since the mark ROW alone
# opened or folded, once.
expect_fold() {
  local folds i
  for i in $(seq 1 50); do
    ui_sync
    folds=$(folds_since_mark)
    [ -n "$folds" ] && break
    sleep 0.1
  done
  [ "$folds" = "Browser row $2: $1" ] || ui_fail "$3: not only 'Browser row $2: $1' since the mark: ${folds:-nothing}"
  echo "ok   $3"
}

# expect_no_fold description: no row opened or folded since the mark.
expect_no_fold() {
  local folds
  ui_sync
  folds=$(folds_since_mark)
  [ -z "$folds" ] || ui_fail "$1: $folds"
  echo "ok   $1"
}

# is_open ROW: whether ROW's row under it is in sight.
is_open() { ui_place_valid "Browser ${CHILD[$1]}"; }

# click_at "logged place" [dx] [button]: a click (left by default) at the
# place, dx logical pixels to its right (negative: left), apart from a
# click there a moment ago.
click_at() {
  local x y
  read -r x y <<< "$(ui_logged_at "$1")" || exit 1
  x=$((x + ${2:-0} * UI_SCALE))
  ui_apart "$x" "$y"
  xdotool mousemove "$x" "$y" click "${3:-1}"
}

# ensure_open ROW: ROW opened by its arrow when it is folded.
ensure_open() {
  ui_sync
  is_open "$1" && return 0
  ui_mark
  ui_step "open $1"                      click_at "Browser arrow $1"
  ui_expect_new "Browser ${CHILD[$1]} at" "$1 is open"
}

# open_parents: the branches' parents opened where they are folded (by
# their arrows), so that the branches are in sight.
open_parents() {
  local parent
  for parent in "${PARENTS[@]}"; do
    ui_sync
    if ! ui_place_valid "Browser arrow $parent"; then
      continue
    fi
    case $parent in
    Root) child="Root/Bodies" ;;
    Root/Frame:1) child="Root/Frame:1/Bracket:1" ;;
    Root/Sketches) child="Root/Sketches/Sketch1" ;;
    esac
    if ! ui_place_valid "Browser $child"; then
      ui_mark
      ui_step "open $parent"               click_at "Browser arrow $parent"
      ui_expect_new "Browser $child at" "$parent is open"
    fi
  done
}

# check_area ROW: the fold control's area is the step and a half step wide
# and the row's height high, and the pointer on its added half step shows
# the control in that same rect.
check_area() {
  local area rest size step height hover
  ui_sync
  area=$(grep -F "Browser fold area $1: " "$UI_LOG" | tail -1)
  [ -n "$area" ] || ui_fail "no fold area logged for $1"
  rest=${area#"Browser fold area $1: "}
  step=${rest##*, step }
  rest=${rest%, step *}
  size=${rest#* }
  height=$(grep -E '^Browser row spacing [a-z]+: rows [0-9]+ px high$' "$UI_LOG" | tail -1 |
    sed -E 's/.*rows ([0-9]+) px high$/\1/')
  [ "$size" = "$((step + step / 2)) x $height" ] ||
    ui_fail "$1's fold control is $size, not $((step + step / 2)) x $height (step $step, rows $height px high)"
  echo "ok   $1's fold control is $size, the step $step and a half, the row's height"
  # Off the control (on the row's name), then onto its added half step.
  xdotool mousemove $(ui_logged_at "Browser $1")
  ui_sync
  ui_mark
  xdotool mousemove $(ui_logged_at "Browser fold edge $1")
  ui_expect_new "Browser fold hover $1: " "the pointer on $1's added half step shows its control"
  hover=$(new_lines | grep -F "Browser fold hover $1: " | tail -1)
  [ "${hover#"Browser fold hover $1: "}" = "$rest" ] ||
    ui_fail "$1's control is painted in ${hover#"Browser fold hover $1: "}, its click area is $rest"
  echo "ok   it is painted where it is clicked: $rest"
}

# check_branch ROW: a click on the added half step folds or opens it, a
# click on the arrow back; the selection stays.
check_branch() {
  local row=$1 first second selected
  if is_open "$row"; then
    first=collapsed second=expanded
  else
    first=expanded second=collapsed
  fi
  selected=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
  ui_mark
  ui_step "click $row's added half step" click_at "Browser fold edge $row"
  expect_fold "$row" "$first" "a click before the arrow: $row $first once"
  ui_expect_new "Browser fold click $row" "by its fold control"
  ui_sync
  if [ "$first" = expanded ]; then
    ui_place_valid "Browser ${CHILD[$row]}" || ui_fail "${CHILD[$row]} is not in sight"
  else
    ui_place_valid "Browser ${CHILD[$row]}" && ui_fail "${CHILD[$row]} is still in sight"
  fi
  ui_mark
  ui_step "click $row's arrow"           click_at "Browser arrow $row"
  expect_fold "$row" "$second" "a click on the arrow: $row $second once"
  new_lines | grep -q "^Browser selected: " && ui_fail "the fold clicks changed the selection"
  [ "$(grep "^Browser selected: " "$UI_LOG" | tail -1)" = "$selected" ] || ui_fail "the selection changed"
  echo "ok   the selection stayed"
}

# start CHROME [SPACING]: the app in a layout (docked, floating) at a row
# spacing (compact, standard, comfortable), the design open and fitted.
start() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[browser]\nrowSpacing=%s\n' "${2:-standard}" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --chrome="$1" --open "$FILE"
  ui_step "fit (F6)"                     ui_key F6
  ui_expect_log "Browser Root/Sketches at" "the browser lists the root's rows"
  ui_sync
  ui_expect_log "Browser row spacing ${2:-standard}: rows " "the rows at ${2:-standard} spacing"
  open_parents
}

ui_start_display

for chrome in docked floating; do
  echo "=== $chrome, standard row spacing (scale $UI_SCALE)"
  start "$chrome"

  echo "--- A nested component, a folder and a feature's row"
  for row in "${BRANCHES[@]}"; do
    ui_place_valid "Browser fold edge $row" || ui_fail "$row has no fold control in sight"
    check_area "$row"
    check_branch "$row"
  done
  # The top row's control is clipped at the view's edge (no room before
  # its step); it still folds.
  ui_place_valid "Browser arrow Root" || ui_fail "the top row has no arrow"

  echo "--- A leaf row has no fold control"
  ensure_open "Root/Bodies"
  ui_place_valid "Browser $LEAF" || ui_fail "$LEAF is not in sight"
  grep -qF "Browser fold edge $LEAF at" "$UI_LOG" && ui_fail "$LEAF has a fold control"
  grep -qF "Browser arrow $LEAF at" "$UI_LOG" && ui_fail "$LEAF has an arrow"
  echo "ok   $LEAF has neither an arrow nor a fold control"
  ui_mark
  # Its eye begins the row; the step before it is where a branch's arrow is.
  ui_step "click before $LEAF's eye"      click_at "Browser eye $LEAF" -17
  ui_expect_new "Browser selected: $LEAF" "the click selects the leaf row"
  expect_no_fold "and folds nothing"
  new_lines | grep -q "^Browser fold click " && ui_fail "a fold control took the click"

  echo "--- Names select, also with Ctrl"
  ui_mark
  ui_step "click Bodies' name"           click_at "Browser Root/Bodies"
  ui_expect_new "Browser selected: Root/Bodies" "the click on the name selects the row"
  ui_mark
  ui_step "Ctrl+click Sketch1's name"    xdotool mousemove $(ui_logged_at "Browser Root/Sketches/Sketch1") \
    keydown ctrl click 1 keyup ctrl
  ui_sync
  line=$(new_lines | grep "^Browser selected: " | tail -1)
  [[ $line == *"Root/Bodies"* && $line == *"Root/Sketches/Sketch1"* ]] ||
    ui_fail "Ctrl+click did not add Sketch1 to the selection: ${line:-nothing logged}"
  echo "ok   Ctrl+click adds the row: $line"
  expect_no_fold "the clicks on names fold nothing"

  echo "--- The context menu's Expand and Collapse"
  ui_mark
  ui_step "right-click $LEAF"             click_at "Browser $LEAF" 0 3
  ui_expect_new "Context menu: " "the leaf row's menu opened"
  menu=$(grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/.*Context menu: //')
  [[ "| $menu |" == *"| Expand |"* || "| $menu |" == *"| Collapse |"* ]] &&
    ui_fail "the leaf row's menu has Expand or Collapse: $menu"
  echo "ok   the leaf row's menu has neither Expand nor Collapse"
  ui_step "close it (Esc)"               ui_key Escape
  for row in "Root/Bodies" "Root/Bodies"; do
    if is_open "$row"; then entry=Collapse what=collapsed; else entry=Expand what=expanded; fi
    ui_mark
    ui_step "right-click $row"           click_at "Browser $row" 0 3
    ui_expect_new "Context menu: " "$row's menu opened"
    menu=$(grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/.*Context menu: //')
    [[ $menu == *"| $entry | Collapse All" ]] || ui_fail "$row's menu does not end with $entry, Collapse All: $menu"
    ui_step "choose $entry"              ui_menu_choose "$entry"
    expect_fold "$row" "$what" "$entry folds or opens $row alone"
  done

  echo "--- + and - in the focused Browser, and the arrow keys"
  row="Root/Sketches/Sketch1"
  ui_mark
  ui_step "click Sketch1's name"         click_at "Browser $row"
  ui_expect_new "Browser selected: $row" "Sketch1 is the current row"
  sleep 0.5 # not a double-click with the next click
  if is_open "$row"; then
    ui_mark
    ui_step "press -"                    ui_key minus
    expect_fold "$row" collapsed "- folds the current row"
  fi
  ui_mark
  ui_step "press + (Shift+=)"            ui_key plus
  expect_fold "$row" expanded "+ opens it"
  ui_mark
  ui_step "press the keypad's -"         ui_key KP_Subtract
  expect_fold "$row" collapsed "the keypad's - folds it"
  ui_mark
  ui_step "press the keypad's +"         ui_key KP_Add
  expect_fold "$row" expanded "the keypad's + opens it"
  ui_mark
  ui_step "press + again"                ui_key plus
  expect_no_fold "+ on an open row changes nothing"
  ui_mark
  ui_step "press Left"                   ui_key Left
  expect_fold "$row" collapsed "Left still folds it"
  ui_mark
  ui_step "press Right"                  ui_key Right
  expect_fold "$row" expanded "Right still opens it"

  echo "--- A double-click on a feature's row still edits it"
  ui_step "click Extrude1's row"         click_at "Browser Root/Sketches/Sketch1/Extrude1"
  sleep 1 # selected and current: the double-click's first click could rename
  ui_double_click_expect "Browser Root/Sketches/Sketch1/Extrude1" "Editing F2 with Extrude" \
    "a double-click on the row edits the feature"
  expect_no_fold "and folds nothing"
  ui_mark
  ui_step "cancel (Esc)"                 ui_key Escape
  ui_expect_new "Command Extrude cancelled" "the edit cancelled"

  echo "--- + and - typed into a rename, and in the 3D view"
  ensure_open "Root/Bodies"
  ui_mark
  ui_step "click Body1's name"           click_at "Browser $LEAF"
  ui_expect_new "Browser selected: $LEAF" "Body1 is the current row"
  ui_mark
  ui_step "F2"                           ui_key F2
  ui_expect_new "Renaming $LEAF" "Body1 is renamed in place"
  ui_step "type Plate+1-2, Enter"        ui_key ctrl+a
  xdotool type --delay 40 "Plate+1-2"
  ui_key Return
  ui_expect_new "Renamed Body1 to Plate+1-2" "+ and - are characters of the name"
  expect_no_fold "they fold nothing while the name is edited"
  ui_step "click the 3D view"            ui_view_click 60 40
  ui_sync
  ui_mark
  ui_step "press - and + in the view"    ui_key minus plus KP_Subtract KP_Add
  expect_no_fold "+ and - in the 3D view fold nothing in the Browser"

  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app

  for spacing in compact comfortable; do
    echo "=== $chrome, $spacing row spacing (scale $UI_SCALE)"
    start "$chrome" "$spacing"
    for row in "Root/Bodies" "Root/Sketches/Sketch1"; do
      check_area "$row"
      if is_open "$row"; then what=collapsed; else what=expanded; fi
      ui_mark
      ui_step "click $row's added half step" click_at "Browser fold edge $row"
      expect_fold "$row" "$what" "a click before the arrow: $row $what once"
    done
    ui_stop_app
  done
done

ui_finish "UI browser fold test (scale $UI_SCALE)"

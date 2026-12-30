#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ActivationFollow.hpp app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp app/browser/BrowserPreferences.cpp
# check-all sources: app/MainWindowActivate.cpp app/MainWindow.cpp app/framework/CommandSession.cpp tools/cli
# Component activation action (mitcad#3417, mitcad#3628) through the real UI,
# in the Docked and the Floating layout, with Preferences > Assembly >
# Component activation action at "Collapse previous, expand target" (saved
# before the start), on a design with two sibling components (Base:1 and
# Lid:1, each with a block) and the root active when it opens:
#   - A click on Base's Activate radio button activates Base: the root's
#     other branches fold (Lid's), Base's branch opens to its body's row.
#   - A click on the active component's own radio button changes nothing.
#   - A click on Lid's radio button: Base's branch folds, Lid's opens.
#   - Undo and Redo of that activation fold and open the branches back and
#     forth (Undo: Lid folds, Base opens; Redo: Base folds, Lid opens).
#   - Base active again, Fillet on an edge of Lid's block activates Lid
#     (a pick, mitcad#1634): Base's branch folds, Lid's opens. The panel's
#     own Undo (Ctrl+Z while the panel is open) and its Cancel (Esc) fold
#     and open nothing, and the activation stays; the window's Undo after
#     it, then Redo, fold and open the branches as above.
# Each switch logs "Browser activation action collapse-previous-expand-
# target: <previous row> to <target row>, <n> folded, <m> opened" once;
# a branch is open when its first row in it is in sight and folded when
# the component's row is in sight and that row is not.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-activation-action-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-browser-activation-action.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/activation.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ACTION=collapse-previous-expand-target

# Base:1 (C1) with a 30 x 20 x 10 block (sketch F1, body Base F2.b0) at
# the origin, Lid:1 (C2) placed 50 mm along X with the same block (sketch
# F3, body Lid F4.b0); the root active.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "create_component", "name": "Base"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Lid", "transform": {"translation": [50, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

BASE="Root/Base:1"
LID="Root/Lid:1"

# new_lines: the lines logged since the mark.
new_lines() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# actions_since_mark: the action's lines since the mark, one a line.
actions_since_mark() { new_lines | grep -E '^Browser activation action ' || true; }

# expect_action PREVIOUS TARGET description [any]: since the mark the
# action folded and opened the branches once, from PREVIOUS's row to
# TARGET's, folding and opening rows (with `any`: whatever the rows were,
# the first switch after the design opened with its rows' own states).
expect_action() {
  local lines count
  ui_expect_new "Browser activation action $ACTION: $1 to $2, " "$3"
  ui_sync
  lines=$(actions_since_mark)
  count=$(grep -c . <<< "$lines")
  [ "$count" = 1 ] || ui_fail "$3: the action applied $count times since the mark: $lines"
  if [ "${4:-}" != any ]; then
    [[ $lines =~ ,\ [1-9][0-9]*\ folded,\ [1-9][0-9]*\ opened$ ]] ||
      ui_fail "$3: nothing folded or nothing opened: $lines"
  fi
  echo "ok   once: $lines"
}

# expect_no_action description: no fold or opening by the action since the
# mark.
expect_no_action() {
  local lines
  ui_sync
  lines=$(actions_since_mark)
  [ -z "$lines" ] || ui_fail "$1: $lines"
  echo "ok   $1"
}

# The bodies' rows: each component's only body takes the component's
# name (Base's body Base, Lid's body Lid, mitcad#5791).
declare -A BODY=(["$BASE"]="$BASE/Bodies/Base" ["$LID"]="$LID/Bodies/Lid")

# expect_open COMPONENT: its branch open down to its body's row, which is
# in sight (scrolled to when the rows are longer than the view).
expect_open() {
  local row=${BODY[$1]}
  ui_sync
  ui_browser_reveal "Browser $row"
  ui_place_valid "Browser $row" || ui_fail "$1's branch is not open down to its body's row ($row)"
  echo "ok   $1's branch is open down to $row"
}

# expect_folded COMPONENT: its row in sight, the first row under it not.
expect_folded() {
  ui_sync
  ui_browser_reveal "Browser $1"
  ui_place_valid "Browser $1" || ui_fail "$1's row is not in sight"
  ui_place_valid "Browser $1/Bodies" && ui_fail "$1's branch is still open"
  echo "ok   $1's branch is folded"
}

ui_start_display

for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[browser]\ncomponentActivationAction=%s\n' "$ACTION" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --chrome="$chrome" --open "$FILE"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Browser $BASE at" "the Browser lists Base"
  ui_expect_log "Browser $LID at" "and Lid"

  echo "--- Browser clicks"
  ui_mark
  ui_step "click Base's Activate"          ui_click_logged "Browser radio $BASE"
  ui_expect_new "Activated Base" "Base is active"
  expect_action Root "$BASE" "the root's other branches fold, Base's opens" any
  expect_open "$BASE"
  expect_folded "$LID"

  ui_mark
  ui_step "click Base's Activate again"    ui_click_logged "Browser radio $BASE"
  grep -q "^Activated " < <(new_lines) && ui_fail "a click on the active component's radio button activated it again"
  expect_no_action "a click on the active component's radio button folds and opens nothing"

  ui_mark
  ui_step "click Lid's Activate"           ui_click_logged "Browser radio $LID"
  ui_expect_new "Activated Lid" "Lid is active"
  expect_action "$BASE" "$LID" "Base's branch folds, Lid's opens"
  expect_open "$LID"
  expect_folded "$BASE"

  echo "--- Undo and Redo of the click's activation"
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_expect_new "Undo: Activate Lid" "Undo takes back Lid's activation"
  expect_action "$LID" "$BASE" "Undo: Lid's branch folds, Base's opens"
  expect_open "$BASE"
  expect_folded "$LID"
  ui_mark
  ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
  ui_expect_new "Redo: Activate Lid" "Redo activates Lid again"
  expect_action "$BASE" "$LID" "Redo: Base's branch folds, Lid's opens"
  expect_open "$LID"
  expect_folded "$BASE"

  echo "--- A pick activates Lid; the panel's own Undo and Cancel fold nothing"
  ui_mark
  ui_step "click Base's Activate"          ui_click_logged "Browser radio $BASE"
  ui_expect_new "Activated Base" "Base is active again"
  expect_action "$LID" "$BASE" "Lid's branch folds, Base's opens"
  ui_mark
  ui_step "Fillet (command search)"        ui_command "Fillet"
  ui_expect_new "Pick places:" "Fillet waits for its edges"
  ui_mark
  ui_step "pick an edge of Lid's block"    ui_click_pick "edge F4.b0/E"
  ui_expect_new "Activated Lid for Fillet (picked edge " "the pick activates Lid"
  # (The rows are checked after the panel closes: the Browser may give the
  # panel its room meanwhile.)
  expect_action "$BASE" "$LID" "the pick's activation: Base's branch folds, Lid's opens"
  ui_wait_idle
  ui_mark
  ui_step "the panel's Undo (Ctrl+Z)"      ui_key ctrl+z
  grep -q "^Undo: " < <(new_lines) && ui_fail "Ctrl+Z in the panel undid a step of the design"
  expect_no_action "the panel's own Undo folds and opens nothing"
  ui_step "cancel Fillet (Esc)"            ui_key Escape
  ui_expect_new "Command Fillet cancelled" "Fillet cancelled"
  ui_wait_idle
  expect_no_action "the panel's Cancel folds and opens nothing"
  expect_open "$LID"
  expect_folded "$BASE"

  echo "--- Undo and Redo of the pick's activation"
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_expect_new "Undo: Activate Lid" "the activation stayed after Cancel and Undo takes it back"
  expect_action "$LID" "$BASE" "Undo: Lid's branch folds, Base's opens"
  expect_open "$BASE"
  expect_folded "$LID"
  ui_mark
  ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
  ui_expect_new "Redo: Activate Lid" "Redo activates Lid again"
  expect_action "$BASE" "$LID" "Redo: Base's branch folds, Lid's opens"
  expect_open "$LID"
  expect_folded "$BASE"

  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app
done

ui_finish "UI Browser component activation action"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/ModifyCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/model-commands/src/document/body_clone.rs core/model-api/src/body_clone.rs
# Clone Body (mitcad#3834, GitHub mitcad/Mitcad#1330) through the real UI,
# on a design that mitcad-cli makes: Part:1 (O1, C1) with its body Part
# (F2.b0, named as its component, mitcad#5791); in the root Body1 (F4.b0)
# with two moves after it (F5, F6). The design allows a hybrid assembly,
# so that no question is asked.
#   - The marker one step back (before the second move), Body1 selected:
#     Clone Body from Solid › Modify; one undo step that undo and redo take
#     back and give again; the clone's component Body2:1 in the root.
#   - Show in Timeline Only on Body1's row: the shared steps, the copy and
#     Body1's own move; Show All in Timeline clears it.
#   - Saved and opened again: the components and the copy steps kept;
#     Show in Timeline Only on the clone's row: the shared steps, the copy
#     and the step that made its component.
#   - Part active: Clone Body on Part's body puts the clone's component
#     inside Part.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-clone-body-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-clone-body.XXXXXX") || exit 2
FILE=$WORK/clone.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# expect_file expression expected description: a Python expression on the
# saved design file (doc).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$FILE" "$1") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

# choose_clone_body: Clone Body from the Solid › Modify menu, by a click on
# its row, left of the row's ⋮ (logged as the menu shows). The menu's
# Mesh submenu holds entries of its own, which a count of Down keys over
# the logged menu line takes for rows of the menu (it then wrapped to
# Shell).
choose_clone_body() {
  local at x y
  ui_mark
  ui_click_logged "Ribbon SOLID/MODIFY"
  ui_expect_new "Ribbon menu dots SOLID/MODIFY solid.clone_body at" "Clone Body in the Modify menu"
  at=$(ui_logged_at "Ribbon menu dots SOLID/MODIFY solid.clone_body") || ui_failed_within "$at"
  read -r x y <<< "$at"
  xdotool mousemove $((x - 60 * UI_SCALE)) "$y" click 1
}

# clone_selected body-row source-uid: the body's row selected, Clone Body
# from Solid › Modify, OK.
clone_selected() {
  ui_mark
  ui_step "select the body"              ui_click_logged "$1"
  ui_step "Clone Body (Solid › Modify)"  choose_clone_body
  ui_expect_new "Command Clone Body started" "Clone Body started"
  ui_step "OK (Enter)"                   ui_key Return
  ui_expect_new "Cloned $2" "the body cloned"
  ui_expect_new "Done Clone Body" "the panel closed"
}

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "set_hybrid_assembly"},
  {"cmd": "create_component", "name": "Part"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "move", "bodies": ["F4.b0"],
    "transform": {"type": "translate_xyz", "x": 5, "y": 0, "z": 0}}},
  {"cmd": "add_feature", "def": {"type": "move", "bodies": ["F4.b0"],
    "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 20}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Bodies/Body1 at" "Body1 in the root"
ui_expect_log "Browser Root/Part:1/Bodies/Part at" "Part's body in Part:1"

echo "--- Clone Body at a step inside the timeline"
ui_mark
ui_step "step back"                      ui_click_logged "Timeline button back"
ui_expect_new "Marker at 5 of 6" "the marker before the second move"
clone_selected "Browser Root/Bodies/Body1" F4.b0
ui_expect_log "Browser radio Root/Body2:1" "the clone's component in the root"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Clone Body1" "one undo step takes the clone back"
ui_mark
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_expect_new "Redo: Clone Body1" "redo gives it again"

echo "--- Show in Timeline Only on the source's row"
ui_mark
ui_step "right-click Body1"              ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "choose Show in Timeline Only"   ui_menu_choose "Show in Timeline Only"
# Sketch2, Extrude2, the first move, the copy and the second move.
ui_expect_new "Timeline filter: Steps of Body1: 5 of 8 features" "Body1's own steps"
ui_expect_none -E "^Timeline filter saved" "a body's filter is not saved"
ui_mark
ui_step "right-click Body1"              ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "choose Show All in Timeline"    ui_menu_choose "Show All in Timeline"
ui_expect_new "Timeline filter: all components" "every feature shown again"

echo "--- Saved and opened again"
save
expect_file '[c["name"] for c in doc["components"]]' "['Part', 'Body2']" "the clone's component kept"
expect_file '[o["parent"] for o in doc["occurrences"]]' "['C0', 'C0']" "both occurrences in the root"
ui_stop_app
# (The app started again writes a log of its own: the whole of it counts.)
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Body2:1/Bodies/Body2 at" "the clone in its component"
ui_mark
ui_step "right-click the clone"          ui_click_logged "Browser Root/Body2:1/Bodies/Body2" 3
ui_step "choose Show in Timeline Only"   ui_menu_choose "Show in Timeline Only"
# Sketch2, Extrude2, the first move, the copy and Component from Bodies.
ui_expect_new "Timeline filter: Steps of Body2: 5 of 8 features" "the clone's own steps"
ui_mark
ui_step "open the filter"                ui_click_logged "Timeline button filter"
ui_expect_new "Context menu: All Components | Active Component | Steps of Body2 |" \
  "the body's filter in the filter's menu"
ui_step "choose All Components"          ui_menu_choose "All Components"
ui_expect_new "Timeline filter: all components" "every feature shown again"

echo "--- Clone Body in a nested active component"
ui_mark
ui_step "activate Part (radio)"          ui_click_logged "Browser radio Root/Part:1"
ui_expect_new "Activated Part" "Part is active"
clone_selected "Browser Root/Part:1/Bodies/Part" F2.b0
ui_expect_log "Browser radio Root/Part:1/Body3:1" "the clone's component inside Part"
save
expect_file '[o["parent"] for o in doc["occurrences"]]' "['C0', 'C0', 'C1']" "its occurrence placed in Part"

ui_finish "UI Clone Body test"

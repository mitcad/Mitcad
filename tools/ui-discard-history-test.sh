#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DiscardHistory.cpp app/browser/BrowserController.cpp
# check-all sources: core/model-commands/src/document/discard_history.rs core/model-api/src/discard_history.rs
# check-all sources: core/model-commands/src/document/discard_history/outside.rs
# check-all sources: core/model-commands/src/document/discard_history/cut_scopes.rs
# check-all sources: core/model-commands/src/document/discard_history/readers.rs
# check-all sources: core/model-commands/src/document/discard_history/places.rs
# Discard History (mitcad#3720) through the real UI, on a design that
# mitcad-cli makes: a box of the root, Part:1 holding a construction plane
# and a box of its own, and Frame:1 with a part that a joint puts on the top
# of Frame's box, which is made higher afterwards.
#   1. Floating: the root's browser row has Discard History…; its
#      confirmation lists the root's box in words; Escape cancels.
#   2. Docked: Part:1's row has it; the confirmation lists in words what
#      is lost (one feature and one construction plane); Cancel (Escape)
#      changes nothing; asked again, the default button (Enter) discards
#      the history: one body without history.
#   3. Frame:1 can only be flattened (mitcad#7786): the confirmation opens
#      with why; Enter does nothing until Flatten is checked (Space).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-discard-history-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-discard-history.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/bench.mitcad

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 5, "width": 5, "height": 5, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Part", "transform": {"translation": [50, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 5}}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "create_component", "name": "Frame", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Pin", "transform": {"translation": [0, 30, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 5, "width": 5, "height": 5, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C2"},
  {"cmd": "add_feature", "def": {"type": "joint", "kind": "rigid",
    "a": {"occurrence": "O3", "geometry": {"body": "F5.b0", "face": "F5:bottom"}},
    "b": {"occurrence": "", "geometry": {"body": "F4.b0", "face": "F4:top"}}}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 15, "operation": "join", "participants": ["F4.b0"]}},
  {"cmd": "activate_component", "component": "C0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ENTRY="Discard History…"
# The last "Context menu: ..." line's entries, " | " between them.
menu_line() { grep -F "Context menu: " "$UI_LOG" | tail -1 | sed "s/.*Context menu: //"; }
has() {
  [[ "| $(menu_line | sed 's/…/.../g') |" == *"| ${1//…/...} |"* ]] || ui_fail "'$1' is not in the context menu: $(menu_line)"
  echo "ok   the context menu has $1"
}
# row_menu ROW: the context menu of a browser row ("Browser Root/...").
row_menu() {
  ui_focus_main
  ui_mark
  ui_step "right-click $1"                 ui_click_logged "$1" 3
  ui_expect_new "Context menu: " "the menu of $1 opened"
}

echo "--- 1. Floating: the root's history; Escape cancels"
ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs --chrome=floating
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/Part:1 at" "the browser lists Part:1"
row_menu "Browser Root"
has "$ENTRY"
ui_mark
ui_step "choose Discard History…"         ui_menu_choose "$ENTRY"
ui_expect_new "? Removed: features (1). Bodies without history: made now (1), kept as they are (0)." \
  "the root's confirmation lists its own box"
ui_focus_dialog '^Discard History$'
ui_step "Escape (Cancel)"                  ui_key Escape
ui_focus_main
ui_expect_new " cancelled" "the root's Discard History cancelled"
ui_stop_app

echo "--- 2. Docked: Part:1's history; Cancel changes nothing, Enter discards it"
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/Part:1 at" "the browser lists Part:1"
row_menu "Browser Root/Part:1"
has "$ENTRY"
ui_mark
ui_step "choose Discard History…"         ui_menu_choose "$ENTRY"
ui_expect_new "Discard History of Part? Removed: features (1) and construction planes, axes and points (1)." \
  "the confirmation lists the box and the plane"
ui_focus_dialog '^Discard History$'
ui_step "Escape (Cancel)"                  ui_key Escape
ui_focus_main
ui_expect_new "Discard History of Part cancelled" "cancelled"
! grep -qF "Discarded the history" "$UI_LOG" || ui_fail "a cancelled Discard History changed the design"
echo "ok   nothing changed when cancelled"
ui_step "Escape (clear the selection)"     ui_key Escape

row_menu "Browser Root/Part:1"
ui_mark
ui_step "choose Discard History…"         ui_menu_choose "$ENTRY"
ui_focus_dialog '^Discard History$'
ui_step "Discard History (Enter)"          ui_key Return
ui_focus_main
ui_expect_new "Discarded the history of Part: 1 new and 0 kept bodies without history" \
  "the box is a body without history" 30

echo "--- 3. Docked: Frame:1's joint is on a face that changed; only Flatten"
row_menu "Browser Root/Frame:1"
ui_mark
ui_step "choose Discard History…"         ui_menu_choose "$ENTRY"
ui_expect_new "Discard History of Frame only with Flatten: " "the confirmation opens with why"
ui_focus_dialog '^Discard History$'
ui_step "Enter does nothing"               ui_key Return
ui_step "Flatten (Space)"                  ui_key space
! grep -qF "Discarded the history of Frame" "$UI_LOG" || ui_fail "discarded without Flatten"
ui_step "Discard History (Enter)"          ui_key Return
ui_focus_main
ui_expect_new "Discarded the history of Frame (flattened): 2 new and 0 kept bodies without history" \
  "the box and the part are bodies without history" 30

ui_finish "UI discard history"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/browser app/MainWindowContextMenu.cpp core/model tools/cli
# 100 % infill set in Property Sets on a body in a nested occurrence
# (mitcad#7761), Part:1 in Assembly:1, whose own pattern Gyroid does not work
# at 100 %. The pattern in effect is the occurrence's, so the message names
# Gyroid and a pattern that works there is left alone:
#   1. Own settings of the body: 100 % sets Rectilinear on the body with it,
#      one undo takes both back.
#   2. Add... on the level of the occurrence: 100 % sets Rectilinear there.
#   3. Add... on the body: Rectilinear of the occurrence works, nothing is
#      set beside the 100 %. One undo each takes 3 and 2 back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-property-sets-nested-infill-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-property-sets-nested-infill.XXXXXX)
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/nested.mitcad
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library

# Assembly:1 (O1) holding Part:1 (O2) with the body Pin (F1.b0).
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Assembly"},
  {"cmd": "create_component", "name": "Part"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Pin"},
  {"cmd": "set_property", "owner": "O2", "set": "Print Process", "key": "fill_pattern", "value": "gyroid"},
  {"cmd": "activate_component", "component": "Root"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

PATTERN="Property sets row: print Print Process/fill_pattern"
DENSITY="Property sets row: print Print Process/fill_density"
NOTE="note: Rectilinear is now the sparse infill pattern: Gyroid does not work at 100 % infill."

# add_full_infill [occurrence]: Add... with the set, the key and 100, on the
# level the dialog offers first (the body) or on the one after it. The
# keyboard starts in Key; Set and Level are before it, Type and Value after.
add_full_infill() {
  ui_focus_dialog '^Property Sets of '
  ui_mark
  ui_step "Add..."                         ui_click_logged "Property sets add"
  ui_expect_new "Add Property dialog opened" "Add Property opened"
  ui_focus_dialog '^Add Property$'
  xdotool type --delay 40 "fill_density"
  ui_key shift+Tab ctrl+a
  xdotool type --delay 40 "Print Process"
  ui_key shift+Tab
  [ "${1:-}" != occurrence ] || ui_key Down
  ui_key Tab Tab Tab Tab
  xdotool type --delay 40 "100"
  ui_key Return
  ui_expect_new "Added property Print Process/fill_density" "100 % added"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Browser Root/Assembly:1/Part:1/Bodies/Pin at" "the body in Assembly:1/Part:1"

echo "--- 1. Own settings of the body: the occurrence's Gyroid is the pattern in effect"
ui_mark
ui_step "right-click Pin"                  ui_click_logged "Browser Root/Assembly:1/Part:1/Bodies/Pin" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."          ui_menu_choose "Property Sets..."
ui_expect_new "Property Sets opened for F1.b0, O1/O2" "the body in its occurrence"
ui_expect_new "$PATTERN = Gyroid (occurrence Part:1)" "prints in the occurrence's pattern"
ui_focus_dialog '^Property Sets of '
# The print rows are below the levels: the type-ahead brings the pencil
# into view. Typed afresh when a key came too late for one search
# (mitcad#2189).
for _ in 1 2 3; do
  ui_type_ahead "Own settings"
  ui_sync
  grep -qF "Property sets print Print Process/own_settings edit at " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && break
done
ui_expect_new "Property sets print Print Process/own_settings edit at " "Own settings in sight"
ui_mark
ui_step "Own settings' pencil"             ui_click_logged "Property sets print Print Process/own_settings edit"
ui_expect_new "Own settings opened: Pin · Own settings" "the body's own settings"
ui_expect_new "Own settings search at" "the form's search"
ui_focus_dialog ' Own settings$'
ui_mark
ui_step "search 'sparse infill'"           ui_click_logged "Own settings search"
xdotool type --delay 40 "sparse infill"
ui_sync
ui_expect_new "Own settings field fill_density at" "the search finds the density"
ui_mark
ui_step "the density: 100"                 ui_click_logged "Own settings field fill_density"
ui_key ctrl+a
xdotool type --delay 40 "100"
ui_key Return
ui_expect_new "Own setting F1.b0 fill_density = 100 %" "100 % typed"
ui_expect_new "Own settings $NOTE" "the message names the occurrence's pattern"
ui_expect_new "$PATTERN = Rectilinear (body Pin)" "Rectilinear on the body"
ui_focus_main
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "$PATTERN = Gyroid (occurrence Part:1)" "one undo takes both back"
ui_expect_none "$DENSITY = " "no density either"
ui_focus_dialog ' Own settings$'
ui_step "close"                            ui_click_logged "Own settings close"

echo "--- 2. Add... on the level of the nested occurrence"
add_full_infill occurrence
ui_expect_new "Property sets $NOTE" "the window says what was set with it"
ui_expect_new "$DENSITY = 100 % (occurrence Part:1)" "100 % on the occurrence"
ui_expect_new "$PATTERN = Rectilinear (occurrence Part:1)" "Rectilinear on the same level"

echo "--- 3. Add... on the body: the occurrence's Rectilinear works and stays"
add_full_infill
ui_expect_new "$DENSITY = 100 % (body Pin)" "100 % on the body"
ui_expect_new "$PATTERN = Rectilinear (occurrence Part:1)" "the pattern is still the occurrence's"
ui_sync
ui_expect_none "Property sets note: " "nothing is set beside it"
ui_focus_main
ui_mark
ui_step "undo the body's"                  ui_key ctrl+z
ui_expect_new "$DENSITY = 100 % (occurrence Part:1)" "the occurrence's density again"
ui_mark
ui_step "undo the occurrence's"            ui_key ctrl+z
ui_expect_new "$PATTERN = Gyroid (occurrence Part:1)" "one undo takes 100 % and Rectilinear back"
ui_expect_none "$DENSITY = " "no density either"

ui_finish "UI Property Sets: 100 % infill on a body in a nested occurrence"

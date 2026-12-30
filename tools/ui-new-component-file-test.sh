#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrimitiveCommands.cpp app/files/MainWindowSaveComponent.cpp app/framework/CommandSession.cpp
# check-all sources: app/files/MainWindowEditInPlace.cpp app/browser/DocumentHost.hpp core/model/src/document/save_component.rs
# check-all sources: core/model-api/src/components.rs tools/cli
# New Component's In Its Own File (mitcad#6002) through the real UI, on
# designs that mitcad-cli makes: bench.mitcad, an empty Assembly design, and
# frame.mitcad, a Hybrid design holding the component Bolt.
#   1. bench (Assembly): New Component starts with In Its Own File and
#      Edit in Place checked, Activate hidden. OK asks for the file (Save
#      Design File in the design's folder, Component1 proposed); Enter
#      writes Component1.mitcad, an empty design whose root has the
#      Component policy, and the Browser lists Component1:1, linked; Edit in
#      Place starts on it. Esc finishes it; one Undo takes the new
#      component back, the file stays.
#   2. bench again: In Its Own File cleared, OK makes Component1 inside the
#      design as before, no file asked for.
#   3. frame (Hybrid): New Component starts with In Its Own File cleared
#      and Activate on; OK makes Lid inside the design, no file asked for.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-new-component-file-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-new-component-file.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

printf '%s\n' '[{"cmd": "set_policy", "preset": "assembly"}]' > "$WORK/bench.json"
"$CLI" run "$WORK/bench.json" --save "$WORK/bench.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (bench)"; }
printf '%s\n' '[{"cmd": "create_component", "name": "Bolt", "activate": false}]' > "$WORK/frame.json"
"$CLI" run "$WORK/frame.json" --save "$WORK/frame.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (frame)"; }

# expect_row_hidden input yes|no description: the panel's last layout line
# of New Component's input says it is hidden, or shown.
expect_row_hidden() {
  local line=""
  for _ in $(seq 1 50); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^Panel New Component input $1 at " | tail -1)
    if [ -n "$line" ]; then
      if [ "$2" = yes ]; then
        [[ $line == *" (hidden)" ]] && { echo "ok   $3"; return; }
      else
        [[ $line != *" (hidden)" ]] && { echo "ok   $3"; return; }
      fi
    fi
    sleep 0.2
  done
  ui_fail "$3: '${line:-no layout line of $1}'"
}

# no_file_asked description: since the mark, nothing of In Its Own File.
no_file_asked() {
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "New Component in Its Own File"; then
    ui_fail "$1: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "New Component in Its Own File" | head -1)"
  fi
  echo "ok   $1"
}

ui_start_display
ui_start_app --open "$WORK/bench.mitcad" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6

echo "--- 1. An Assembly design: the component in its own file"
ui_mark
ui_step "new component (search)"           ui_command "New Component"
ui_expect_new "Panel New Component checks: own_file=on, activate=on, edit_in_place=on" \
  "In Its Own File and Edit in Place checked"
expect_row_hidden activate yes "Activate is hidden"
expect_row_hidden edit_in_place no "Edit in Place shows in its place"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_focus_dialog '^Save Design File$'
ui_step "the proposed name (Enter)"        ui_key Return
ui_focus_main
ui_expect_new "New Component in Its Own File: Component1 (" "the component is made"
ui_expect_new " written to $WORK/Component1.mitcad with the part preset and linked" \
  "written under its name in the design's folder, with the Component preset, and linked" 30
ui_expect_new "Done New Component" "the panel closed"
[ -f "$WORK/Component1.mitcad" ] || ui_fail "Component1.mitcad was not written"
python3 -I - "$WORK/Component1.mitcad" << 'EOF' || ui_fail "Component1.mitcad's root has not the Component policy"
import json, sys
def find(value):
    if isinstance(value, dict):
        if "root_policy" in value:
            return value["root_policy"]
        for item in value.values():
            found = find(item)
            if found is not None:
                return found
    elif isinstance(value, list):
        for item in value:
            found = find(item)
            if found is not None:
                return found
    return None
policy = find(json.load(open(sys.argv[1], encoding="utf-8")))
sys.exit(0 if policy is not None and policy.get("components") is False and policy.get("features") is True else 1)
EOF
echo "ok   the new file's root has the Component policy"
# Its row by its colour: Edit in Place shows the component's own rows before
# the browser's card has grown for this one and logged its place.
ui_expect_new ", Root/Component1:1 #" "the browser lists Component1:1"
ui_expect_new "New Component in Its Own File: Edit in Place of C" "Edit in Place is asked for"
ui_expect_new ": Component1.mitcad read, " "Edit in Place of Component1.mitcad started" 30

ui_focus_main
ui_mark
ui_step "Esc (finish Edit in Place)"       ui_key Escape
ui_expect_new "Finish Edit in Place C" "Edit in Place finished" 20
ui_focus_main
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: New Component Component1 in Its Own File" "one Undo takes the new component back"
[ -f "$WORK/Component1.mitcad" ] || ui_fail "Undo removed Component1.mitcad"
echo "ok   the file stays"
# Its inode, time and content: an empty component written once more may give
# the same bytes.
file_state() { stat -c '%i %y' "$WORK/Component1.mitcad" && sha256sum < "$WORK/Component1.mitcad"; }
KEPT=$(file_state)

echo "--- 2. In Its Own File cleared: a component inside the design"
ui_mark
ui_step "new component (search)"           ui_command "New Component"
ui_expect_new "Panel New Component checks: own_file=on" "In Its Own File checked again"
ui_expect_new "Panel New Component input own_file at " "In Its Own File is placed"
ui_step "clear In Its Own File"            ui_click_logged "Panel New Component input own_file"
ui_sync
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Done New Component" "the panel closed without a file" 20
ui_expect_new "Browser Root/Component1:1 at" "the browser lists Component1:1"
no_file_asked "no file asked for, nothing written"
[ "$(file_state)" = "$KEPT" ] || ui_fail "Component1.mitcad was written again: '$(file_state)', before '$KEPT'"
echo "ok   Component1.mitcad is as part 1 left it"

echo "--- 3. A Hybrid design: In Its Own File off by default"
ui_stop_app
ui_start_app --open "$WORK/frame.mitcad" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "new component (search)"           ui_command "New Component"
ui_expect_new "Panel New Component checks: own_file=off, activate=on, edit_in_place=on" \
  "In Its Own File cleared, Activate checked"
expect_row_hidden activate no "Activate shows"
expect_row_hidden edit_in_place yes "Edit in Place is hidden"
ui_step "name it Lid"                      ui_type_in "Panel New Component input name" "Lid"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "New component Lid" "Lid is made"
ui_expect_new "Done New Component" "the panel closed"
ui_expect_new "Browser Root/Lid:1 at" "the browser lists Lid:1"
no_file_asked "no file asked for"
[ -f "$WORK/Lid.mitcad" ] && ui_fail "Lid.mitcad was written"

ui_finish "UI new component in its own file"

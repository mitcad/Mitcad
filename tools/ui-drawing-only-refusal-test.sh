#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/document/policy.rs core/model/src/policy.rs core/model-api/src/policy.rs
# check-all sources: core/model/src/project_policy.rs core/ffi/src/lib.rs app/files/OwnDesignPresets.cpp
# check-all sources: app/files/NewDesignPreset.cpp app/MainWindow.cpp app/main.cpp
# check-all sources: app/framework/CommandSession.cpp app/commands/ConstructCommands.cpp tools/cli
# A Drawing Only design refuses model geometry through the real UI
# (mitcad#5953, follow-up of mitcad#5815), in Floating and Docked. A
# Drawing Only design (schematic.mitcad, made with mitcad-cli) is opened:
#   1. Floating: the user's own presets, saved before Drawing Only was a
#      built-in preset, hold "Sheet parts" and "Drawing": the start keeps
#      both, "Drawing" as "Drawing (own)", says so once in the message
#      band, as information, and saves the list so. Create Sketch is
#      refused with the model's words ("… holds drawings only (its
#      policy) …") in the message band and asks for no plane; Axis
#      Through Two Planes, a feature of construction geometry, is
#      refused with the same words and adds no axis. The design has no
#      unsaved changes then (Save stays disabled); saved with Save As into
#      a file of its own, the file has no feature (no sketch, no body) and
#      is still Drawing Only. Quick New's Drawing Only makes an untitled
#      Drawing Only design, which refuses Create Sketch too.
#   2. Docked: the rename is not said again; Create Sketch and Axis
#      Through Two Planes are refused as in Floating, and the saved file
#      still has no feature.
# The log lines: app/COMMANDS.md, "Drawing Only refusals and renamed own
# presets in the UI".
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-only-refusal-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Quick New asks the preset (Ask every time): not the library's Hybrid
# without the question.
unset MITCAD_DESIGN_PRESET

WORK=$(mktemp -d /tmp/mitcad-ui-drawing-only-refusal.XXXXXX)
FILE=$WORK/schematic.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
CONF=$UI_CONFIG/Mitcad/Mitcad.conf

# The model's refusal (creation_refusal, core/model/src/document/policy.rs)
# after the design's name.
REFUSAL="holds drawings only (its policy): it takes no sketches, features, construction geometry or components."

cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }
}

# expect_file expression expected description [file]: a Python expression
# on the saved design file (doc; schematic.mitcad unless given).
expect_file() {
  local actual file=${4:-$FILE}
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$file" "$1") || ui_fail "$3: cannot read $file"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# new_has text: whether a line since the mark has the text.
new_has() { grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); }

# expect_band level text description: waits (up to 20 s) for the message
# band's line of that level with the text since the mark.
expect_band() {
  for _ in $(seq 1 100); do
    if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "Message band: $1 " | grep -F -- "$2" > /dev/null; then
      echo "ok   $3"
      return
    fi
    sleep 0.2
  done
  ui_fail "$3: no message band $1 with '$2' since the mark"
}

# try_sketch: Create Sketch through the search, refused with the model's
# words in the message band, without asking for a plane.
try_sketch() {
  ui_mark
  ui_step "Create Sketch (search)"           ui_command "Create Sketch"
  ui_expect_new "Create Sketch refused: " "Create Sketch is refused"
  expect_band error "$REFUSAL" "the message band says the design holds drawings only"
  ui_sync
  if new_has "Create Sketch: select a plane" || new_has "Sketch started on"; then
    ui_fail "Create Sketch went on in a Drawing Only design"
  fi
  echo "ok   no sketch started"
  ui_focus_main
}

# try_feature: Axis Through Two Planes through the search on XZ and YZ,
# refused with the model's words (its panel's preview, else OK's), no axis
# added; Esc closes its panel.
try_feature() {
  ui_mark
  ui_step "Axis Through Two Planes (search)" ui_command "Axis Through Two Planes"
  ui_sync
  if ! new_has "$REFUSAL"; then
    ui_expect_log "Datum xz at" "the origin planes are offered"
    ui_step "pick XZ"                        ui_click_logged "Datum xz"
    ui_step "pick YZ"                        ui_click_logged "Datum yz"
    ui_sync
    if ! new_has "$REFUSAL"; then
      ui_step "OK (Enter)"                   ui_key Return
    fi
  fi
  ui_expect_new "$REFUSAL" "Axis Through Two Planes is refused: the design holds drawings only"
  ui_step "close the panel (Esc)"            ui_key Escape
  ui_sync
  if new_has "Added axis"; then
    ui_fail "an axis was added to a Drawing Only design"
  fi
  echo "ok   no axis added"
  ui_focus_main
}

# save_and_check file: the refusals changed nothing, so Save stays
# disabled (no unsaved changes; its last quick access state in the log);
# Save As (Ctrl+Shift+S) writes the design to the file, which has no
# feature and is still Drawing Only.
save_and_check() {
  local state
  state=$(grep -E "^Quick access file\.save (enabled|disabled)" "$UI_LOG" | tail -n 1 || true)
  case "$state" in
    *enabled) ui_fail "the refusals left the design with unsaved changes" ;;
  esac
  echo "ok   no unsaved changes"
  ui_mark
  ui_step "Save As (Ctrl+Shift+S)"           ui_key ctrl+shift+s
  ui_step "type the path, Enter"             ui_type_path "Save As" "$1"
  ui_expect_new "Saved $1" "saved as $(basename "$1")" 20
  expect_file 'len(doc.get("features") or [])' "0" "the design has no sketch or body" "$1"
  expect_file '(doc.get("root_policy") or {}).get("drawing_only")' "True" "the design is still Drawing Only" "$1"
  ui_focus_main
}

echo "--- A Drawing Only design and own presets saved before Drawing Only was built in"
printf '%s\n' '[{"cmd": "set_policy", "preset": "drawing"}]' > "$WORK/schematic.json"
cli run "$WORK/schematic.json" --save "$FILE"
expect_file '(doc.get("root_policy") or {}).get("drawing_only")' "True" "schematic.mitcad is Drawing Only"
mkdir -p "$UI_CONFIG/Mitcad"
# The list as the application saved it (a JSON text; quoted for the INI
# file, its quotes escaped).
printf '[designPolicy]\nownPresets="%s"\n' \
  '[{\"name\":\"Sheet parts\",\"policy\":{\"components\":false}},{\"name\":\"Drawing\",\"policy\":{\"sketches\":false,\"features\":false}}]' \
  >> "$CONF"

ui_start_display

echo "--- 1. Floating: the renamed own preset, Create Sketch and a feature refused"
ui_start_app --chrome=floating --no-native-dialogs --open "$FILE"
ui_expect_log "Own design preset renamed: Drawing is now Drawing (own) (Drawing is a built-in preset)" \
  "the own preset Drawing is kept as Drawing (own)"
ui_expect_log "Own design presets: Sheet parts, Drawing (own)" "the other own preset is kept"
UI_MARK=0
expect_band info "Your own design preset Drawing is now named Drawing (own)" "the message band says it as information"
ui_expect_log "Opened $FILE" "schematic.mitcad is open" 20
ui_expect_log "Browser Root preset: drawing" "its Root row shows Drawing Only"
ui_focus_main
try_sketch
try_feature
save_and_check "$WORK/after-floating.mitcad"
ui_mark
ui_step "Quick New (Ctrl+N)"                 ui_key ctrl+n
ui_focus_dialog '^New Design$'
ui_step "Drawing Only (Alt+D)"               ui_key alt+d
ui_expect_new "New Design preset: drawing (asked)" "Drawing Only chosen"
ui_expect_new "Browser Root preset: drawing" "the new design's Root row shows Drawing Only" 20
ui_focus_main
try_sketch
ui_stop_app
grep -qF "Drawing (own)" "$CONF" || ui_fail "the own presets are not saved under the new name"
grep -qF "Sheet parts" "$CONF" || ui_fail "the other own preset is not saved"
echo "ok   the own presets are saved with the new name"

echo "--- 2. Docked: said once; Create Sketch and a feature refused"
ui_start_app --no-native-dialogs --open "$FILE"
UI_MARK=0 # a new log
ui_expect_log "Opened $FILE" "schematic.mitcad is open" 20
ui_expect_log "Own design presets: Sheet parts, Drawing (own)" "the own presets as saved"
ui_expect_log "Browser Root preset: drawing" "its Root row shows Drawing Only"
ui_focus_main
if grep -qF "Own design preset renamed" "$UI_LOG"; then
  ui_fail "the rename was said again"
fi
echo "ok   the rename is not said again"
try_sketch
try_feature
save_and_check "$WORK/after-docked.mitcad"
ui_stop_app

ui_finish "UI Drawing Only refusal test"

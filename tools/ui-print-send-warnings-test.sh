#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/files app/framework/MessageBand.cpp app/framework/MessageLog.cpp
# check-all sources: core/model core/model-commands core/model-leaves core/model-cam core/model-api core/3mf core/zip tools/cli
# A send's warnings counted on its last line, the details behind it
# (mitcad#4397), through the real UI. The design's print settings were
# imported before their templates were read: its printer keeps a Bambu
# Studio preset's bookkeeping with `include` and one nozzle diameter beside
# two extruders, and one of its two materials keeps AMS drying keys
# (`filament_dev_ams_*`) the other's does not.
#   1. Send to a (fake) Bambu Studio: the last line says what was sent and
#      how many warnings, at the warning level, one line, no raw key and no
#      bookkeeping warning; its details, logged with the send, name the
#      nozzle diameter by its plain name, count the AMS keys, and say in
#      plain words that the print settings are stale and what to do.
#   2. View > Message History: the send's row ends with Details… and opens
#      Send Details with the same lines; Esc closes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-send-warnings-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-print-send-warnings.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/stale.mitcad
# The user's library of materials and profiles in the test's own folder.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
# The app's temporary folder, where 3D Print's files go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR"
ARGS=$WORK/slicer-args.txt

# since_mark: the log's lines since the last ui_mark.
since_mark() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# none_since regex description: no line since the mark matches.
none_since() {
  if since_mark | grep -qE -- "$1"; then
    ui_fail "$2: '$(since_mark | grep -E -- "$1" | head -1)'"
  fi
  echo "ok   $2"
}

# Two components, a box each, one material each; the printer chosen at
# the root, kept as a design imported before the templates were read.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_print_profile", "kind": "printer", "id": "duo", "name": "Duo", "choose": true,
   "values": {"nozzle_diameter": 0.4,
              "printer_settings_id": {"bambu_studio": "Acme Duo 0.4 nozzle"}},
   "slicer": {"bambu_studio": {
     "extruder_type": "[\"Direct Drive\",\"Direct Drive\"]",
     "include": "[\"Acme Duo template start\"]",
     "description": "kept before",
     "setting_id": "GM00"}}},
  {"cmd": "create_material", "id": "ams-pla", "name": "AMS PLA",
   "filament": {"filament_type": "PLA"},
   "slicer": {"bambu_studio": {"filament_id": "GFA00", "setting_id": "GFSA00",
     "filament_dev_ams_drying_ams_limitations": "[\"1\"]",
     "filament_dev_ams_drying_heat_distortion_temperature": "[\"45\"]",
     "filament_dev_ams_drying_temperature": "[\"55\"]"}}},
  {"cmd": "create_material", "id": "plain-petg", "name": "Plain PETG",
   "filament": {"filament_type": "PETG"},
   "slicer": {"bambu_studio": {"filament_id": "GFG00"}}},
  {"cmd": "create_component", "name": "Slot 1"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Slot 2", "transform": [[1, 0, 0, 40], [0, 1, 0, 0], [0, 0, 1, 0]]},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "set_component_material", "component": "Slot 1", "material": "ams-pla"},
  {"cmd": "set_component_material", "component": "Slot 2", "material": "plain-petg"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# A fake Bambu Studio: writes the arguments it was started with; the 3MF
# format remembered.
cat > "$WORK/fake-slicer.sh" << EOF
#!/bin/sh
printf '%s\n' "\$@" > "$ARGS.part"
mv "$ARGS.part" "$ARGS"
EOF
chmod +x "$WORK/fake-slicer.sh"
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[print]\nslicerName=Bambu Studio (fake)\nslicerProgram=%s\nformat=3mf\n' "$WORK/fake-slicer.sh" \
  > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F2.b0 in O2 at" "the boxes are in the view"

echo "--- 1. Send to Bambu Studio: the line counts the warnings, the details name them"
ui_mark
ui_command "Send to Slicer"
ui_expect_new "3D Print delivery: project" "a print project"
rm -f "$ARGS"
ui_mark
ui_step "Send (Enter)"                     ui_key Return
ui_expect_new "3D Print: print settings for bambu_studio, filaments " "Bambu Studio's settings"
ui_expect_new "3D Print last line: Sent 2 bodies to Bambu Studio (fake)." "the last line says what was sent"
last=$(since_mark | grep "^3D Print last line: " | tail -1)
[[ $last =~ \ [0-9]+\ warnings?\.$ ]] || ui_fail "the last line does not count the warnings: $last"
echo "ok   the last line ends with the warnings' count"
# The band shows that line at the warning level, one line, no warnings in it.
ui_expect_new "Message band full: warning ${last#3D Print last line: }" "the band shows it as a warning"
ui_expect_new "3D Print details: " "the details are logged with the send"
# Every raw key and the bookkeeping warning stay out of what is shown.
for raw in filament_dev_ams include setting_id description nozzle_diameter bookkeeping; do
  none_since "^(3D Print (last line|details|warnings)|Message band( full)?): .*$raw" "no '$raw' shown"
done
ui_expect_new "3D Print details: Nozzle diameter: the printer has 2 extruders and the design one nozzle diameter" \
  "a key with a plain name is named by it"
since_mark | grep -E "^3D Print details: 3 setting.*: kept by the materials of only some filament slots" > /dev/null ||
  ui_fail "the AMS keys are not counted: $(since_mark | grep '^3D Print details: ' | tr '\n' '|')"
echo "ok   the keys without a plain name are counted"
ui_expect_new "3D Print details: the print settings were imported before their templates were read" \
  "the stale print settings in plain words"
ui_expect_new "import the printer and its materials again with Import from Slicer…, the first row of Send to Slicer" \
  "with what to do and where"
for _ in $(seq 1 50); do
  [ -f "$ARGS" ] && break
  sleep 0.2
done
[ -f "$ARGS" ] || ui_fail "the slicer was not started"
echo "ok   the slicer got the 3MF"

echo "--- 2. The message history: the send's row opens its details"
sent=$(since_mark | sed -n 's/^3D Print details: //p')
ui_mark
ui_step "Message History (search)"         ui_command "Message History"
ui_expect_new "Message history: " "the history opened"
ui_expect_new ": warning Sent 2 bodies to Bambu Studio (fake)." "the send has its row"
row=$(since_mark | grep -E "^Message history row [0-9]+: warning Sent 2 bodies .* \(details\) at [0-9]+,[0-9]+$" |
  tail -1 | sed 's/ at [0-9]*,[0-9]*$//')
[ -n "$row" ] || ui_fail "the send's row has no details: $(since_mark | grep '^Message history row ' | tr '\n' '|')"
echo "ok   the send's row has its details"
ui_mark
ui_step "click the send's row"             ui_click_logged "$row"
ui_expect_new "Message history: details of entry " "the row opens its details"
ui_expect_new "Message history: closed" "the history closed"
ui_expect_new "Send details opened: " "Send Details opened"
ui_expect_new "Send details: Sent 2 bodies to Bambu Studio (fake)." "its first line is what was sent"
ui_expect_new "Send details: Warnings" "then its warnings"
while IFS= read -r line; do
  since_mark | grep -qxF -- "Send details: $line" || ui_fail "Send Details lacks '$line'"
done <<< "$sent"
echo "ok   every warning of the send is in it"
none_since "^Send details: .*(filament_dev_ams|nozzle_diameter|bookkeeping)" "no raw key in Send Details"
ui_focus_dialog '^Send Details$'
ui_step "close the details (Esc)"          ui_key Escape
ui_expect_new "Send details closed" "Send Details closed"
ui_focus_main

ui_finish "UI print send warnings"

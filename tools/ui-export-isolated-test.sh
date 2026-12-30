#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowFiles.cpp app/files/FileDialogs.cpp app/web/WebBodies.cpp
# check-all sources: app/web/GltfExport.cpp core/model/src/exchange.rs core/model/src/document/display.rs
# check-all sources: core/model-api/src/components.rs tools/cli
# File > Export's Visible bodies with Isolate on (mitcad#4280, GitHub
# mitcad/Mitcad#1437), through the real UI, on a design that mitcad-cli
# makes and saves with the isolation kept, as the reporter's design was
# reopened: Base (F1.b0) and Cover (F3.b0) in the root, Wheel (F2.b0) in
# its own component Wheel:1 (O1), isolated there; nothing selected.
#   1. File > Export to a .3mf file: the type follows the extension, the
#      Bodies row starts with Visible bodies, and the file holds Wheel
#      alone (before the fix: all three bodies).
#   2. File > Export again (3MF remembered): the row says Visible bodies
#      (1), the bodies the view shows (before the fix: 3); cancelled.
#   3. File > Export to a web page: one body, the isolated one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-export-isolated-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-export-isolated.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/wheel.mitcad

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [60, 0],
    "length": 20, "width": 20, "height": 5, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 40],
    "length": 20, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Base"},
  {"cmd": "rename_body", "uid": "F2.b0", "name": "Wheel"},
  {"cmd": "rename_body", "uid": "F3.b0", "name": "Cover"},
  {"cmd": "components_from_bodies", "bodies": ["F2.b0"]},
  {"cmd": "set_isolation", "items": [{"body": "F2.b0", "occurrence": "O1"}]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# file_menu key: the File menu (Alt+F), then an entry's underlined letter.
file_menu() {
  ui_focus_main
  ui_key alt+f
  ui_sync
  ui_key "$1"
}

# export_to path: File > Export, the path typed (its extension chooses the
# type), Enter.
export_to() {
  file_menu e
  ui_type_path "Export" "$1"
  ui_focus_main
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/Wheel:1 at" "the browser lists Wheel:1"

echo "--- 1. A 3MF file of the visible bodies: the isolated body alone"
ui_mark
ui_step "File > Export a 3MF file"         export_to "$WORK/shown.3mf"
ui_expect_new "Export dialog: 3MF for 3D printing (*.3mf) to $WORK/shown.3mf" "the extension chose 3MF"
ui_expect_new "Exported $WORK/shown.3mf: 3mf, 1 body" "one body written, the one Isolate shows" 30
model=$(unzip -p "$WORK/shown.3mf" 3D/3dmodel.model)
grep -qF 'name="Wheel"' <<< "$model" || ui_fail "the 3MF file does not hold Wheel"
for left in Base Cover; do
  grep -qF "name=\"$left\"" <<< "$model" && ui_fail "the 3MF file holds $left, which Isolate leaves out"
done
echo "ok   the 3MF file holds Wheel alone"

echo "--- 2. The Bodies row counts what the view shows"
ui_mark
ui_step "File > Export again"              file_menu e
ui_expect_new ", type 3mf, " "3MF remembered"
ui_expect_new "Export dialog bodies: Visible bodies (1)" "Visible bodies (1), as the view shows"
ui_focus_dialog '^Export$'
ui_step "cancel (Esc)"                     ui_key Escape
ui_focus_main

echo "--- 3. A web page: the isolated body alone"
ui_mark
ui_step "File > Export a web page"         export_to "$WORK/shown.html"
ui_expect_new "Export dialog: Web page (*.html) to $WORK/shown.html" "the extension chose the web page"
ui_expect_new "Exported $WORK/shown.html: html, 1 body(ies), " "the page holds one body" 60

ui_finish "UI export isolated"

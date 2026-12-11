#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/BoardModelFolders.cpp app/files/BoardModelFolders.hpp app/view/ViewController.cpp
# check-all sources: core/pcb/src/models.rs core/model/src/document/board_design.rs core/model/src/document/board_link.rs
# check-all sources: tools/ui-scripts/board-model-folders.mitcad-ui tools/ui-scripts/board-model-folders
# Settings › Assembly's table Circuit boards' 3D model folders (mitcad#3110,
# mitcad#3151) on macOS in Qt, as tools/ui-board-model-folders-test.sh on
# Linux: the shared input script tools/ui-scripts/board-model-folders.mitcad-ui
# adds a row of a folder and a variable with Add…, sees it kept when the
# Settings window opens again and takes it off with Remove; Insert Board of
# a synthetic board finds its footprint's STEP model through the table's
# folder while the row is there and puts a box in its place once it is
# removed.
# Usage: tools/ui-macos-board-model-folders-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-board-model-folders-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
ui_fixture_documents
cli=$2
UI_TIMEOUT=240
# The variable has a folder only through the table.
unset ACME_3DMODELS
export MITCAD_TEST_WORK=$UI_OUT/files
# Closes the Settings window, as in ui-macos-space-mouse-buttons-test.sh.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK/acme-models/Sensor.3dshapes"
fixtures=$here/ui-scripts/board-model-folders
# The footprint's model, a 2 x 1 x 0.6 mm box, made here by mitcad-cli (no
# model files in the repository).
cat > "$MITCAD_TEST_WORK/sensor-model.json" << JSON
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-1, -0.5],
    "length": 2, "width": 1, "height": 0.6, "operation": "new_body"}},
  {"cmd": "export", "path": "$MITCAD_TEST_WORK/acme-models/Sensor.3dshapes/sensor.step"}
]
JSON
cp "$fixtures/sensor.kicad_pcb" "$MITCAD_TEST_WORK/sensor.kicad_pcb" &&
  "$cli" run "$MITCAD_TEST_WORK/sensor-model.json" > "$MITCAD_TEST_WORK/sensor-model.log" 2>&1 ||
  { echo 'FAIL: the synthetic board and its model' >&2; exit 1; }

MITCAD_TEST_INPUT=$here/ui-scripts/board-model-folders.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app board-model-folders --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' "Settings' board model folders: added, kept, removed, and the model followed them"
ui_expect_log '^Preferences: circuit board model folders ACME_3DMODELS=' 'the added row was saved'
ui_expect_log '^Inserted board sensor\.kicad_pcb as sensor: 1 component\(s\), 0 hole\(s\), 0 box\(es\)$' \
  "the model found the footprint's model through the table's folder"
ui_expect_log '^Inserted board sensor\.kicad_pcb as sensor: 1 component\(s\), 0 hole\(s\), 1 box\(es\)$' \
  'with the row removed a box stands for the model again'
ui_expect_no_log 'TestDriver: FAIL' 'no failed board model folders step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt board model folders'

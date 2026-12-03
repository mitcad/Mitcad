#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/BoardModelFolders.cpp app/files/BoardModelFolders.hpp app/view/ViewController.cpp
# check-all sources: core/pcb/src/models.rs core/model/src/document/board_design.rs core/model/src/document/board_link.rs
# check-all sources: tools/ui-scripts/board-model-folders.mitcad-ui tools/ui-scripts/board-model-folders tools/cli
# Preferences › Assembly's table Circuit boards' 3D model folders
# (mitcad#3110, mitcad#3151) through the real UI, the shared input script
# tools/ui-scripts/board-model-folders.mitcad-ui (also run by
# tools/ui-macos-board-model-folders-test.sh): Add… adds a row of a folder
# and a variable, which is kept when Preferences opens again, and Remove
# takes it off; Insert Board of a synthetic board finds its footprint's
# STEP model through the table's folder while the row is there and puts a
# box of its courtyard in its place once it is removed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-board-model-folders-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
root=$(cd "$here/.." && pwd)
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-board-model-folders.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The variable has a folder only through the table.
unset ACME_3DMODELS
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
# Closes Preferences with OK (the default button).
export MITCAD_TEST_PREFERENCES_DONE=Return
fixtures=$here/ui-scripts/board-model-folders
mkdir -p "$work/acme-models/Sensor.3dshapes"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The footprint's model, a 2 x 1 x 0.6 mm box, made here by mitcad-cli (no
# model files in the repository).
cat > "$work/sensor-model.json" << JSON
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-1, -0.5],
    "length": 2, "width": 1, "height": 0.6, "operation": "new_body"}},
  {"cmd": "export", "path": "$work/acme-models/Sensor.3dshapes/sensor.step"}
]
JSON
cp "$fixtures/sensor.kicad_pcb" "$work/sensor.kicad_pcb" &&
  "$cli" run "$work/sensor-model.json" > "$work/sensor-model.log" 2>&1 ||
  { ui_fail 'the synthetic board and its model'; exit 1; }

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/board-model-folders.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'board model folders driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Preferences' board model folders: added, kept, removed, and the model followed them"
ui_expect_log 'Preferences: circuit board model folders ACME_3DMODELS=' 'the added row was saved'
ui_expect_log 'Inserted board sensor.kicad_pcb as sensor: 1 component(s), 0 hole(s), 0 box(es)' \
  "the model found the footprint's model through the table's folder"
ui_expect_log 'Inserted board sensor.kicad_pcb as sensor: 1 component(s), 0 hole(s), 1 box(es)' \
  'with the row removed a box stands for the model again'
ui_finish 'UI board model folders'

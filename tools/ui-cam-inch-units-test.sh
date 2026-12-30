#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamToolEditor.cpp app/cam/CamToolTable.cpp app/cam/CamMachinesDialog.cpp app/cam/CamLengthBox.hpp
# check-all sources: app/cam/CamPlayerDock.cpp app/cam/CamPlayback.cpp app/cam/CamMessages.cpp app/cam/MainWindowCamPlayer.cpp app/cam/NestPartsDialog.cpp
# check-all sources: app/cam/CamStockWords.cpp app/cam/CamMachinesShared.cpp
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamNest.cpp app/framework/LengthUnits.cpp tools/cli
# check-all sources: app/cam/CamUnitTexts.cpp app/cam/CamMessages.cpp app/cam/CamLibrariesDialog.cpp app/cam/CamCuttingDataPage.cpp
# check-all sources: app/cam/MainWindowCamPattern.cpp
# check-all sources: tools/ui-scripts/cam-inch-units.mitcad-ui tools/ui-scripts/cam-inch-units.json
# The CNC dialogs in the design's length unit (mitcad#6456, GitHub
# mitcad/Mitcad#1889; app/COMMANDS.md "CNC dialogs in the design's unit"),
# the input script tools/ui-scripts/cam-inch-units.mitcad-ui on
# tools/ui-scripts/cam-inch-units.json: Edit Tool, Edit Tools, Add Tool,
# Edit Machine, Simulate's player and Nest Parts show and take inches in an
# inch design, the stored values stay in mm, and the same dialogs read as
# before with the design in millimetres. The other texts (mitcad#6458): an
# operation panel's Calculate… note, a pattern's Spacing, the holder details
# and the Cutting Data tab of the Libraries window.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-inch-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-inch-units.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-inch-units.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-inch-units.json" --save "$WORK/cam-inch-units.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-inch-units.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM inch units driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the CNC dialogs in inches, then in millimetres"
# Simulate's comparison beside the player, in millimetres: the words logged,
# with a nonbreaking space between each number and its unit (mitcad#6774).
nbsp=$(printf '\302\240')
words=$(sed -n 's/^.*CAM player words in mm: \(Compared with the part, .*\)$/\1/p' "$UI_LOG" | head -n 1 |
  sed "s/\([0-9]\) mm/\1${nbsp}mm/g")
ui_expect_log "TestDriver: captured millimetreWords = ${words:-(no words logged)} (camPlayerRemaining.text)" \
  "the comparison's numbers and units joined"
ui_finish "UI CAM inch units: the CNC dialogs show and take the design's length unit"

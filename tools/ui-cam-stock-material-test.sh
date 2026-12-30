#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamStockMaterials.cpp app/cam/CuttingGroups.cpp
# check-all sources: app/print/MachiningProperties.cpp app/print/MaterialProperties.cpp app/print/SlicerMaterialRows.cpp
# check-all sources: core/model/src/document/stock_words.rs core/model-cam/src/document/cam/stock_material.rs tools/cli
# check-all sources: tools/ui-scripts/cam-stock-material.mitcad-ui tools/ui-scripts/cam-stock-material.json
# A setup's Stock Material is a material of the design (mitcad#7215,
# app/command-notes/stock-material.md): the input script
# tools/ui-scripts/cam-stock-material.mitcad-ui (it says what it does) on a
# design mitcad-cli makes from tools/ui-scripts/cam-stock-material.json, in
# the Floating and in the Docked layout. Its files stay in
# build/ui-cam-stock-material${UI_PASS_SUFFIX-}, written anew by each run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-stock-material-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
WORK=$ROOT/build/ui-cam-stock-material${UI_PASS_SUFFIX-}
mkdir -p "$WORK"
ui_clear_design_locks "$WORK"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-stock-material.mitcad-ui
# The test's own libraries, empty (nothing here writes into them): MitCad's
# materials and cutting data.
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
"$CLI" run "$here/ui-scripts/cam-stock-material.json" --save "$WORK/cam-stock-material.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --chrome=$chrome --no-mcp --no-native-dialogs --open "$WORK/cam-stock-material.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM stock material driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$chrome: From Body, picked by hand, none and one without cutting values"
done
ui_finish "UI CAM setup: the stock is a material of the design"

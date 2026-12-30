#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp app/cam/MainWindowCam.cpp
# check-all sources: app/print/LibraryPlaceList.cpp app/print/PrintLibrary.cpp core/model-cam/src/document/cam/library_items.rs tools/cli
# check-all sources: tools/ui-scripts/cam-libraries-no-design.mitcad-ui tools/ui-scripts/cam-libraries.json
# The CNC Libraries window without a design (mitcad#7226): the input script
# tools/ui-scripts/cam-libraries-no-design.mitcad-ui on the library that
# mitcad-cli fills from tools/ui-scripts/cam-libraries.json: My library and
# Built-in, a built-in machine copied, hidden and shown again, every tab.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-libraries-no-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-libraries-no-design.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
mkdir -p "$MITCAD_CAM_LIBRARY_DIR"
"$CLI" run "$here/ui-scripts/cam-libraries.json" --save "$WORK/part.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-libraries-no-design.mitcad-ui
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_SETTLE_MS=100
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CNC libraries driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "My library and Built-in in every tab, without a design"
[ -f "$MITCAD_CAM_LIBRARY_DIR/cam/machines/tormach-1100m.json" ] || ui_fail "the built-in machine was not copied"
ui_finish "UI CNC libraries without a design"

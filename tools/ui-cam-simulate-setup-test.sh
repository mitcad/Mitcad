#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamPlayer.cpp app/cam/CamPlayerDock.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: tools/ui-scripts/cam-simulate-setup.mitcad-ui tools/ui-scripts/cam-simulate-setup.json
# The setup Simulate plays (mitcad#7376), the input script
# tools/ui-scripts/cam-simulate-setup.mitcad-ui on a block with two mill
# setups (tools/ui-scripts/cam-simulate-setup.json): the one selected in the
# Browser, whichever was edited last; with none or both selected the one
# chosen in a dialog that comes before Generate and the playback, and whose
# Cancel starts neither; the only setup without a question. In the Floating
# and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-simulate-setup-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-simulate-setup.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-simulate-setup.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-simulate-setup.json" --save "$WORK/pulley.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

# simulate NAME LAYOUT: the script's steps in one layout, on a copy of the
# design of its own.
simulate() {
  local name=$1 files=$WORK/$2
  echo "=== The setup Simulate plays, $name"
  mkdir -p "$files"
  cp "$WORK/pulley.mitcad" "$files/pulley.mitcad"
  export MITCAD_TEST_WORK=$files
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$files/pulley.mitcad"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the CAM simulate setup driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the selected setup played, else the one chosen"
}

simulate "Floating" floating
if ui_layout_part docked; then
  simulate "Docked" docked
fi
ui_finish "UI CAM Simulate: the setup selected in the Browser, else the one chosen"

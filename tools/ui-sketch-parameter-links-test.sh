#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchModel.cpp app/sketch/ShownDimensions.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchItemList.cpp app/sketch/SketchPreferences.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-parameter-links.mitcad-ui tools/ui-scripts/sketch-parameter-links.json
# Sketch dimensions whose value is a parameter's name alone show fx: before
# it (mitcad#7410), through the real UI in the Floating and the Docked
# layout, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-parameter-links.json): one on a user parameter,
# one set by a click on another dimension, one by typing that one's name;
# numbers, also a named one, and the driven one have no fx:. The texts in
# the sketch, in its step list, with Name = value, after Undo and Redo and
# with Show Dimensions. The steps are
# tools/ui-scripts/sketch-parameter-links.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-parameter-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-parameter-links.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-parameter-links.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$CLI" run "$here/ui-scripts/sketch-parameter-links.json" --save "$WORK/links.mitcad" || exit 1
ui_start_display

# layout NAME CHROME: the steps in one layout, on a fresh copy of the
# design.
layout() {
  local name=$1 chrome=$2
  echo "=== Sketch dimensions linked to parameters, $name"
  cp "$WORK/links.mitcad" "$WORK/links-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$WORK/links-$chrome.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: sketch parameter links driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the dimensions linked to a parameter show fx:, the numbers do not"
}

layout "Floating" floating
if ui_layout_part docked; then
  layout "Docked" docked
fi
ui_finish "UI sketch dimensions linked to parameters"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandSessionPreviewPicks.cpp
# check-all sources: app/framework/ParameterPicker.cpp app/MainWindowParameterPicks.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-dimension-insert.mitcad-ui tools/ui-scripts/sketch-dimension-insert.json
# A click on a dimension of the edited sketch puts its parameter's name into
# the value field of a sketch command's panel that has the keyboard
# (mitcad#5999), in the Floating and the Docked layout, the shared input
# script tools/ui-scripts/sketch-dimension-insert.mitcad-ui: Rectangular
# Pattern's Spacing takes the name, the preview and the pattern follow the
# dimension, and Edit Pattern's Spacing takes it the same way. The dimension
# of Offset's own preview is refused with its reason (mitcad#6714).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dimension-insert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-dimension-insert.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-dimension-insert.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-dimension-insert.json" --save "$WORK/insert.mitcad" || exit 1
ui_start_display

# layout NAME CHROME: the steps in one layout, on a fresh copy of the
# design.
layout() {
  local name=$1 chrome=$2
  echo "=== Sketch dimension into a panel's field, $name"
  cp "$WORK/insert.mitcad" "$WORK/insert-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$WORK/insert-$chrome.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: sketch dimension insert driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: a click on the dimension put its name into Spacing, and the pattern follows it"
}

layout "Floating" floating
if ui_layout_part docked; then
  layout "Docked" docked
fi
ui_finish "UI sketch dimension's name into a sketch command panel's field"

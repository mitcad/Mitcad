#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/Command.hpp app/framework/CommandPanel.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-pattern-guide.mitcad-ui tools/ui-scripts/sketch-pattern-guide.json
# The sketch Rectangular Pattern's Guide Curve and Size Increment
# (mitcad#3525, GitHub mitcad/Mitcad#1170) in the Floating and the Docked
# layout, the shared input script tools/ui-scripts/sketch-pattern-guide.mitcad-ui
# (also run by tools/ui-windows-sketch-pattern-guide-test.ps1 and
# tools/ui-macos-sketch-pattern-guide-test.sh): a slot's copies whose lower
# cap centers follow a construction arc while their tops stay level, kept
# and slid along it by Edit Pattern; a circle's copies stepped by a Size
# Increment of its diameter dimension, changed by Edit Pattern.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-pattern-guide-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-pattern-guide.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-pattern-guide.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-pattern-guide.json" --save "$WORK/guide.mitcad" || exit 1
ui_start_display

# layout NAME CHROME: the steps in one layout, on a fresh copy of the
# design.
layout() {
  local name=$1 chrome=$2
  echo "=== Sketch pattern guide, $name"
  cp "$WORK/guide.mitcad" "$WORK/guide-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$WORK/guide-$chrome.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: sketch pattern guide driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: the slots follow the arc, the circles step by the Size Increment, both kept by Edit Pattern"
}

layout "Floating" floating
if ui_layout_part docked; then
  layout "Docked" docked
fi
ui_finish "UI sketch Rectangular Pattern's Guide Curve and Size Increment"

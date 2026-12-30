#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/MainWindow.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-text-panel.mitcad-ui tools/ui-scripts/sketch-text-panel.json
# check-all sources: tools/ui-scripts/sketch-text-panel-check.json
# The Text tool's settings panel (mitcad#6990), the shared input script
# tools/ui-scripts/sketch-text-panel.mitcad-ui (also run by
# app.ui-windows-sketch-text-panel and app.ui-macos-sketch-text-panel): a
# text clicked and one in a dragged frame get their font, alignment, height
# and angle in the panel, OK adds each as one undo step, Cancel adds none;
# a text typed in the view and Enter has the default height; the Angle of a
# text in a frame turns the frame, in the tool and in Edit Text.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-text-panel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-text-panel.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-text-panel.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-text-panel.json" --save "$WORK/text.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/text.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch text panel driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "texts added with the Text tool's panel, their frame turned"
"$CLI" run "$here/ui-scripts/sketch-text-panel-check.json" --open "$WORK/text.mitcad" ||
  ui_fail 'the saved texts do not have the settings of the panel'
ui_finish "UI Text tool's settings panel"

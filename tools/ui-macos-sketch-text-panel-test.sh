#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/MainWindow.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# The Text tool's settings panel (mitcad#6990) on macOS in Qt, as
# tools/ui-sketch-text-panel-test.sh on Linux: the shared input script
# tools/ui-scripts/sketch-text-panel.mitcad-ui, texts added with the
# panel's settings, cancelled, typed in the view, and in a frame that their
# Angle turns.
# Usage: tools/ui-macos-sketch-text-panel-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-text-panel-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-text-panel.json" --save "$MITCAD_TEST_WORK/text.mitcad" || exit 1
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" "$here/ui-scripts/sketch-text-panel.mitcad-ui" \
  > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
  ui_run_app sketch-text-panel --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/text.mitcad"
ui_expect_log '^TestDriver: done' "texts added with the Text tool's panel, their frame turned"
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
"$cli" run "$here/ui-scripts/sketch-text-panel-check.json" --open "$MITCAD_TEST_WORK/text.mitcad" || exit 1
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt Text tool's settings panel"

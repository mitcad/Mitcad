#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/browser app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/acknowledged_warnings.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/project-again-successor.json tools/ui-scripts/sketch-acknowledge-warning.mitcad-ui
# Acknowledge Warning in the Sketch Palette (mitcad#3956, GitHub
# mitcad/Mitcad#1358) in the Qt frontend on macOS, as
# tools/ui-sketch-acknowledge-warning-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-acknowledge-warning.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/project-again-successor.json): in Edit
# Sketch the palette acknowledges Sketch3's warning and shows it again,
# Undo, Redo and Cancel Sketch take the sketch edit's way, and the warnings
# badge and the Timeline follow.
# Usage: tools/ui-macos-sketch-acknowledge-warning-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-acknowledge-warning-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/warned.mitcad
"$cli" run "$here/ui-scripts/project-again-successor.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run project-again-successor.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-acknowledge-warning.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-acknowledge-warning --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Acknowledged warning of Sketch3 from the Sketch Palette$' 'Acknowledge Warning in the palette'
ui_expect_log '^Showing warning again of Sketch3 from the Sketch Palette$' 'Show Warning Again in the palette'
ui_expect_log '^TestDriver: done' 'the palette, the badge and the Timeline follow one state'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Sketch Palette acknowledgement assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Sketch Palette Acknowledge Warning'

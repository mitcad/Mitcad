#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/ToolTurn.hpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchBlocks.cpp app/MainWindowJobs.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/sketch-tool-release.mitcad-ui tools/ui-scripts/sketch-symmetry-center.json tools/cli
# The button's release and Esc while a sketch tool's own job computes
# (mitcad#6161) in the Qt frontend on macOS, as
# tools/ui-sketch-tool-release-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-tool-release.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/sketch-symmetry-center.json).
# Usage: tools/ui-macos-sketch-tool-release-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-tool-release-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/sketch-tool-release.mitcad
"$cli" run "$here/ui-scripts/sketch-symmetry-center.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run sketch-symmetry-center.json' >&2; exit 1; }
export MITCAD_TEST_JOB_SLEEP_MS=sketch.add_constraint=200,add_sketch_block=1200
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tool-release.mitcad-ui \
  ui_run_app sketch-tool-release --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Sketch release goes on: the tool.s step has ended$' 'the release inside the job ends the tool after it'
ui_expect_log '^Sketch Esc goes on: the tool.s step has ended$' 'Esc inside the job ends the tool after it'
ui_expect_log '^Sketch release behind a dialog: taken after the tool.s step$' 'the release behind the progress dialog'
ui_expect_log '^TestDriver: done' 'a release or Esc while a sketch tool computes'
ui_expect_no_log 'TestDriver: FAIL' 'no failed sketch tool release assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt release and Esc while a sketch tool computes'

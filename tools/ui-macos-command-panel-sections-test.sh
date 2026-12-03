#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A command panel's folding sections (mitcad#2691) in the Qt frontend on
# macOS: the shared steps tools/ui-scripts/command-panel-sections.mitcad-ui
# (also run by tools/ui-command-panel-sections-test.sh) on the design
# mitcad-cli makes (tools/ui-scripts/command-panel-sections.json): Table
# Pattern's Placement and Split for Print Bed's Print bed folded at the
# start, a row left out by its dot, the bed in use on the folded line, the
# pieces and pins in their tones.
# Usage: bash tools/ui-macos-command-panel-sections-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-command-panel-sections}"
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
export MITCAD_NO_UPDATE_CHECK=1
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/command-panel-sections.mitcad
"$2" run "$here/ui-scripts/command-panel-sections.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_INPUT=$here/ui-scripts/command-panel-sections.mitcad-ui ui_run_app command-panel-sections \
  --ui=qt --no-mcp --no-recovery --open "$design"
ui_expect_log 'TestDriver: done' 'sections folded and opened, rows left out by their dots, the pieces told apart'
if grep -Eq '^TestDriver: FAIL' "$UI_LOG_FILE"; then
  ui_fail 'a step of the script failed'
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: command panel sections; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: command panel sections fold, open and summarize; rows and pieces told apart"

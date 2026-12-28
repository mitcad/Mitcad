#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Interference over a motion (mitcad#7238) on macOS, through the test
# driver: the shared steps tools/ui-scripts/interference-motion.mitcad-ui
# and interference-motion-dark.mitcad-ui (also run by
# tools/ui-interference-motion-test.sh and
# tools/ui-windows-interference-motion-test.ps1) on the door and the pipe of
# tools/ui-scripts/interference-motion.json: the joint picked, the
# collision's row, the preview at its worst position and back, Keep
# Position, the check kept and run again after a change; then the saved
# design in the dark theme.
# Usage: tools/ui-macos-interference-motion-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-interference-motion}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/interference-motion.mitcad
"$cli" run "$here/ui-scripts/interference-motion.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/interference-motion.mitcad-ui \
  ui_run_app interference-motion --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'Kept Interference as Interference1' 'the check over the motion kept'
ui_expect_log 'TestDriver: done' 'the door shown where it hits the pipe, and back'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
# The Theme Dark: on macOS Qt names the settings folder by the organization
# domain (main.cpp).
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[appearance]\ntheme=dark\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/interference-motion-dark.mitcad-ui \
  ui_run_app interference-motion-dark --ui=qt --no-recovery --no-mcp --chrome=floating --open "$design"
ui_expect_log 'TestDriver: done' 'the saved check run again in the dark theme'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

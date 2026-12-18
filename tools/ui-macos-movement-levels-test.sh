#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMovement.cpp app/motion/MovementLevels.cpp app/MainWindowJoints.cpp
# check-all sources: app/files/MainWindowLocks.cpp core/model/src/document/movement.rs tools/cli
# The Mode's movement levels (mitcad#5279) on macOS, through the test
# driver (tools/ui-scripts/movement-levels.mitcad-ui, the same script as
# the Linux and Windows tests') on the three cylinders movement-levels.json
# makes: at Joints a drag on the component no joint holds selects with a
# window and the jointed one moves along its slider; at Play the loose one
# is posed and the jointed one shown moved, the design unmodified; opened
# read-only, a drag poses the loose one.
# Usage: tools/ui-macos-movement-levels-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-movement-levels}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
"$2" run "$here/ui-scripts/movement-levels.json" --save "$files/movement-levels.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/movement-levels.mitcad-ui \
  ui_run_app movement-levels --ui=qt --no-recovery --no-mcp --open "$files/movement-levels.mitcad"
ui_expect_log '^Mode: Joints \(chosen\)$' 'the Mode chosen at Joints'
ui_expect_log '^Dragged Stem:1 to \(' 'at Joints the jointed component moved along its slider'
ui_expect_log '^Play: Stem:1 shown moved along its joints, nothing kept$' 'at Play the jointed component shown moved'
ui_expect_log '^Mode: Play \(the design is read-only\)$' 'the read-only window at Play'
ui_expect_log 'TestDriver: done' 'the movement levels'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt movement-levels'

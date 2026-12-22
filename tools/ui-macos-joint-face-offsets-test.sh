#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-face-offsets.mitcad-ui tools/ui-scripts/joint-face-offsets.json
# Joint's face points, offsets measured from faces and its icon rows
# (mitcad#5789) on macOS, through the test driver
# (tools/ui-scripts/joint-face-offsets.mitcad-ui, the same script as the
# Linux and Windows tests'): Corner and Edge midpoint on a face and the pick
# they give, X Offset's arrow snapped flush and cleared, the arrows'
# colors, Type, Slide Along and Animate as icon rows, Constraint Set's
# Animate a drop-down.
# Usage: tools/ui-macos-joint-face-offsets-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-joint-face-offsets}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/joint-face-offsets.json" --save "$UI_OUT/files/joint-face-offsets.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/joint-face-offsets.mitcad-ui \
  ui_run_app joint-face-offsets --ui=qt --no-recovery --no-mcp --open "$UI_OUT/files/joint-face-offsets.mitcad"
ui_expect_log 'Joint origin a: Corner on face' 'a corner of a face picked as origin A'
ui_expect_log 'Joint X Offset snapped flush: face of Box:1 to face of Plate:1' 'the drag snapped flush and the row took the faces'
ui_expect_log 'Joint Y Offset snapped at 5 mm: face of Box:1 to face of Plate:1' 'the drag of a row at 5 mm snapped to another pair 5 mm apart (mitcad#5927)'
ui_expect_log 'TestDriver: done' 'face points, offsets from faces and the icon rows'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt joint-face-offsets'

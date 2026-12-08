#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/commands/JointCommands.cpp app/commands/SketchCommands.cpp app/MainWindow.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchModel.cpp tools/cli
# check-all sources: tools/ui-scripts/assembly-positions.mitcad-ui tools/ui-scripts/assembly-positions.json
# Saved Positions of an assembly in the UI (mitcad#3705) on macOS, through
# the test driver, as tools/ui-assembly-positions-test.sh on Linux: the
# shared steps tools/ui-scripts/assembly-positions.mitcad-ui in the Floating
# and the Docked layout. The Browser's Positions folder (a row renamed,
# shown by a double-click, deleted and brought back by Undo, Capture
# Position from the folder's menu), Projection Position from a projected
# line's context menu, Project's Position chooser and Show Position's panel.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-assembly-positions-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-assembly-positions}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on a fresh design in a folder of its own,
# the app started on it in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/assembly-positions.json" --save "$work/positions.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/assembly-positions.mitcad-ui \
    MITCAD_TEST_RUN=$1 \
    ui_run_app "assembly-positions-$1" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$1" \
    --open "$work/positions.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Renamed High to Top$' "a Position renamed from its row's menu ($name)"
  ui_expect_log '^Projection position: 1 projection[(]s[)] seen in position Top$' \
    "Projection Position from the line's context menu ($name)"
  ui_expect_log '^Projected 1 item[(]s[)]' "Project in a Position ($name)"
  ui_expect_log '^Showed position Low$' "a Position shown by a double-click on its row ($name)"
  ui_expect_log '^Showed position Top$' "Show Position's panel ($name)"
  ui_expect_log '^Deleted position Top$' "a Position deleted from its row's menu ($name)"
  ui_expect_log '^Captured position Middle$' "Capture Position from the folder's menu ($name)"
  ui_expect_log '^TestDriver: quit' "the folder, the panels and the menus ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Assembly positions'

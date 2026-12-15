#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentHost.hpp app/MainWindow.cpp
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/project-sketch-again.mitcad-ui tools/ui-scripts/project-sketch-again.json
# Project Sketch Again from the Timeline's and the Browser's menus
# (mitcad#4799, follow-up of mitcad#4678) on macOS, through the test driver,
# as tools/ui-project-sketch-again-test.sh on Linux: the shared steps
# tools/ui-scripts/project-sketch-again.mitcad-ui in the Floating and the
# Docked layout. Each menu opens sketch mode on the child component's
# sketch and starts the panel in it, which previews the four curves added
# to the parent's sketch; OK adds them, one Undo takes them back, Cancel
# changes nothing, and a sketch of another component picked as the
# replacement is refused in words.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-project-sketch-again-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-project-sketch-again}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on a new design in a folder of its own,
# the app started on it in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/project-sketch-again.json" --save "$work/project-sketch-again.mitcad" \
    > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 MITCAD_TEST_CHROME=$1 \
    MITCAD_TEST_INPUT=$here/ui-scripts/project-sketch-again.mitcad-ui \
    ui_run_app "project-sketch-again-$1" --ui=qt --no-recovery --no-mcp --chrome="$1" \
    --open "$work/project-sketch-again.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Project Sketch Again started in F2 \(Sketch2\) from a menu$' \
    "the menus open sketch mode on the sketch and start the panel in it ($name)"
  ui_expect_log '^Projected sketch again$' "OK adds the curves ($name)"
  ui_expect_log 'another component than the projected sketch' "a sketch of another component refused as the replacement ($name)"
  ui_expect_log 'TestDriver: done' "Project Sketch Again from the Timeline and the Browser ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Project Sketch Again from the Timeline and the Browser'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/HiddenEdgeLines.cpp app/view/AnchoredDashes.cpp app/OcctViewer.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/view-hidden-dashes.mitcad-ui
# Anchored hidden-edge dashes (mitcad#2732) on macOS's core profile,
# through the test driver (tools/ui-scripts/view-hidden-dashes.mitcad-ui,
# the same script as the Linux and Windows tests'): a pan and an orbit lay
# no dashes again in either hidden-edge style, and a zoom does.
# Usage: tools/ui-macos-view-hidden-dashes-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-view-hidden-dashes}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/view-hidden-dashes.json" --save "$UI_OUT/files/boxes.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/view-hidden-dashes.mitcad-ui \
  ui_run_app view-hidden-dashes --ui=qt --no-recovery --no-mcp --open "$UI_OUT/files/boxes.mitcad"
ui_expect_log 'TestDriver: done' 'a pan and an orbit keep the hidden-edge dashes, a zoom lays them again'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

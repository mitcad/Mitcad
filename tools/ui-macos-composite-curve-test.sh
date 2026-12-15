#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CreateCommands.cpp
# check-all sources: app/resources/layout/default.json core/model/src/features/composite_curve.rs
# check-all sources: tools/ui-scripts/composite-curve.json tools/ui-scripts/composite-curve.mitcad-ui
# Run the shared Composite Curve workflow in both Qt layouts on macOS.
# Usage: tools/ui-macos-composite-curve-test.sh <app> <mitcad-cli> [out directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-composite-curve}"
design=$UI_ROOT/composite-curve.mitcad
"$cli" run "$here/ui-scripts/composite-curve.json" --save "$design" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }

export MITCAD_TEST_INPUT=$here/ui-scripts/composite-curve.mitcad-ui
export MITCAD_TEST_STEP_MS=100
UI_TIMEOUT=180
for layout in floating docked; do
  ui_run_app "composite-curve-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log 'Panel Composite Curve note: Length 50 mm' "the two-edge chain ($layout)"
  ui_expect_log 'Panel Composite Curve note: Length 60 mm' "the open edge following its surface ($layout)"
  ui_expect_log 'TestDriver: done' "Composite Curve ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "all assertions passed ($layout)"
done
[ "$UI_FAILURES" = 0 ]

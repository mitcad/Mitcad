#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ParameterField.cpp
# check-all sources: tools/ui-scripts/handle-field-focus.json tools/ui-scripts/handle-field-focus-macos.mitcad-ui
# Usage: tools/ui-macos-handle-field-focus-test.sh <app> <mitcad-cli> [out directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-handle-field-focus}"
design=$UI_ROOT/handle-field-focus.mitcad
"$cli" run "$here/ui-scripts/handle-field-focus.json" --save "$design" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }

export MITCAD_TEST_INPUT=$here/ui-scripts/handle-field-focus-macos.mitcad-ui
export MITCAD_TEST_STEP_MS=100
UI_TIMEOUT=240
for layout in floating docked; do
  ui_run_app "handle-field-focus-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log 'TestDriver: done' "numeric handles and their panel fields ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "all assertions passed ($layout)"
done
[ "$UI_FAILURES" = 0 ]

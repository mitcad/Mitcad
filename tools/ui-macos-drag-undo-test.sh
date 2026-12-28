#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pointer over components that drag, and Undo and Redo of the drags that
# posed them (mitcad#7378) on macOS, through the test driver: the shared
# steps tools/ui-scripts/drag-undo.mitcad-ui (also run by
# tools/ui-drag-warning-test.sh and tools/ui-windows-drag-undo-test.ps1) on
# the design tools/ui-scripts/drag-warning.json makes, in the Floating and
# the Docked layout.
# Usage: tools/ui-macos-drag-undo-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-drag-undo}"
UI_TIMEOUT=180
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/drag-undo.mitcad
"$cli" run "$here/ui-scripts/drag-warning.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for chrome in floating docked; do
  MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
    MITCAD_LOG_PICKS_ONLY='^Pick (edge|vertex|face) F[13][.]b0/' \
    MITCAD_TEST_INPUT=$here/ui-scripts/drag-undo.mitcad-ui \
    ui_run_app "drag-undo-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome --open "$design"
  ui_expect_log 'TestDriver: done' "the pointer over components, and Undo and Redo of their drags ($chrome)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1

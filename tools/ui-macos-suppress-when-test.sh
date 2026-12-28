#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/FormulaEditor.cpp core/model/src/document/bindings.rs
# check-all sources: core/model-api/src/formula_help.rs tools/cli
# Suppress When on a linked design's feature (mitcad#7370) on macOS in Qt,
# as tools/ui-suppress-when-test.sh on Linux: the shared input scripts
# tools/ui-scripts/suppress-when.mitcad-ui and, on the design they save,
# suppress-when-reopened.mitcad-ui.
# Usage: tools/ui-macos-suppress-when-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-suppress-when}"
UI_TIMEOUT=120
work=$UI_OUT/files
mkdir -p "$work"
"$2" run "$here/ui-scripts/suppress-when-part.json" --save "$work/armour.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
# Made in the linked design's folder: the link is armour.mitcad.
(cd "$work" && "$2" run "$here/ui-scripts/suppress-when.json" --save "$work/robot.mitcad") \
  >> "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for part in suppress-when suppress-when-reopened; do
  MITCAD_TEST_WORK=$work \
    MITCAD_TEST_INPUT=$here/ui-scripts/$part.mitcad-ui \
    ui_run_app "$part" --ui=qt --no-recovery --no-mcp --open "$work/robot.mitcad"
  ui_expect_log 'TestDriver: done' "$part: the shared steps"
  ui_expect_no_log '^TestDriver: FAIL' "$part: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: a linked design's feature follows its Suppress When condition"

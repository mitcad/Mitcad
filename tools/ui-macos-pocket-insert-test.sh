#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp core/model/src/features/pocket_insert.rs
# check-all sources: tools/ui-scripts/pocket-insert.json tools/ui-scripts/pocket-insert.mitcad-ui
# Pocket Insert (mitcad#3672) in the Qt frontend on macOS, with the shared
# fixture and input script.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-pocket-insert}"
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/pocket-insert.mitcad
"$2" run "$here/ui-scripts/pocket-insert.json" --save "$design"   > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/pocket-insert.mitcad-ui   ui_run_app pocket-insert --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' 'three pockets cut and one edited'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Pocket Insert'

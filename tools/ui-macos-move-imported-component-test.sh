#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Move/Copy of an .f3d imported into an open design (mitcad#2724).
# Runs the shared steps of tools/ui-move-imported-component-test.sh in Qt.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 4 ]; then
  echo 'usage: ui-macos-move-imported-component-test.sh <app> <cli> <test_exchange> <output>' >&2
  exit 2
fi
ui_init "$1" "$4"
cli=$2
test_exchange=$3
UI_TIMEOUT=360
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/move-imported-component.json" --save "$MITCAD_TEST_WORK/host.mitcad" > "$UI_OUT/setup.log" 2>&1 &&
  "$test_exchange" --write-f3d "$MITCAD_TEST_WORK/imported.f3d" >> "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; exit 1; }

MITCAD_TEST_INPUT=$here/ui-scripts/move-imported-component.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app move-imported-component --ui=qt --no-recovery --no-mcp --no-native-dialogs \
  --open "$MITCAD_TEST_WORK/host.mitcad"
ui_expect_log '^TestDriver: done' 'the imported component moved from both picks with either component active'
ui_expect_no_log 'TestDriver: FAIL' 'no failed import or Move/Copy step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Move/Copy of an imported component'

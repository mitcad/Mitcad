#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Extrude's start Offset (mitcad#3731) in the shared Qt frontend, using the
# same fixture and driver as tools/ui-default-distance-test.sh.
# Usage: tools/ui-macos-extrude-start-default-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-extrude-start-default-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=240
files=$UI_OUT/files
mkdir -p "$files"
design=$files/start-offset.mitcad
"$2" run "$here/ui-scripts/extrude-start-default.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/extrude-start-default.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "start-offset-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
    --chrome="$layout" --open "$design"
  ui_expect_log '^TestDriver: done' "start Offset driver completed ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "all start Offset assertions passed ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Extrude start Offset follows Default distance in Floating and Docked'

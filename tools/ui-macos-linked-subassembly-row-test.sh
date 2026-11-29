#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A design linked with its components in a configuration row (mitcad#2695)
# on macOS, through the test driver: the shared steps
# tools/ui-scripts/linked-subassembly-row.mitcad-ui (also run by
# tools/ui-linked-subassembly-row-test.sh and
# tools/ui-windows-linked-subassembly-row-test.ps1) on the designs
# mitcad-cli makes (tools/ui-scripts/linked-subassembly-row-source.json,
# saved as frame.mitcad, and linked-subassembly-row-holder.json). Insert
# Component > Linked > Whole design in the row Long links the design with
# its components in that row (the `components` query's
# link_options.config); Edit Options... from the linked component's
# Browser row changes it to the row Short in one undo step, and Undo takes
# it back. Qt's own file dialog (--no-native-dialogs), so that the path
# can be typed.
# Usage: tools/ui-macos-linked-subassembly-row-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-linked-subassembly-row}"
UI_TIMEOUT=240
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
{ "$cli" run "$here/ui-scripts/linked-subassembly-row-source.json" --save "$files/frame.mitcad" &&
  "$cli" run "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$files/holder.mitcad"; } \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
# The script with the linked design's path.
sed "s|@SOURCE@|$files/frame.mitcad|" "$here/ui-scripts/linked-subassembly-row.mitcad-ui" \
  > "$files/linked-subassembly-row.mitcad-ui"
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$files/linked-subassembly-row.mitcad-ui \
  ui_run_app linked-subassembly-row --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$files/holder.mitcad"
ui_expect_log 'Insert Component row: Long' 'Linked > Whole design in the row Long chosen'
ui_expect_log 'Edit Options of frame: row Short' 'Edit Options... changed the row to Short'
ui_expect_log 'TestDriver: done' 'a design linked with its components in a configuration row'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

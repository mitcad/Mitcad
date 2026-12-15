#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EmbossCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/emboss-faces.mitcad-ui tools/ui-scripts/emboss-faces.json
# Emboss onto several faces of one body, New Body and New Component
# (mitcad#4694) on macOS, in the Floating and the Docked layout, through the
# test driver (tools/ui-scripts/emboss-faces.mitcad-ui, the same script as
# the Linux and Windows tests'), on the design that mitcad-cli makes
# (tools/ui-scripts/emboss-faces.json): a rectangle projected across the
# two side faces of a rod and raised, both faces back in the edits, New
# Body and New Component leaving the rod unchanged.
# Usage: tools/ui-macos-emboss-faces-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-emboss-faces}"
UI_TIMEOUT=240
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
"$2" run "$here/ui-scripts/emboss-faces.json" --save "$files/faces.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
export MITCAD_TEST_WORK=$files
for layout in floating docked; do
  cp -f "$files/faces.mitcad" "$files/faces-$layout.mitcad"
  MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/emboss-faces.mitcad-ui \
    ui_run_app "emboss-faces-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$files/faces-$layout.mitcad"
  ui_expect_log 'Added emboss \(Raise\) of 1 profile\(s\) on 2 faces, projected, depth 1' \
    "raised across both faces ($layout)"
  ui_expect_log 'Added emboss \(New Body\) of 1 profile\(s\) on 2 faces, projected, depth 1' \
    "New Body across both faces ($layout)"
  ui_expect_log 'Emboss: Raise or Sink = New Component' "New Component chosen in the edit ($layout)"
  ui_expect_log 'TestDriver: done' "both faces back in the edits, the rod unchanged ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt emboss several faces'

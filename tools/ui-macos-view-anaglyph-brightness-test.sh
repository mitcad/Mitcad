#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/view-anaglyph-brightness.mitcad-ui tools/ui-scripts/view-anaglyph.json
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172, GitHub
# mitcad/Mitcad#1702) on macOS, the same shared script as the Linux and
# Windows tests' (tools/ui-scripts/view-anaglyph-brightness.mitcad-ui) on
# the block of tools/ui-scripts/view-anaglyph.json: the background and the
# front face's mean luminance with View › Anaglyph 3D on within 5 % of the
# mono picture's, in the Dark theme in Shaded, Shaded with Visible Edges
# and Wireframe, and in the Light theme.
# Usage: tools/ui-macos-view-anaglyph-brightness-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-view-anaglyph-brightness}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/block.mitcad
"$2" run "$here/ui-scripts/view-anaglyph.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
  MITCAD_TEST_INPUT=$here/ui-scripts/view-anaglyph-brightness.mitcad-ui \
  ui_run_app view-anaglyph-brightness --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' 'Anaglyph 3D as bright as the mono picture'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125, Cloud #2345), on macOS through the test driver: the shared
# steps tools/ui-scripts/jointed-component-sketch.mitcad-ui (also run by
# tools/ui-jointed-component-sketch-test.sh and
# tools/ui-windows-jointed-component-sketch-test.ps1) on the design
# mitcad-cli makes (tools/ui-scripts/jointed-component-sketch.json). A 2D
# and a 3D sketch are edited where the joint has the component, a
# dimension's drag moves nothing else, and Finish Sketch and Cancel Sketch
# leave the component there.
# Usage: tools/ui-macos-jointed-component-sketch-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-jointed-component-sketch}"
UI_TIMEOUT=200
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/jointed-component-sketch.json" --save "$files/axle.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/jointed-component-sketch.mitcad-ui \
  ui_run_app jointed-component-sketch --ui=qt --no-recovery --no-mcp --open "$files/axle.mitcad"
ui_expect_log '^Edited sketch F2 in the design: curves from [(]60[.]000, 10[.]000, 5[.]000[)], dimensions from [(]60[.]000, 10[.]000, 5[.]000[)]$' \
  'the sketch edited where the joint has its component'
ui_expect_log '^Edited sketch F3 in the design: curves from [(]60[.]000, 10[.]000, 5[.]000[)], dimensions from [(]60[.]000, 10[.]000, 5[.]000[)]$' \
  'the 3D sketch edited there too'
ui_expect_log 'TestDriver: done' 'a dimension dragged, the sketches finished and cancelled'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

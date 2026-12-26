#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs core/model-drawing/src
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-extension-gap.mitcad-ui tools/ui-scripts/drawing-extension-gap.json
# A drawing's Extension Line Gap (mitcad#4359) through the real UI, the
# input script tools/ui-scripts/drawing-extension-gap.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-extension-gap.json: a
# drawing with a vertical dimension of 12.5): Extension Line Gap (mm) 2.5 in
# the sheet's panel moves its extension lines from 1 mm to 2.5 mm off the
# block's edges (the sheet's log names the lines), Undo puts 1 mm back and
# Redo 2.5 mm again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-extension-gap-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-extension-gap.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-extension-gap.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-extension-gap.json" --save "$work/gap.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/gap.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing extension gap driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing dimension lines: ' 'the dimension lines were logged on the sheet'
ui_expect_log '"extension_gap":2.5' 'Extension Line Gap 2.5 sent the drawing edit'
ui_expect_log 'TestDriver: done' 'the gap moved the extension lines, Undo put them back and Redo again'
ui_finish 'UI drawing extension gap'

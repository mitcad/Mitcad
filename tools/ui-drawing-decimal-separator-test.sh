#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/annotations.rs core/model-drawing/src
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-decimal-separator.mitcad-ui tools/ui-scripts/drawing-decimal-separator.json
# A drawing's Decimal Separator (mitcad#4118) through the real UI, the
# input script tools/ui-scripts/drawing-decimal-separator.mitcad-ui on a
# design that mitcad-cli makes
# (tools/ui-scripts/drawing-decimal-separator.json: a drawing with a
# vertical dimension of 12.5 ±0.05): Decimal Separator Comma in the sheet's
# panel writes 12,5 ±0,05, one Undo puts the point back and Redo the comma.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-decimal-separator-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-decimal-separator.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-decimal-separator.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-decimal-separator.json" --save "$work/separator.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/separator.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing decimal separator driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing dimension texts (iso): ' 'the dimension was written on the sheet'
ui_expect_log '"decimal_separator":"comma"' 'Decimal Separator Comma sent the drawing edit'
ui_expect_log 'TestDriver: done' 'Comma wrote 12,5 ±0,05, Undo put the point back and Redo the comma'
ui_finish 'UI drawing decimal separator'

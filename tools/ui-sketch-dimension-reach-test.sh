#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriverSketch.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-dimension-reach.mitcad-ui tools/ui-scripts/sketch-dimension-reach.json
# An angle's value placed out of the view while its arc crosses the view
# (mitcad#2809, GitHub mitcad/Mitcad#872): the shared input script
# tools/ui-scripts/sketch-dimension-reach.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-dimension-reach.json), the
# reported profile with its 60 degree angle whose value was placed about
# 77 mm above the sketch origin. After the fit the value is drawn on the
# arc's part in the view, where a click selects it, Delete deletes it and,
# from the original again, a double-click edits it; zoomed out until the
# placed value is in the view, the value is drawn where it was placed, the
# placed value unchanged. The screenshots (sketch-dimension-reach*.png)
# show both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dimension-reach-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-dimension-reach.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-dimension-reach.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-dimension-reach.json" --save "$WORK/reach.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/reach.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch dimension reach driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: dimension k1 value moved at ' 'the value drawn on its arc in the view, picked there'
ui_expect_log 'Deleted k1' 'the value selected and deleted where it is drawn'
ui_expect_log 'Dimension k1 = 55 ' 'the value edited by a double-click where it is drawn'
ui_expect_log 'TestDriver: dimension k1 value placed at ' 'zoomed out, the value drawn where it was placed'
placed=$(grep -o 'TestDriver: dimension k1 value [a-z]* at [0-9]*,[0-9]* (window); its placed value at .* mm' "$UI_LOG" |
  sed 's/.*its placed value at //' | LC_ALL=C sort -u)
[ "$placed" = "-3.67, 77.37 mm" ] || ui_fail "the placed value changed: $placed"
echo "ok   the placed value kept at -3.67, 77.37 mm"
ui_expect_log 'TestDriver: done' 'the value in reach, selected, deleted, edited and placed again'
ui_finish 'UI sketch angle value in reach'

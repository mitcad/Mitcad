#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/view/BodyFills.hpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/selection-curve-on-cylinder.mitcad-ui tools/ui-scripts/selection-curve-on-cylinder.json
# A selected cylinder's side with a Curve on Face on it is filled whole
# (mitcad#7913, GitHub mitcad/Mitcad#2098): the side selected, at three zooms,
# and in the Face input of the reopened curve, every pixel of it above and
# below the curve in the selection's fill. Hidden behind other bodies:
# tools/ui-selection-behind-plate-test.sh.
# The input script tools/ui-scripts/selection-curve-on-cylinder.mitcad-ui on
# the design mitcad-cli makes from selection-curve-on-cylinder.json, in the
# Floating layout (the layouts draw the view alike).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-curve-on-cylinder-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-curve-on-cylinder.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-curve-on-cylinder.mitcad-ui
"$cli" run "$here/ui-scripts/selection-curve-on-cylinder.json" --save "$work/selection-curve-on-cylinder.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/selection-curve-on-cylinder.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the selected cylinder side driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View fills\|View highlight\|View body edges\|Visual style" "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the selected cylinder side is filled whole beside the curve on it"
ui_finish "UI selected cylinder side with a curve on it"

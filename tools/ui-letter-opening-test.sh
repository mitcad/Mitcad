#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/ViewTessellation.hpp app/framework/DisplayMeshes.cpp
# check-all sources: geometry/io/src/mesh.cpp geometry/io/src/step.cpp geometry/tests/letter_ring.hpp
# check-all sources: core/tests/test_exchange.cpp tools/ui-scripts/letter-opening.mitcad-ui
# The opening of a raised letter "o" imported from a STEP file shows what is
# behind it (mitcad#7291, MitCad Cloud report #2577): the input script
# tools/ui-scripts/letter-opening.mitcad-ui on letter.step of test_exchange
# --write-letter, the letter shaded and its face selected at three zoom
# levels, both halves of the opening by the view's pixels, in the Floating
# and then the Docked layout. The reported letters themselves are
# app.view_letter_openings_reported's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-letter-opening-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-letter-opening${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/letter-opening.mitcad-ui
"$test_exchange" --write-letter "$work/letter.step" > "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "test_exchange: the letter"; exit 1; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$work/letter.step"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the letter's opening driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|Selected: " "$UI_LOG" | tail -40 >&2; ui_fail "the driver failed ($chrome)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "both halves of the letter's opening show the plate behind it ($chrome)"
done
ui_finish "UI opening of an imported letter"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/WheelZoomGlide.hpp
# check-all sources: app/framework/PaneMotion.cpp app/framework/PaneMotion.hpp
# check-all sources: tools/ui-scripts/wheel-zoom-glide-dense.mitcad-ui tools/ui-wheel-zoom-glide-lib.sh
# Smooth wheel zoom (mitcad#3367, mitcad#3487) on a dense design of the
# private test files that draws slowly (MITCAD_UI_DENSE_DESIGN, else the
# reported design of GitHub #133 under MITCAD_MITCAD_REPORTED; never
# committed; skipped without one): wheel-zoom-glide-dense.mitcad-ui with the
# glide's own clock. Nearly all of the test is the design's opening, so it
# is a test of its own (mitcad#6061). The same script runs on a made design
# in tools/ui-wheel-zoom-glide-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wheel-zoom-glide-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-wheel-zoom-glide-lib.sh"
trap 'ui_cleanup' EXIT
dense=${MITCAD_UI_DENSE_DESIGN:-}
if [ -z "$dense" ] && [ -n "${MITCAD_MITCAD_REPORTED:-}" ]; then
  dense=$(find "$MITCAD_MITCAD_REPORTED" -maxdepth 1 -name 'github-133-*.mitcad' 2> /dev/null | sort | head -1)
fi
if [ -z "$dense" ] || [ ! -f "$dense" ]; then
  echo "skip the dense design of the private test files (MITCAD_UI_DENSE_DESIGN or MITCAD_MITCAD_REPORTED)"
  echo "PASS: UI wheel zoom glide on the reported design (skipped)"
  exit 0
fi
export MITCAD_TEST_STEP_MS=20 MITCAD_TEST_SETTLE_MS=0
ui_start_display
glide_on_dense_design "$dense"
ui_finish 'UI wheel zoom glide on the reported design'

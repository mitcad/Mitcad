#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewerSketchesAside.cpp app/OcctViewer.cpp app/OcctViewer.hpp app/view/DenseSketch.hpp
# check-all sources: app/view/SketchEntityBatch.cpp app/view/SketchEntityBatch.hpp app/view/RegionHighlights.hpp
# check-all sources: app/MainWindow.cpp app/MainWindowRollReads.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/sketch-set-aside.mitcad-ui tools/ui-scripts/sketch-set-aside.json tools/cli
# What a feature's edit shows of its hidden sketch is set aside as the edit
# ends and shown again by the next one (mitcad#6402): the input script
# tools/ui-scripts/sketch-set-aside.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-set-aside.json), a sketch of two rectangles with one
# raised twice. The view does so for a dense sketch, and here for this one
# (MITCAD_TEST_DENSE_LEAST). The second edit makes no curve, no region and no
# region's highlight anew, and its regions are picked; a double-click on the
# timeline never draws the highlight of the feature's faces, a click does. No
# time is measured; the double-click's time is long, so that a loaded machine
# gets the second click within it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-set-aside-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-set-aside.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-set-aside.mitcad-ui
export MITCAD_TEST_DENSE_LEAST=1 MITCAD_LOG_TIMING=1 MITCAD_TEST_DOUBLE_CLICK_MS=2000
"$cli" run "$here/ui-scripts/sketch-set-aside.json" --save "$work/sketch-set-aside.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch-set-aside.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch set aside driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'View sketch entities shown again as set aside: ' 'the second edit showed the curves set aside'
ui_expect_log 'View region highlights shown again as set aside: 1' 'and the picked region'"'"'s highlight'
ui_expect_log 'TestDriver: done' 'a hidden sketch is shown again as it was drawn'
ui_finish 'UI sketch set aside'

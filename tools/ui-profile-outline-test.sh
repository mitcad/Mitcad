#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewEdges.cpp app/view/ViewEdges.hpp
# check-all sources: app/view/SketchEntityBatch.cpp app/view/SketchEntityBatch.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriver.cpp app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/profile-outline.mitcad-ui tools/ui-scripts/profile-outline.json
# The regions' outlines leave the edges a shown sketch curve lies on to
# the curve (mitcad#5779, GitHub mitcad/Mitcad#1817) through the real UI,
# the input script tools/ui-scripts/profile-outline.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/profile-outline.json): a fully
# constrained slot with a circle inside it, a ring on a block's top face
# and a free line across the slot, on a dark background. Read from the
# view's own pixels, from the isometric view turned left and up and zoomed
# in and out: no stretch of the free curves' blue along the fully
# constrained curves, with the automatic look and with a custom color in
# Thick, Thin and Normal, Profile fill at 40 % and 0 %, the sketch finished
# and edited (Show profiles off as it opens, then on); the free line stays
# blue. While Extrude takes profiles the regions keep their whole outlines
# and are picked over the block.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-outline-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-profile-outline.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/profile-outline.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/profile-outline.json" --save "$work/profile-outline.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/profile-outline.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'profile outline driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preferences: fully constrained curves custom, color #808000, line width thick' 'the custom style saved'
ui_expect_log 'Preferences: profile fill color #545e6b, opacity 40 %' 'the profile fill saved'
ui_expect_log 'Sketch Sketch1 opens with Show profiles off' 'the sketch opened without its regions'
ui_expect_log 'TestDriver: view color absent: ' 'the regions read from the view'
ui_expect_log 'TestDriver: view line solid: ' 'the straight sides read from the view'
ui_expect_log ', whole while regions are on offer' 'the regions on offer with their whole outlines'
ui_expect_log 'TestDriver: done' 'no blue outline along the fully constrained curves'
ui_finish 'UI profile outline'

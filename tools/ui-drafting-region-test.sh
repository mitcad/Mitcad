#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_region.rs core/drafting/src/command core/drafting/src/region.rs core/drafting/src/region core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-region.mitcad-ui tools/ui-scripts/drafting-region.json
# Boundary, Region, Subtract and Area of 2D drafting (mitcad#5218) through
# the real UI, the shared input script
# tools/ui-scripts/drafting-region.mitcad-ui (also run by
# tools/ui-windows-drafting-region-test.ps1 and
# tools/ui-macos-drafting-region-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-region.json: Drawing1 with a frame of
# lines around a circle and two circles on its sheet): Boundary makes
# regions of the frame's area and its island, Region makes regions of the
# two circles, Subtract takes the small one from the big one, Area
# reports the result's area over the command line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-region-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-region.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-region.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-region.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting region driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Boundary in the paper space of Sheet1 of Drawing1"' 'Boundary made the regions as one undo step'
ui_expect_log '"undo":"Region in the paper space of Sheet1 of Drawing1"' 'Region made regions of the circles as one undo step'
ui_expect_log '"undo":"Subtract in the paper space of Sheet1 of Drawing1"' 'Subtract took the small region from the big one'
ui_expect_log 'Panel Drafting result values: Area = 2513[.]27' "the result's area shown"
ui_expect_log 'TestDriver: done' 'bounded, made, subtracted and measured'
ui_finish 'UI drafting region'

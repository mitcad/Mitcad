#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-snaps.mitcad-ui tools/ui-scripts/drafting-snaps.json
# 2D drafting snaps on a drawing's sheet (mitcad#4738) through the real
# UI, the shared input script tools/ui-scripts/drafting-snaps.mitcad-ui
# (also run by tools/ui-windows-drafting-snaps-test.ps1 and
# tools/ui-macos-drafting-snaps-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-snaps.json: Drawing1 with one A3 sheet
# and lines in its paper space): Line's end snapped to an intersection,
# a point tracked from two ends acquired by resting on them, and END typed
# at the point prompt snapping the next click to an end only and the
# click after to the running snaps again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-snaps-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-snaps.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-snaps.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-snaps.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting snaps driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting snap click: intersection at 70,100' "Line's end snapped to the intersection"
ui_expect_log 'Drafting snap click: tracking at 300,50 (2 acquired)' 'the point tracked from two acquired ends'
ui_expect_log 'Drafting snap click: free at ' 'END snapped the next click to an end only'
ui_expect_log 'Drafting snap click: intersection at 100,100' 'the click after END snapped to the running snaps again'
ui_expect_log 'Drafting snap toggles: Snaps off, Ortho on, Polar on, Tracking off' 'F3, F8 and F11 turned the snaps, ortho and tracking'
ui_expect_log 'Drafting snap toggle button: object_snaps on' 'the Snaps button turned the snaps on again'
ui_expect_log 'TestDriver: done' 'the sheet took the snapped points'
ui_finish 'UI drafting snaps'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/view_links.rs core/model-api/src/drafting_viewports.rs core/drafting/src/units.rs
# check-all sources: tools/ui-scripts/drawing-links-6174.mitcad-ui tools/ui-scripts/drawing-links-6174.json
# Linked leaders, offsets and views placed by a point (mitcad#6174): the
# shared input script tools/ui-scripts/drawing-links-6174.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drawing-links-6174.json: an
# A3 sheet with a cylinder's front view and a plan in feet and inches at
# 1:50, a symbol beside the plan in the model space): Plot to Sheet's Base
# Point and Place by Point previewed and placed on the centerline, a Linked
# Leader, a View Offset of 12'6" typed, Edit Link's Distance and Remove, and
# Esc changing nothing.
# Also run by tools/ui-windows-drawing-links-6174-test.ps1 and
# tools/ui-macos-drawing-links-6174-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-links-6174-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-links-6174.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-links-6174.json" --save "$work/links.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-links-6174.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/links.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing links driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'placed: view 3 at 352.7,' 'the base point placed on the centerline'
ui_expect_log 'Drawing placebypoint finished' 'a view placed by its point on the centerline'
ui_expect_log 'Drawing linkedleader finished' 'a linked leader made by clicks and a typed text'
ui_expect_log 'Drawing viewoffset finished' 'an offset of 12 feet 6 inches'
ui_expect_log 'Drawing editlink finished' 'the offset changed and removed'
ui_expect_log 'TestDriver: done' 'leaders, offsets and views placed by a point'
ui_finish 'UI drawings: leaders, offsets and views placed by a point'

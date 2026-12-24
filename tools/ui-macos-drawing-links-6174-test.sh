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
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-links-6174-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=420
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-links-6174.json" --save "$MITCAD_TEST_WORK/links.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drawing-links-6174.mitcad-ui \
  ui_run_app drawing-links-6174 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/links.mitcad"
ui_expect_log 'placed: view 3 at 352.7,' 'the base point placed on the centerline'
ui_expect_log 'Drawing placebypoint finished' 'a view placed by its point on the centerline'
ui_expect_log 'Drawing linkedleader finished' 'a linked leader made by clicks and a typed text'
ui_expect_log 'Drawing viewoffset finished' 'an offset of 12 feet 6 inches'
ui_expect_log 'Drawing editlink finished' 'the offset changed and removed'
ui_expect_log 'TestDriver: done' 'leaders, offsets and views placed by a point'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawings: leaders, offsets and views placed by a point'

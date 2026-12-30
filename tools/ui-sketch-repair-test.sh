#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/files/MainWindowFiles.cpp app/files/MainWindowSvgPlace.cpp
# check-all sources: app/files/InsertedOutlines.hpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: app/sketch/SketchReveal.cpp core/sketch/src/repair.rs core/sketch/src/repair_check.rs
# check-all sources: core/sketch/src/repair_merge.rs core/sketch/src/svg.rs core/sketch/src/dxf.rs
# check-all sources: core/model-api/src/sketch_repair.rs tools/ui-scripts/sketch-repair.mitcad-ui
# Sketch repair for imported outlines (mitcad#5835) through the real UI
# (mitcad#5917), the input script tools/ui-scripts/sketch-repair.mitcad-ui on
# a messy SVG and a messy DXF drawing written here: gaps, a side drawn
# twice, two overlapping squares and an outline crossing itself. File >
# Import of each logs its open and closed outlines and offers Clean Up…;
# Check Sketch lists its places as rows, V-Carve Overlaps tells the
# overlap as one V-Carve takes, Show zooms to a place; Clean Up… with Merge
# Regions is one undo step (Undo and Redo); Join Open Ends… tells the
# outlines before and after.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-repair-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-repair.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-repair.mitcad-ui

# 100 x 100 mm, a viewBox unit 1 mm (the drawing of
# core/model-tests/sketch-curves/src/sketch_repair_5835_tests.rs): a 30 mm
# square open by 0.03 mm with its right side drawn twice, and two filled
# 20 mm squares overlapping.
cat > "$work/messy.svg" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
  <path d="M10 10 L40 10 L40 40 L10 40 L10 10.03" fill="none" stroke="black"/>
  <path d="M40 40 L40 10" fill="none" stroke="black"/>
  <path d="M60 10 H80 V30 H60 Z"/>
  <path d="M70 20 H90 V40 H70 Z"/>
</svg>
EOF
# Millimetres: a 30 mm square open by 0.04 mm at (0, 0) with its right side
# drawn twice (the same test's drawing), and a bow tie of four lines from
# (50, 0) to (70, 20), crossing itself at (60, 10).
tr ' ' '\n' > "$work/messy.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 ENTITIES
0 LINE 8 0 10 0 20 0 11 30 21 0 0 LINE 8 0 10 30 20 0 11 30 21 30
0 LINE 8 0 10 30 20 30 11 0 21 30 0 LINE 8 0 10 0 20 30 11 0 21 0.04
0 LINE 8 0 10 30 20 0 11 30 21 30
0 LINE 8 0 10 50 20 0 11 70 21 20 0 LINE 8 0 10 70 20 20 11 70 21 0
0 LINE 8 0 10 70 20 0 11 50 21 20 0 LINE 8 0 10 50 20 20 11 50 21 0
0 ENDSEC 0 EOF
EOF

ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch repair driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inserted messy.svg outlines: 1 open, 2 closed, Clean Up offered' \
  'Insert SVG counted the open and closed outlines and offered Clean Up'
ui_expect_log 'Clean Up: tolerance 0.05' 'Clean Up ran with Merge Regions'
ui_expect_log 'Undo: Clean Up in Sketch1' 'Clean Up was one undo step'
ui_expect_log 'Inserted messy.dxf outlines: 1 open, 1 closed, Clean Up offered' \
  'Insert DXF counted the open and closed outlines and offered Clean Up'
ui_expect_log 'Join Open Ends: tolerance 0.05' 'Join Open Ends joined the gap'
ui_expect_log 'Sketch view to the selection: zoom' "Check Sketch's Show zoomed to a place"
ui_expect_log 'TestDriver: done' 'the messy drawings were inserted, checked and repaired'
ui_finish 'UI sketch repair'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSheetParts.cpp core/model-api/src/sheet_parts.rs
# check-all sources: core/model-api/src/sheet_parts/source.rs core/model-api/src/sheet_parts/parts.rs
# check-all sources: tools/ui-scripts/sheet-parts.mitcad-ui
# Insert Sheet Parts (mitcad#5795) through the real UI, the input script
# tools/ui-scripts/sheet-parts.mitcad-ui, in the Floating and the Docked
# layout: a DXF drawing of three panels on two layers read into a source
# sketch with its outermost outlines chosen, profiles added and taken away
# by clicks in the view, by Clear Profiles and by Add the Layer's Profiles,
# OK making a component for each panel named by its text in one undo step,
# and a cancelled panel leaving nothing; then a drawing with a bend line,
# its row filled by a click and made with Keep Layout on (mitcad#6109).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-parts.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-parts.mitcad-ui
ui_start_display

sheet_parts() {
  local name=$1
  shift
  echo "=== Insert Sheet Parts, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  # SHELF (100 x 60 with a hole of 20 mm) and SIDE (100 x 60) on PLY10,
  # TOP (80 x 60) on PLY15; millimetres.
  tr ' ' '\n' > "$files/panels.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 TABLES 0 TABLE 2 LAYER 70 2
0 LAYER 2 PLY10 70 0 62 7 6 CONTINUOUS 0 LAYER 2 PLY15 70 0 62 7 6 CONTINUOUS 0 ENDTAB 0 ENDSEC
0 SECTION 2 ENTITIES
0 LINE 8 PLY10 10 0 20 0 11 100 21 0 0 LINE 8 PLY10 10 100 20 0 11 100 21 60
0 LINE 8 PLY10 10 100 20 60 11 0 21 60 0 LINE 8 PLY10 10 0 20 60 11 0 21 0
0 CIRCLE 8 PLY10 10 50 20 30 40 10 0 TEXT 8 PLY10 10 10 20 45 40 5 1 SHELF
0 LINE 8 PLY10 10 150 20 0 11 250 21 0 0 LINE 8 PLY10 10 250 20 0 11 250 21 60
0 LINE 8 PLY10 10 250 20 60 11 150 21 60 0 LINE 8 PLY10 10 150 20 60 11 150 21 0
0 TEXT 8 PLY10 10 160 20 45 40 5 1 SIDE
0 LINE 8 PLY15 10 0 20 100 11 80 21 100 0 LINE 8 PLY15 10 80 20 100 11 80 21 160
0 LINE 8 PLY15 10 80 20 160 11 0 21 160 0 LINE 8 PLY15 10 0 20 160 11 0 21 100
0 TEXT 8 PLY15 10 10 20 145 40 5 1 TOP
0 ENDSEC 0 EOF
EOF
  # BRACKET (100 x 60) with a line across it at x 50 on the layer BEND,
  # PLATE (100 x 60) and LID (80 x 60), all on STEEL2; millimetres. The
  # panels lie as in panels.dxf, so that a view point is seen alike.
  tr ' ' '\n' > "$files/folds.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 TABLES 0 TABLE 2 LAYER 70 2
0 LAYER 2 STEEL2 70 0 62 7 6 CONTINUOUS 0 LAYER 2 BEND 70 0 62 7 6 CONTINUOUS 0 ENDTAB 0 ENDSEC
0 SECTION 2 ENTITIES
0 LINE 8 STEEL2 10 0 20 0 11 100 21 0 0 LINE 8 STEEL2 10 100 20 0 11 100 21 60
0 LINE 8 STEEL2 10 100 20 60 11 0 21 60 0 LINE 8 STEEL2 10 0 20 60 11 0 21 0
0 LINE 8 BEND 10 50 20 0 11 50 21 60 0 TEXT 8 STEEL2 10 10 20 45 40 5 1 BRACKET
0 LINE 8 STEEL2 10 150 20 0 11 250 21 0 0 LINE 8 STEEL2 10 250 20 0 11 250 21 60
0 LINE 8 STEEL2 10 250 20 60 11 150 21 60 0 LINE 8 STEEL2 10 150 20 60 11 150 21 0
0 TEXT 8 STEEL2 10 160 20 45 40 5 1 PLATE
0 LINE 8 STEEL2 10 0 20 100 11 80 21 100 0 LINE 8 STEEL2 10 80 20 100 11 80 21 160
0 LINE 8 STEEL2 10 80 20 160 11 0 21 160 0 LINE 8 STEEL2 10 0 20 160 11 0 21 100
0 TEXT 8 STEEL2 10 10 20 145 40 5 1 LID
0 ENDSEC 0 EOF
EOF
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Insert Sheet Parts panel opened: 2 layers, 3 profiles chosen' \
    "$name: the drawing read, its three panels chosen"
  ui_expect_log 'Insert Sheet Parts Profiles: 4 profiles' "$name: a click in the hole added its disc"
  ui_expect_log 'Insert Sheet Parts Profiles: 2 profiles' "$name: a click on a chosen panel took it away"
  ui_expect_log 'Inserted sheet parts from panels.dxf: 3 parts in 3 components' \
    "$name: OK made a component for each panel"
  ui_expect_log 'Undo: Insert Sheet Parts from panels.dxf' "$name: one undo step with the source sketch"
  ui_expect_log 'Insert Sheet Parts cancelled: nothing of panels.dxf kept' "$name: Cancel left nothing"
  ui_expect_log "Insert Sheet Parts: the profiles of PLY15 added, 3 profiles" \
    "$name: Add the Layer's Profiles added each layer's outlines"
  ui_expect_log 'Insert Sheet Parts Bend Line: 1 sketch curve' "$name: a click on a line filled a Bend Lines row"
  ui_expect_log 'Insert Sheet Parts: 3 profiles, 1 layers, 1 bend lines, layout on, same shapes on' \
    "$name: OK with Keep Layout folds along the clicked line"
  ui_expect_log 'Status warning: Inserted 3 sheet parts from folds.dxf. Folded sheet parts are on the cut sheet' \
    "$name: the answer's warning is shown after OK"
  ui_expect_log 'TestDriver: done' "$name: Insert Sheet Parts made the parts the clicks chose"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  sheet_parts "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  sheet_parts "Docked" --chrome=docked
fi
ui_finish 'UI Insert Sheet Parts'

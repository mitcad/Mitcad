#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/FileDialogs.hpp app/files/MainWindowFiles.cpp
# check-all sources: app/framework/TestDriver.cpp core/model-api/src/sketch_dxf_layers.rs
# check-all sources: core/dxf/src/types.rs tools/ui-scripts/dxf-layer-sketches.mitcad-ui
# Insert DXF's One sketch per layer (mitcad#5748) through the real UI, the
# shared input script tools/ui-scripts/dxf-layer-sketches.mitcad-ui, in the
# Floating and the Docked layout: File > Import of a layered DXF drawing, One
# sketch per layer checked in the Insert DXF dialog, a sketch named Outline
# with the rectangle and one named Notes with the text, one undo step for both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-dxf-layer-sketches-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-dxf-layer-sketches.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/dxf-layer-sketches.mitcad-ui
ui_start_display

# layer_sketches NAME [app arguments]: the script's steps in one layout, the
# drawing in a folder of its own.
layer_sketches() {
  local name=$1
  shift
  echo "=== Insert DXF, one sketch per layer, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  # A 60 x 40 rectangle on Outline, a circle on the frozen layer Holes, a
  # text on Notes; millimetres.
  tr ' ' '\n' > "$files/plate.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 TABLES 0 TABLE 2 LAYER 70 2
0 LAYER 2 Outline 70 0 62 7 6 CONTINUOUS 0 LAYER 2 Holes 70 1 62 -1 6 CONTINUOUS 0 ENDTAB 0 ENDSEC
0 SECTION 2 ENTITIES
0 LINE 8 Outline 10 0 20 0 11 60 21 0 0 LINE 8 Outline 10 60 20 0 11 60 21 40
0 LINE 8 Outline 10 60 20 40 11 0 21 40 0 LINE 8 Outline 10 0 20 40 11 0 21 0
0 CIRCLE 8 Holes 10 30 20 20 40 5 0 TEXT 8 Notes 10 0 20 -5 40 2 1 PLATE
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
  ui_expect_log 'Insert DXF offers one sketch per layer' "$name: offered below Layers for a new sketch"
  ui_expect_log 'Insert DXF one sketch per layer on: plate.dxf goes into a new sketch for each checked layer.' \
    "$name: checked, the dialog says where the layers go"
  ui_expect_log 'Inserted plate.dxf into Outline: 4 curves, 4 points, 0 texts, 1 profiles, 0 warnings' \
    "$name: the rectangle in a sketch named Outline"
  ui_expect_log 'Inserted plate.dxf into Notes: 0 curves, 0 points, 1 texts, ' "$name: the text in a sketch named Notes"
  ui_expect_log 'Undo: Insert plate.dxf' "$name: one undo step for both"
  ui_expect_log 'TestDriver: done' "$name: File > Import made a sketch of each checked layer"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  layer_sketches "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  layer_sketches "Docked" --chrome=docked
fi
ui_finish 'UI Insert DXF one sketch per layer'

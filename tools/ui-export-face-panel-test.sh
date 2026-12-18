#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/MainWindow.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp core/model-api/src/exchange.rs tools/cli
# check-all sources: core/model-api/src/cut_sheets.rs core/model-drawing/src/cut_sheet.rs
# check-all sources: core/model-drawing/src/face_outline.rs
# Export Face as DXF… with nothing selected (mitcad#1963, GitHub
# mitcad/Mitcad#408) through the real UI, on a design mitcad-cli makes: a
# 60 x 40 x 5 plate (Box1 F1, Body1) and a ring beside it (mitcad#4263,
# GitHub mitcad/Mitcad#1478: Sketch1 F2 with circles of 100 and 90 mm on
# one centre, the ring between them extruded 10 mm, Extrude1 F3, Body2).
#   - Run with nothing selected, the command opens its panel with a Face
#     input instead of only a hint in the status bar, and asks for a
#     planar face; Esc cancels it.
#   - Opened again, the plate's top picked in the panel and Export (Enter):
#     the file dialog, and the plate's outline written from that face.
#   - The ring's top from the Laser tab, picked in the panel and selected
#     first: each file holds the 100 mm circle on CUT_OUTER and the 90 mm
#     one on CUT_INNER, 100 x 100 from the origin, and the log line says 1
#     outer and 1 inner loops; the command sent is logged. Selected first
#     with Select Only Faces on, so that the click takes the face, not a rim;
#     the planar face selected first opens the panel with it (mitcad#5281,
#     Outline at Body along the face), and Export writes it.
#   - This face only (mitcad#5281): the ring's top selected again, the
#     panel's Outline set to This face only: the command sent has
#     "outline":"face", the log line says the face alone, and the file holds
#     the face's own circles, its hole on CUT_INNER.
# tools/ui-windows-export-face-panel-test.ps1 does the same on Windows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-export-face-panel-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-export-face-panel.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/plate.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 60, "width": 40, "height": 5, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [150, 20], "diameter": 100},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [150, 20], "diameter": 90},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
RING_TOP='F3.b0/F3:end(r{c1})'

# ring_circles file: the file's circles, "<layer> <radius> <x> <y>" each,
# sorted, and then how many entities lie on the cutting layers.
ring_circles() {
  awk 'NR % 2 == 1 { code = $1 + 0; next }
       { v = $0; gsub(/^[ \t]+|[ \t\r]+$/, "", v) }
       code == 0 { if (type == "CIRCLE") printf "%s %g %g %g\n", layer, r, cx, cy; type = v; layer = ""; next }
       code == 8 { layer = v; if (v == "CUT_OUTER" || v == "CUT_INNER") cut++ }
       code == 10 { cx = v + 0 }
       code == 20 { cy = v + 0 }
       code == 40 { r = v + 0 }
       END { printf "~cut entities %d\n", cut }' "$1" | LC_ALL=C sort
}

# expect_ring file what: the ring's two circles alone, on their layers.
expect_ring() {
  local found expected
  [ -s "$1" ] || ui_fail "$2: no face DXF"
  found=$(ring_circles "$1")
  expected=$(printf 'CUT_INNER 45 50 50\nCUT_OUTER 50 50 50\n~cut entities 2')
  [ "$found" = "$expected" ] ||
    ui_fail "$2: the DXF holds $(echo "$found" | tr '\n' ';'), not the 100 mm circle on CUT_OUTER and the 90 mm one on CUT_INNER"
  echo "ok   $2: the 100 mm circle on CUT_OUTER, the 90 mm one on CUT_INNER, 100 x 100 from the origin"
}
"$CLI" run "$WORK/plate.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli plate"; }

ui_start_display
ui_start_app --open "$WORK/plate.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- Nothing selected: the panel with its Face input"
ui_mark
ui_step "Export Face as DXF"               ui_command "Export Face as DXF"
ui_expect_new "Export Face as DXF: no planar face selected, the panel opens" "no face selected"
ui_expect_new "Command Export Face as DXF... started" "the panel opened"
ui_expect_new "Panel Export Face as DXF... input face at" "the panel has the Face input"
ui_expect_new "Pick face F1.b0/F1:top" "the input takes the plate's top"
grep -q "Exported .*: dxf outline" "$UI_LOG" && ui_fail "written without a face"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Export Face as DXF... cancelled" "cancelled"

echo "--- The top picked in the panel and written"
ui_mark
ui_step "Export Face as DXF"               ui_command "Export Face as DXF"
ui_expect_new "Command Export Face as DXF... started" "the panel opened again"
ui_step "click the plate's top"            ui_click_pick "face F1.b0/F1:top"
ui_expect_new "Export Face as DXF... Face: 1 face" "the top picked"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/face.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/face.dxf: dxf outline of Body1 along F1:top" "the plate's outline written" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
[ -s "$WORK/face.dxf" ] || ui_fail "no face DXF"
grep -q "CUT_OUTER" "$WORK/face.dxf" || ui_fail "no outer outline in the DXF"
echo "ok   the DXF holds the outer outline"

echo "--- The ring's top picked in the panel from the Laser tab (mitcad#4263)"
ui_mark
ui_step "the Laser tab"                    ui_click_tab "MAKE_LASER"
ui_expect_new "Ribbon tab shown: MAKE_LASER" "the Laser tab shown"
ui_mark
ui_step "Export Face as DXF…"              ui_click_logged "Ribbon button make.export_face_dxf"
ui_expect_new "Command Export Face as DXF... started" "the panel opened from the Laser tab"
ui_expect_new "Pick face $RING_TOP" "the input takes the ring's top"
ui_step "click the ring's top"             ui_click_pick "face $RING_TOP"
ui_expect_new "Export Face as DXF... Face: 1 face" "the ring's top picked"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/ring-panel.dxf"
ui_focus_main
ui_expect_new 'Export Face as DXF command: {"body":"F3.b0","cmd":"export_face_dxf","face":"F3:end(r{c1})"' \
  "the command sent for the ring's top" 30
SENT=$(grep -F "Export Face as DXF command: " "$UI_LOG" | tail -1)
[[ $SENT == *'"occurrence"'* ]] && ui_fail "an occurrence sent for a body of the design itself: $SENT"
echo "ok   sent: ${SENT#*command: }"
ui_expect_new "Exported $WORK/ring-panel.dxf: dxf outline of " "the ring's outline written" 30
ui_expect_new "along F3:end(r{c1}), 1 outer and 1 inner loops, 100 x 100 mm" "one outer and one inner loop" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
expect_ring "$WORK/ring-panel.dxf" "the ring's top through the panel"

echo "--- The ring's top selected first, from the Laser tab's button"
# Faces only: the 5 mm wide top's pick place lies near its rims, where the
# selection would otherwise take the rim's edge.
ui_mark
ui_step "Select Only Faces (search)"       ui_command "Select Only Faces"
ui_expect_new "Selection filters: only Faces" "faces only"
ui_mark
ui_step "select the ring's top"            ui_click_pick "face $RING_TOP"
ui_expect_new "Selected: 1 face" "the ring's top selected"
ui_mark
ui_step "Export Face as DXF…"              ui_click_logged "Ribbon button make.export_face_dxf"
ui_expect_new "Export Face as DXF: a planar face selected, the panel opens with it" "the panel, not written at once"
ui_expect_new "Command Export Face as DXF... started" "the panel opened with the face"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/ring-selected.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/ring-selected.dxf: dxf outline of " "written from the Laser tab's panel" 30
ui_expect_new "along F3:end(r{c1}), 1 outer and 1 inner loops, 100 x 100 mm" "one outer and one inner loop" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
expect_ring "$WORK/ring-selected.dxf" "the ring's top selected first"
ui_step "clear the selection (Esc)"        ui_key Escape

echo "--- This face only of the selected ring's top (mitcad#5281)"
ui_mark
ui_step "select the ring's top"            ui_click_pick "face $RING_TOP"
ui_expect_new "Selected: 1 face" "the ring's top selected again"
ui_mark
ui_step "Export Face as DXF…"              ui_click_logged "Ribbon button make.export_face_dxf"
ui_expect_new "Command Export Face as DXF... started" "the panel opened with the face again"
ui_step "This face only"                   ui_choose "Panel Export Face as DXF... input outline" 1
ui_expect_new "Outline = This face only" "This face only chosen"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/ring-alone.dxf"
ui_focus_main
ui_expect_new 'Export Face as DXF command: {"body":"F3.b0","cmd":"export_face_dxf","face":"F3:end(r{c1})","outline":"face"' \
  "the command sent with the face's own outline" 30
ui_expect_new "Exported $WORK/ring-alone.dxf: dxf face F3:end(r{c1}) of " "the face alone written" 30
ui_expect_new " alone, 1 outer and 1 inner loops, 100 x 100 mm" "its outer circle and its hole" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
expect_ring "$WORK/ring-alone.dxf" "the ring's top alone"
ui_step "clear the selection (Esc)"        ui_key Escape

ui_finish "UI export face panel test"

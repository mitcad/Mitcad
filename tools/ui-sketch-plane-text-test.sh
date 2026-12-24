#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Selection.cpp app/framework/Selection.hpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserPanel.hpp app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/browser/TimelineWidget.cpp tools/cli
# What a sketch lies on (mitcad#4296, GitHub mitcad/Mitcad#1456), through
# the real UI, on a design mitcad-cli makes: Base on the root's XY plane,
# Lifted on Plane1, Plate:1 (a sub-component) with Profile on its own XY
# plane extruded into its body Plate, and Linked, a root sketch on the top
# face of Plate in Plate:1 (linked, mitcad#100). For Base, Lifted and Linked:
#   - the Browser's sketch row's tooltip ("Browser sketch plane <path>:
#     On: …"), read as the tooltip shows;
#   - the Timeline's tooltip ("Timeline tooltip details: … | On: …");
#   - the idle card with the row selected ("Idle card sketch plane: …");
#   - the Sketch Palette with the sketch open ("Palette sketch plane: …").
# And Profile's Browser tooltip names Plate:1's Origin.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-plane-text-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-plane-text.XXXXXX")
FILE=$WORK/planes.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# Base (F1) on XY, Plane1 (F2) 15 mm up, Lifted (F3) on it; Plate:1 (O1)
# with Profile (F4) 30 x 20, Extrude1 (F5) 10 up: the body Plate (F5.b0,
# named after its component); Linked (F6) in the root on Plate's top face,
# picked at Plate:1. Plate takes attachments, the root may attach
# (mitcad#220).
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "rename_feature", "uid": "F1", "name": "Base"},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 15}}},
  {"cmd": "sketch.create", "plane": "F2"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "rename_feature", "uid": "F3", "name": "Lifted"},
  {"cmd": "create_component", "name": "Plate", "transform": {"translation": [40, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "rename_feature", "uid": "F4", "name": "Profile"},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F4", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "set_policy", "component": "Plate", "policy": {"attachments_from_others": true}},
  {"cmd": "set_policy", "component": "Root", "policy": {"attach_to_others": true}},
  {"cmd": "sketch.create", "plane": {"face": "F5:end($R)", "body": "F5.b0"}, "occurrence": "O1"},
  {"cmd": "rename_feature", "uid": "F6", "name": "Linked"},
  {"cmd": "activate_component", "component": "Root"},
  {"expect": {"bodies": 1}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_expect_log "Timeline Linked at" "the timeline lists Linked"

# The three sketches, their Browser paths and what each lies on.
NAMES=(Base Lifted Linked)
PLANES=("On: XY plane of Origin" "On: Plane1" "On: a face of Plate in Plate:1")

echo "--- The Browser's tooltips"
for i in 0 1 2; do
  ui_mark
  ui_step "point at ${NAMES[i]}'s row"   xdotool mousemove $(ui_logged_at "Browser Root/Sketches/${NAMES[i]}")
  ui_expect_new "Browser sketch plane Root/Sketches/${NAMES[i]}: ${PLANES[i]}" \
    "${NAMES[i]}'s Browser tooltip says what it lies on"
done
# A sketch of a sub-component on its own origin plane.
if ! ui_place_valid "Browser Root/Plate:1/Sketches/Profile"; then
  ui_step "open Plate:1 (its arrow)"     ui_click_logged "Browser arrow Root/Plate:1"
  ui_expect_log "Browser Root/Plate:1/Sketches/Profile at" "Plate:1's sketches"
fi
ui_mark
ui_step "point at Profile's row"         xdotool mousemove $(ui_logged_at "Browser Root/Plate:1/Sketches/Profile")
ui_expect_new "Browser sketch plane Root/Plate:1/Sketches/Profile: On: XY plane of Plate:1's Origin" \
  "Profile's tooltip names Plate:1's Origin"

# expect_details name line description: the Timeline's tooltip of the
# feature `name` shown since the mark, its details ending with `line`
# ("Timeline tooltip details: Sketch: Base | Component: Root | On: …").
expect_details() {
  local found
  for _ in $(seq 1 50); do
    found=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Timeline tooltip details: " | grep -F ": $1 | " |
      grep -F "| $2" || true)
    [ -n "$found" ] && { echo "ok   $3"; return; }
    sleep 0.2
  done
  ui_fail "$3: no Timeline tooltip of $1 ending with '$2' since the mark"
}

echo "--- The Timeline's tooltips"
for i in 0 1 2; do
  ui_mark
  ui_step "point at ${NAMES[i]} in the timeline" xdotool mousemove $(ui_logged_at "Timeline ${NAMES[i]}")
  expect_details "${NAMES[i]}" "${PLANES[i]}" "${NAMES[i]}'s Timeline tooltip says what it lies on"
done

echo "--- The idle card"
for i in 0 1 2; do
  ui_mark
  ui_step "select ${NAMES[i]}'s row"     ui_click_logged "Browser Root/Sketches/${NAMES[i]}"
  ui_expect_new "Idle card sketch plane: ${NAMES[i]}: ${PLANES[i]}" \
    "the idle card says what ${NAMES[i]} lies on, under its name"
done

echo "--- The Sketch Palette"
for i in 0 1 2; do
  ui_double_click_expect "Timeline ${NAMES[i]}" "Palette sketch plane: ${NAMES[i]}: ${PLANES[i]}" \
    "the Sketch Palette says what ${NAMES[i]} lies on"
  ui_mark
  ui_step "finish sketch (Ctrl+Enter)"   ui_key ctrl+Return
  ui_expect_new "Sketch finished" "${NAMES[i]} finished"
  ui_wait_idle
done
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI sketch plane text"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/profile_offset.rs core/model/src/features/extrude.rs
# check-all sources: core/model/src/features/revolve.rs core/ffi/src/kernel/profile_offset.rs
# check-all sources: core/cpp/bridge/profile_offset.cpp geometry/src/profile_offset.cpp tools/cli
# Profile offsets of a solid Extrude and Revolve (mitcad#3211, GitHub
# mitcad/Mitcad#975) through the real UI, on designs mitcad-cli makes.
#   - Extrude of a 60 x 40 plate with a hole of 20 mm diameter (the newest
#     outline, the plate less its hole), 10 mm, Profile Offset 2 mm: the
#     preview and the committed body are the plate grown to 64 x 44 with a
#     hole of 16 mm (26149.38 mm3); edited to Inward, 56 x 36 with a hole
#     of 24 mm (15636.11 mm3). Saved, the file holds the offset; the design
#     opened again builds the same body, and its Extrude opens with the
#     offset and its direction: edited to 3 mm, the volume goes from the
#     saved one to 54 x 34 with a hole of 26 mm.
#   - Revolve of a 20 x 20 square 20 mm from the Y axis with a hole of 8 mm
#     diameter, a full turn: outward 1 mm, a 22 x 22 square with a hole of
#     6 mm; inward, 18 x 18 with a hole of 10 mm (Pappus: the centre 30 mm
#     from the axis); 25 mm outward carries the square across the axis,
#     which the panel says in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-offset-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-profile-offset.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
PLATE=$WORK/plate.mitcad
RING=$WORK/ring.mitcad

# expect_file file expression expected description: a Python expression on
# a saved design file (doc).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# plate_volume width height hole_diameter: the volume of a 10 mm plate.
plate_volume() {
  awk -v w="$1" -v h="$2" -v d="$3" 'BEGIN { printf "%.6f", (w * h - 3.14159265358979 * d * d / 4) * 10 }'
}

# ring_volume side hole_diameter: a square with a hole, its centre 30 mm
# from the axis, turned a full turn.
ring_volume() {
  awk -v s="$1" -v d="$2" 'BEGIN { pi = 3.14159265358979; printf "%.6f", (s * s - pi * d * d / 4) * 2 * pi * 30 }'
}

cat > "$WORK/plate.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, 20], "diameter": 20}
]
EOF
"$CLI" run "$WORK/plate.json" --save "$PLATE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli plate"; }
cat > "$WORK/ring.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [20, 0], "width": 20, "height": 20},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, 10], "diameter": 8}
]
EOF
"$CLI" run "$WORK/ring.json" --save "$RING" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli ring"; }

ui_start_display
ui_start_app --open "$PLATE"
ui_step "fit (F6)"                         ui_key F6

echo "--- Extrude, Profile Offset 2 mm outward"
ui_mark
ui_step "extrude (search)"                 ui_command "Extrude"
ui_expect_new "Command Extrude started" "Extrude started"
ui_expect_new "Extrude Profiles: 1 profile" "the plate less its hole is the profile"
ui_step "distance 10"                      ui_type_in "Panel Extrude input distance" "10"
ui_expect_new "Preview Extrude: ok" "the plate previewed"
ui_mark
ui_step "profile offset 2"                 ui_type_in "Panel Extrude input profile_offset" "2"
ui_expect_new "Extrude Profile Offset: 2 = 2 mm" "the offset typed"
ui_expect_new "Preview Extrude: ok" "the offset plate previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added extrude (New Body), distance 10, profiles offset 2 mm outward" "the grown plate added"
ui_expect_volume "New body [^(]* (F2.b0): volume \([0-9.]*\) mm3" "$(plate_volume 64 44 16)" \
  "the plate 2 mm larger, its hole 2 mm smaller"

echo "--- Edited to Inward"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F2 with Extrude" "editing it"
ui_step "Inward (one down from Outward)"   ui_choose "Panel Extrude input profile_offset_side" 1
ui_expect_new "Extrude: Offset Direction = Inward" "Inward chosen"
ui_expect_new "Preview Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "edited"
ui_expect_volume "Body [^(]* (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(plate_volume 56 36 24)" \
  "the plate 2 mm smaller, its hole 2 mm larger"
ui_save_if_changed "$PLATE"
ui_stop_app
expect_file "$PLATE" "[f['profile_offset'].get('inward') for f in doc['features'] if f.get('type') == 'extrude']" \
  "[True]" "the file holds the inward offset"

echo "--- Opened again"
ui_start_app --open "$PLATE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F2.b0" "the plate shown"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F2 with Extrude" "editing it"
ui_step "profile offset 3"                 ui_type_in "Panel Extrude input profile_offset" "3"
ui_expect_new "Preview Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "edited"
# From the saved inward 2 mm, still inward.
ui_expect_volume "Body [^(]* (F2.b0): volume $(plate_volume 56 36 24 | cut -c1-8)[0-9]* -> \([0-9.]*\) mm3" \
  "$(plate_volume 54 34 26)" "reopened inward, now 3 mm"
ui_stop_app

echo "--- Revolve about the Y axis"
ui_start_app --open "$RING"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "revolve (search)"                 ui_command "Revolve"
ui_expect_new "Command Revolve started" "Revolve started"
ui_expect_new "Revolve Profiles: 1 profile" "the square less its hole is the profile"
ui_step "the axis input"                   ui_click_logged "Panel Revolve input axis"
ui_pick_origin_row Y
ui_expect_new "Revolve Axis: 1 axis [axis y]" "Y axis picked"
ui_mark
ui_step "profile offset 1"                 ui_type_in "Panel Revolve input profile_offset" "1"
ui_expect_new "Preview Revolve: ok" "the offset ring previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added revolve (New Body), full turn, profiles offset 1 mm outward" "the ring added"
ui_expect_volume "New body [^(]* (F2.b0): volume \([0-9.]*\) mm3" "$(ring_volume 22 6)" "the square 1 mm larger"

ui_mark
ui_step "edit Revolve1 (double-click)"     ui_double_click_logged "Timeline Revolve1"
ui_expect_new "Editing F2 with Revolve" "editing it"
ui_step "Inward (one down from Outward)"   ui_choose "Panel Revolve input profile_offset_side" 1
ui_expect_new "Revolve: Offset Direction = Inward" "Inward chosen"
ui_expect_new "Preview Revolve: ok" "the edit previewed"
ui_mark
ui_step "profile offset 25 outward"        ui_choose "Panel Revolve input profile_offset_side" -1
ui_step "profile offset 25"                ui_type_in "Panel Revolve input profile_offset" "25"
ui_expect_new "carries a profile across the revolve axis" "the offset across the axis said in words"
ui_mark
ui_step "profile offset 1"                 ui_type_in "Panel Revolve input profile_offset" "1"
ui_step "Inward again"                     ui_choose "Panel Revolve input profile_offset_side" 1
ui_expect_new "Preview Revolve: ok" "previewed again"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "edited"
ui_expect_volume "Body [^(]* (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(ring_volume 18 10)" \
  "the square 1 mm smaller, its hole 1 mm larger"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI profile offset"

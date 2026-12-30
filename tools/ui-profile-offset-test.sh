#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/profile_offset.rs core/model/src/features/extrude.rs
# check-all sources: core/model/src/features/revolve.rs core/ffi-kernel/src/kernel/profile_offset.rs
# check-all sources: core/cpp/bridge/profile_offset.cpp geometry/src/profile_offset.cpp tools/cli
# check-all sources: geometry/src/face_extrude.cpp geometry/src/sweep.cpp core/cpp/bridge/face_extrude.cpp
# check-all sources: core/ffi-kernel/src/kernel/face_extrude.rs
# Profile offsets of a solid Extrude and Revolve (mitcad#3211, GitHub
# mitcad/Mitcad#975) through the real UI, on designs mitcad-cli makes: the
# plate and the ring's square in one, the faces' bodies in another.
#   - Extrude of a planar body face (mitcad#3903), in the Docked and the
#     Floating layout: a 40 x 30 x 20 block's top, -5 mm (Cut chosen by
#     itself), Profile Offset 3 mm Inward: a recess 34 x 24 with a rim of
#     3 mm (24000 -> 19920 mm3); 16 mm inward leaves nothing of the face,
#     which the panel says in words. A disc's top (20 mm diameter, 10 high),
#     15 mm (Join by itself), 2 mm Outward: a shaft of 24 mm on it; edited
#     to Inward, a shaft of 16 mm.
#   - Extrude of a 60 x 40 plate with a hole of 20 mm diameter (the newest
#     outline, the plate less its hole), 10 mm, Profile Offset 2 mm: the
#     preview and the committed body are the plate grown to 64 x 44 with a
#     hole of 16 mm (26149.38 mm3); edited to Inward, 56 x 36 with a hole
#     of 24 mm (15636.11 mm3). Saved, the file holds the offset; the design
#     opened again builds the same body, and its Extrude opens with the
#     offset and its direction: edited to 3 mm, the volume goes from the
#     saved one to 54 x 34 with a hole of 26 mm.
#   - In the design opened again, Revolve of the other sketch, a 20 x 20
#     square 20 mm from the Y axis with a hole of 8 mm diameter, apart from
#     the plate along the axis, a full turn: outward 1 mm, a 22 x 22 square
#     with a hole of 6 mm; inward, 18 x 18 with a hole of 10 mm (Pappus:
#     the centre 30 mm from the axis); 25 mm outward carries the square
#     across the axis, which the panel says in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-offset-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-profile-offset.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
PLATE=$WORK/plate.mitcad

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

# The ring's square (Sketch1, F1) and the plate (Sketch2, F2, the newest:
# Extrude takes it first).
cat > "$WORK/plate.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [20, 100], "width": 20, "height": 20},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, 110], "diameter": 8},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [30, 20], "diameter": 20}
]
EOF
"$CLI" run "$WORK/plate.json" --save "$PLATE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli plate"; }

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
ui_expect_volume "New body [^(]* (F3.b0): volume \([0-9.]*\) mm3" "$(plate_volume 64 44 16)" \
  "the plate 2 mm larger, its hole 2 mm smaller"

echo "--- Edited to Inward"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F3 with Extrude" "editing it"
ui_step "Inward (one down from Outward)"   ui_choose "Panel Extrude input profile_offset_side" 1
ui_expect_new "Extrude: Offset Direction = Inward" "Inward chosen"
ui_expect_new "Preview Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "edited"
ui_expect_volume "Body [^(]* (F3.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(plate_volume 56 36 24)" \
  "the plate 2 mm smaller, its hole 2 mm larger"
ui_save_if_changed "$PLATE"
ui_stop_app
expect_file "$PLATE" "[f['profile_offset'].get('inward') for f in doc['features'] if f.get('type') == 'extrude']" \
  "[True]" "the file holds the inward offset"

echo "--- Opened again"
ui_start_app --open "$PLATE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F3.b0" "the plate shown"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F3 with Extrude" "editing it"
ui_step "profile offset 3"                 ui_type_in "Panel Extrude input profile_offset" "3"
ui_expect_new "Preview Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "edited"
# From the saved inward 2 mm, still inward.
ui_expect_volume "Body [^(]* (F3.b0): volume $(plate_volume 56 36 24 | cut -c1-8)[0-9]* -> \([0-9.]*\) mm3" \
  "$(plate_volume 54 34 26)" "reopened inward, now 3 mm"

echo "--- Revolve about the Y axis, the ring's sketch"
ui_mark
ui_step "revolve (search)"                 ui_command "Revolve"
ui_expect_new "Command Revolve started" "Revolve started"
ui_expect_new "Revolve Profiles: 1 profile" "the square less its hole is the profile"
ui_expect_new " of F1]" "of the unused sketch, not the plate's"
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
ui_expect_volume "New body [^(]* (F4.b0): volume \([0-9.]*\) mm3" "$(ring_volume 22 6)" "the square 1 mm larger"

ui_mark
ui_step "edit Revolve1 (double-click)"     ui_double_click_logged "Timeline Revolve1"
ui_expect_new "Editing F4 with Revolve" "editing it"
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
ui_expect_new "Edited F4" "edited"
ui_expect_volume "Body [^(]* (F4.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(ring_volume 18 10)" \
  "the square 1 mm smaller, its hole 1 mm larger"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

# Faces of bodies (mitcad#3903): a 40 x 30 x 20 block (F2.b0) and a disc of
# 20 mm diameter, 10 high (F4.b0), beside it.
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
BLOCK_TOP="F2:end($R)"
DISC_TOP='F4:end(r{c1})'
FACES=$WORK/faces.mitcad
cat > "$WORK/faces.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"expect": {"body": "Body1", "volume": 24000, "tolerance": 1e-9}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [80, 15], "diameter": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/faces.json" --save "$FACES" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli faces"; }

# disc_volume diameter: the disc with a shaft of that diameter 15 mm on it.
disc_volume() {
  awk -v d="$1" 'BEGIN { pi = 3.14159265358979; printf "%.6f", pi * 100 * 10 + pi * d * d / 4 * 15 }'
}

# select_face body face: Offset Face started and cancelled for the faces'
# pick places, then the face clicked.
select_face() {
  local at
  ui_mark
  ui_step "offset face (search)"           ui_command "Offset Face"
  ui_expect_new "Pick places:" "where the faces are picked"
  ui_step "cancel it (Esc)"                ui_key Escape
  at=$(ui_pick_at "face $1/$2")
  ui_mark
  ui_step "select $2"                      xdotool mousemove $at click 1
  ui_expect_new "Selected: 1 face [face $2 of $1" "the face selected"
}

# face_offsets layout app-arguments...: the faces' offsets in a layout.
face_offsets() {
  local layout=$1 file=$WORK/faces-$1.mitcad
  shift
  cp "$FACES" "$file"
  echo "=== Extrude of a body face with a profile offset, $layout"
  ui_start_app "$@" --open "$file"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: F2.b0, F4.b0" "the block and the disc shown"

  echo "--- The block's top, a recess 3 mm inward"
  select_face F2.b0 "$BLOCK_TOP"
  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 face [face $BLOCK_TOP of F2.b0" "the top is the profile"
  ui_step "distance -5"                    ui_type_in "Panel Extrude input distance" "-5"
  ui_expect_new "Extrude: automatic Operation = Cut" "Cut: into the block"
  ui_mark
  ui_step "profile offset 3"               ui_type_in "Panel Extrude input profile_offset" "3"
  ui_expect_new "Extrude Profile Offset: 3 = 3 mm" "the face's offset typed"
  ui_step "Inward (one down from Outward)" ui_choose "Panel Extrude input profile_offset_side" 1
  ui_expect_new "Extrude: Offset Direction = Inward" "Inward chosen"
  ui_expect_new "Preview Extrude: ok" "the recess previewed"
  ui_mark
  ui_step "profile offset 16"              ui_type_in "Panel Extrude input profile_offset" "16"
  ui_expect_new "nothing of it would be left" "an offset that leaves nothing said in words"
  ui_mark
  ui_step "profile offset 3 again"         ui_type_in "Panel Extrude input profile_offset" "3"
  ui_expect_new "Preview Extrude: ok" "the recess previewed again"
  ui_focus_main
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added extrude (Cut), distance -5, of a face, profiles offset 3 mm inward" "the recess added"
  ui_expect_volume "Body [^(]* (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 19920 \
    "a recess 34 x 24 x 5 with a rim of 3 mm"
  ui_step "clear the selection (Esc)"      ui_key Escape

  echo "--- The disc's top, a shaft 2 mm outward"
  select_face F4.b0 "$DISC_TOP"
  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 face [face $DISC_TOP of F4.b0" "the disc's top is the profile"
  ui_step "distance 15"                    ui_type_in "Panel Extrude input distance" "15"
  ui_expect_new "Extrude: automatic Operation = Join" "Join: out of the disc"
  ui_mark
  ui_step "profile offset 2"               ui_type_in "Panel Extrude input profile_offset" "2"
  ui_expect_new "Preview Extrude: ok" "the shaft previewed"
  ui_focus_main
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added extrude (Join), distance 15, of a face, profiles offset 2 mm outward" "the shaft added"
  ui_expect_volume "Body [^(]* (F4.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(disc_volume 24)" \
    "a shaft of 24 mm on the disc"
  ui_step "clear the selection (Esc)"      ui_key Escape

  echo "--- Edited to Inward"
  ui_mark
  ui_step "edit Extrude4 (double-click)"   ui_double_click_logged "Timeline Extrude4"
  ui_expect_new "Editing F6 with Extrude" "editing the shaft"
  ui_expect_new "Extrude Profiles: 1 face [face $DISC_TOP of F4.b0" "with its face"
  ui_step "Inward (one down from Outward)" ui_choose "Panel Extrude input profile_offset_side" 1
  ui_expect_new "Extrude: Offset Direction = Inward" "Inward chosen"
  ui_expect_new "Preview Extrude: ok" "the edit previewed"
  ui_focus_main
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F6" "edited"
  ui_expect_volume "Body [^(]* (F4.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(disc_volume 16)" \
    "a shaft of 16 mm on the disc"
  ui_save_if_changed "$file"
  ui_stop_app
  expect_file "$file" \
    "[f['profile_offset'].get('inward', False) for f in doc['features'] if 'profile_face' in f]" \
    "[True, True]" "the file holds the faces' offsets, both inward"
}

if ui_layout_part docked; then
  face_offsets Docked --chrome=docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  face_offsets Floating --chrome=floating
fi
ui_finish "UI profile offset"

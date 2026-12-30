#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/joints.rs
# check-all sources: core/model/src/features/joint.rs core/model-api/src/joints.rs tools/cli
# The As-Built Joint panel's Slide Direction (mitcad#3914, follow-up of
# mitcad#3856, GitHub mitcad/Mitcad#1286) through the real UI, in the
# Floating and the Docked layout, on a design mitcad-cli makes: Frame:1 (a
# 60 x 60 x 10 block, grounded) and Rack:1 turned 30 degrees about Z and
# moved away, with a 40 x 10 x 5 block (its long top edge along its own X,
# along no axis of the frame), a round boss (a body whose rim is a circle)
# and a construction axis along its own X:
#   - As-Built Joint of the rack (A) to the frame (B), Type Slider: Slide
#     Direction shows; a click on the boss's circular rim is not taken and
#     the status bar says why in words; the rack's long edge is taken, the
#     preview's arrow points along it, Reverse turns the arrow over; OK.
#     The saved design, checked by mitcad-cli: the joint keeps the edge,
#     reversed, and the rack driven 10 mm slides along the edge the way the
#     arrow showed.
#   - The joint edited from the browser: the edge and Reverse come back
#     (the arrow as it was); the construction axis picked instead, its
#     arrow along the axis, reversed; OK. The saved design: the joint keeps
#     the axis, and the rack slides along it.
#
# Kept in the tests' cleanup: no other test tells what Slide Direction
# takes, draws and saves.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-as-built-slide-direction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-as-built-slide-direction.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# The rack's long top edge (its sketch's first line, along its own X).
EDGE="edge F4.b0/E{F4:end($RECT)|F4:side(c1[c4,c2])}"
# The boss's top rim, a circle.
RIM="refused edge F6.b0/E{F6:end(r{c1})|"
ARROW="Preview marker direction As-Built Joint Slide direction: "

# Frame (C1, Frame:1 O1): Sketch1 F1, Extrude1 F2 (body Frame). Rack (C2,
# Rack:1 O2, turned 30 degrees about Z): Sketch2 F3, Extrude2 F4 (body
# Rack, the block), Sketch3 F5, Extrude3 F6 (Body1, the boss), Axis1 F7
# (along the rack's X). The joint is F8.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Frame"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 60},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Rack",
   "transform": {"translation": [80, 10, 0], "rotation": {"axis": [0, 0, 1], "angle": 0.5235987755982988}}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 40, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [20, 5], "diameter": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 12}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_axis",
    "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [1, 0, 0]}}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Frame:1"}
]
EOF

# The block's centre, (20, 5, 2.5) in the rack, where the rack is placed.
CX=94.82050807568877
CY=24.330127018922195
CZ=2.5
COS=0.8660254037844387
SIN=0.5

# check FILE "description" expectations...: the saved design opened by
# mitcad-cli, with the script's commands and expectations (reference/core.md,
# "Scripts").
check() {
  local file=$1 description=$2
  shift 2
  local IFS=,
  echo "[$*]" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$file" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

# arrow: the way the Slide direction arrow last pointed ("x,y,z").
arrow() {
  grep -F "$ARROW" "$UI_LOG" | tail -1 | sed "s/.*: //"
}

# The rack's block driven 10 mm along the slide: its centre moved 10 mm
# the way `sign` (1 or -1) times the rack's X points.
moved_block() {
  awk -v s="$1" -v cx="$CX" -v cy="$CY" -v cz="$CZ" -v c="$COS" -v n="$SIN" \
    'BEGIN { printf "[%.9f, %.9f, %.9f]", cx + 10 * s * c, cy + 10 * s * n, cz }'
}

# show_axis_row NAME: the rack's Axis1 in sight in the browser. Where the
# rows do not all fit (Docked: the browser opens folded), the frame's row
# is folded and the rack's and its Construction folder opened by their
# arrows, each only when needed.
show_axis_row() {
  local axis="Browser Root/Rack:1/Construction/Axis1"
  ui_sync
  ui_place_valid "$axis" && return 0
  if ui_place_valid "Browser Root/Frame:1/Origin"; then
    ui_mark
    ui_step "fold the frame's row"         ui_click_logged "Browser arrow Root/Frame:1"
    ui_expect_new "Browser Root/Frame:1/Origin out of sight" "$1: the frame's row folded"
    ui_sync
  fi
  if ! ui_place_valid "Browser Root/Rack:1/Origin"; then
    ui_mark
    ui_step "open the rack's row"          ui_click_logged "Browser arrow Root/Rack:1"
    ui_expect_new "Browser Root/Rack:1/Origin at" "$1: the rack's row open"
    ui_sync
  fi
  if ! ui_place_valid "$axis" && ui_place_valid "Browser arrow Root/Rack:1/Construction"; then
    ui_mark
    ui_step "open the rack's Construction" ui_click_logged "Browser arrow Root/Rack:1/Construction"
    ui_expect_new "$axis at" "$1: the rack's Construction open"
    ui_sync
  fi
  ui_place_valid "$axis" || ui_fail "$1: the rack's Axis1 is not in sight in the browser"
}

# slide NAME [app arguments]: the steps in one layout, on a new copy of the
# design in a folder of its own.
slide() {
  local name=$1 file before way reversed sign
  shift
  echo "=== As-Built Joint Slide Direction, $name"
  mkdir -p "$WORK/$name"
  file=$WORK/$name/slide-direction.mitcad
  "$CLI" run "$WORK/model.json" --save "$file" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
  ui_start_app "$@" --open "$file"
  ui_step "fit (F6)"                       ui_key F6

  echo "--- $name: As-Built Joint of the rack to the frame, a slider along the rack's edge"
  ui_mark
  ui_step "as-built joint (search)"        ui_command "As-Built Joint"
  ui_expect_new "Command As-Built Joint started" "$name: As-Built Joint started"
  ui_step "the rack in the browser"        ui_click_logged "Browser Root/Rack:1"
  ui_expect_log "As-Built Joint Component A: 1 component [component C2 in O2]" "$name: A is the rack"
  ui_step "the frame in the browser"       ui_click_logged "Browser Root/Frame:1"
  ui_expect_log "As-Built Joint Component B: 1 component [component C1 in O1]" "$name: B is the frame"
  ui_expect_log "Preview As-Built Joint: ok" "$name: previewed"
  ui_mark
  ui_step "slider"                         ui_click_logged "Panel As-Built Joint input kind=slider"
  ui_expect_new "As-Built Joint: Type = Slider" "$name: a slider"
  ui_expect_new "Panel As-Built Joint input slide_direction at" "$name: Slide Direction shows for a slider"
  ui_mark
  ui_step "the Slide Direction input"      ui_click_logged "Panel As-Built Joint input slide_direction"
  ui_expect_new "Pick places:" "$name: Slide Direction logs where its picks are"
  ui_expect_log "Pick refused edge F6.b0/E{F6:end(r{c1})|" "$name: the boss's circular rim is a refused pick"
  ui_mark
  ui_step "click the boss's circular rim"  ui_click_pick "$RIM"
  ui_expect_new "not taken: Not a straight line: a slider slides along a straight edge, a sketch line or an axis." \
    "$name: the circular rim is not taken, in words"
  grep -q "^As-Built Joint Slide Direction: 1 " "$UI_LOG" && ui_fail "$name: the circular rim was taken"
  ui_mark
  ui_step "pick the rack's long edge"      ui_click_pick "$EDGE"
  ui_expect_new "As-Built Joint Slide Direction: 1 edge [edge " "$name: Slide Direction on the rack's edge"
  ui_expect_new "Preview As-Built Joint: ok" "$name: previewed along the edge"
  ui_expect_log "Panel As-Built Joint input slide_reverse at" "$name: Reverse shows with a line"
  ui_expect_new "$ARROW" "$name: the preview shows the slide's arrow"
  ui_sync
  way=$(arrow)
  case $way in
    0.866,0.500,0.000) sign=1 ;;
    -0.866,-0.500,0.000) sign=-1 ;;
    *) ui_fail "$name: the arrow points $way, not along the rack's edge (+-0.866,0.500,0)" ;;
  esac
  echo "ok   $name: the arrow points along the rack's edge ($way)"
  reversed=$(awk -F, '{ for (i = 1; i <= 3; i++) { v = -$i; if (v == 0) v = 0; printf "%s%.3f", (i > 1 ? "," : ""), v } }' <<< "$way")
  ui_mark
  ui_step "reverse"                        ui_click_logged "Panel As-Built Joint input slide_reverse"
  ui_expect_new "As-Built Joint: Reverse = on" "$name: reversed"
  ui_expect_new "$ARROW$reversed" "$name: Reverse turned the arrow over"
  ui_expect_new "Preview As-Built Joint: ok" "$name: previewed the other way"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added as-built joint AsBuiltJoint1 (slider): " "$name: the slider added"
  ui_expect_new "Added As-Built Joint as F8" "$name: AsBuiltJoint1 is F8"
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved"
  check "$file" "$name: the joint keeps the edge, reversed, and slides the rack along it the way the arrow showed" \
    '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "AsBuiltJoint1", "kind": "slider", "slide_direction": {"occurrence": "Rack:1", "geometry": {"body": "F4.b0"}}, "slide_reverse": true}]}}}' \
    '{"expect": {"occurrence": "Rack:1", "body": "Rack", "center": ['"$CX, $CY, $CZ"'], "tolerance": 1e-6}}' \
    '{"cmd": "drive_joint", "joint": "F8", "values": {"tz": 10}}' \
    '{"expect": {"occurrence": "Rack:1", "body": "Rack", "center": '"$(moved_block $((-sign)))"', "tolerance": 1e-6}}'

  echo "--- $name: AsBuiltJoint1 edited from the browser: the edge and Reverse come back; the axis instead"
  ui_mark
  ui_step "AsBuiltJoint1's menu"           ui_click_logged "Browser Root/Joints/AsBuiltJoint1" 3
  ui_expect_new "Context menu: Edit AsBuiltJoint1" "$name: the joint's menu offers Edit"
  ui_step "edit"                           ui_menu_choose "Edit AsBuiltJoint1"
  ui_expect_new "Editing F8 with As-Built Joint" "$name: editing AsBuiltJoint1"
  ui_expect_new "As-Built Joint Slide Direction: 1 edge [edge " "$name: Slide Direction came from the joint"
  ui_expect_new "Panel As-Built Joint input slide_reverse at" "$name: Reverse shows"
  ui_expect_new "$ARROW$reversed" "$name: Reverse came from the joint (the arrow as it was)"
  ui_sync
  [[ $(grep -F "Panel As-Built Joint input slide_reverse at" "$UI_LOG" | tail -1) == *"(hidden)" ]] &&
    ui_fail "$name: Reverse is hidden in the edited joint's panel"
  show_axis_row "$name"
  ui_mark
  ui_step "the Slide Direction input"      ui_click_logged "Panel As-Built Joint input slide_direction"
  ui_step "the rack's Axis1 in the browser" ui_click_logged "Browser Root/Rack:1/Construction/Axis1"
  ui_expect_new "As-Built Joint Slide Direction: 1 axis [axis F7 in O2]" "$name: Slide Direction on the rack's axis"
  ui_expect_new "${ARROW}-0.866,-0.500,0.000" "$name: the arrow along the axis, reversed"
  ui_expect_new "Preview As-Built Joint: ok" "$name: previewed along the axis"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F8" "$name: AsBuiltJoint1 edited"
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved again"
  check "$file" "$name: the joint keeps the axis, reversed, and slides the rack along it" \
    '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "AsBuiltJoint1", "kind": "slider", "slide_direction": {"occurrence": "Rack:1", "geometry": "F7"}, "slide_reverse": true}]}}}' \
    '{"cmd": "drive_joint", "joint": "F8", "values": {"tz": 10}}' \
    '{"expect": {"occurrence": "Rack:1", "body": "Rack", "center": '"$(moved_block -1)"', "tolerance": 1e-6}}'
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$name: a recompute failed"
  ui_stop_app
}

ui_start_display
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  slide "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  slide "Docked" --chrome=docked
fi
ui_finish "UI As-Built Joint Slide Direction"

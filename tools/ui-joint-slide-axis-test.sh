#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/joints.rs tools/cli
# A slider's axis in the preview (mitcad#4418, MitCad Cloud report 1674):
# Slide Along names an axis of the joint's frame, and the preview shows it
# as a captioned arrow (Slide X, Slide Y or Slide Z) at the joint's origin,
# the way the slider moves as the slide's value grows. Through the real
# UI, on designs mitcad-cli makes: Post:1 (a 20 x 20 x 100 post standing
# at the origin) and Block:1 (a 30 x 30 x 20 block at x = 100); origin A on
# the block's front face (its normal the design's -Y), origin B on the
# post's right face (its normal the design's +X: the joint's X along the
# design's Y, its Y up, its Z along the design's X), Flip on.
#   - Floating, the post grounded (the preview moves the block, A's side):
#     As-Built Joint of the block to the post, Type Slider: the arrow on
#     the post's coordinates follows Slide Along; with the post's right
#     face as Motion Origin, on that face's frame; gone for a revolute
#     joint; with a Slide Direction only the Slide direction arrow. Then
#     Joint: Slide Along Z, X and Y with Angle 0 and 90 deg, each arrow
#     along origin B's axis (Angle turns A's side, not the slide); gone for
#     a revolute joint and back for the slider; OK. The saved design,
#     checked by mitcad-cli: the joint as chosen, and the block driven
#     10 mm along the slide moves the way the arrow showed.
#   - Docked, the block grounded (the preview moves the post, B's side):
#     the same six arrows, now on origin A's frame: they point where the
#     post goes as the value grows, which Angle turns.
#   - Every arrow of both designs checked against the motion by
#     mitcad-cli: a slider of that axis and angle, driven from 0 to 10 mm,
#     moves the side that moves 10 mm the way the arrow points.
#   - The reporter's design (MitCad Cloud report 1674; the archive and its
#     design found by their content ids under MITCAD_MITCAD_REPORTED, never
#     committed; skipped without the folder, failed when the folder has
#     neither): its slider joint edited from the timeline shows Slide Y
#     along the tube (the design's Z), and Slide Z across it along the
#     design's X; cancelled.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-slide-axis-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-joint-slide-axis.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Origin A: the block's front face (y = 0 of the block, normal -Y).
A_FACE='F4:side(c1[c4,c2])'
# Origin B: the post's right face (x = 20, normal +X).
B_FACE='F2:side(c2[c1,c3])'
# The post's top front edge, along the design's X.
EDGE="edge F2.b0/E{F2:end($RECT)|F2:side(c1[c4,c2])}"

# model GROUNDED: the design, with Post:1 or Block:1 grounded. Post (C1,
# Post:1 O1): Sketch1 F1, Extrude1 F2 (Body1); Block (C2, Block:1 O2):
# Sketch2 F3, Extrude2 F4 (Body2). A joint added next is F5.
model() {
  sed -e "s/RECT/$RECT/g" -e "s/GROUNDED/$1/" << 'EOF'
[
  {"cmd": "create_component", "name": "Post"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 100}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Block", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 30, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "GROUNDED"}
]
EOF
}

# The arrows (x,y,z, rounded as the log gives them) per slide axis and
# angle. Post grounded: origin B's axes, whatever the angle (X along the
# design's Y, Y up, Z along the design's X).
declare -A POST_HELD=(
  [x0]="0.000,1.000,0.000" [y0]="0.000,0.000,1.000" [z0]="1.000,0.000,0.000"
  [x90]="0.000,1.000,0.000" [y90]="0.000,0.000,1.000" [z90]="1.000,0.000,0.000"
)
# Block grounded: where the post goes, against origin B's axes, which
# Angle turns against origin A's (A's frame: X the design's X, Y up, Z
# the design's -Y).
declare -A BLOCK_HELD=(
  [x0]="-1.000,0.000,0.000" [y0]="0.000,0.000,1.000" [z0]="0.000,-1.000,0.000"
  [x90]="0.000,0.000,-1.000" [y90]="-1.000,0.000,0.000" [z90]="0.000,-1.000,0.000"
)
# Where the side that moves has its body's centre with the slide at 0:
# the block against the post's right face, or the post against the
# block's front face.
BLOCK_AT="35, 10, 50"
POST_AT="115, -10, 10"

# check FILE "description" expectations...: the design opened by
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

# moved CENTRE ARROW: the centre "x, y, z" 10 mm the way the arrow
# "x,y,z" points, as a JSON array.
moved() {
  awk -v c="$1" -v a="$2" 'BEGIN {
    split(c, p, ", "); split(a, d, ",")
    printf "[%.6f, %.6f, %.6f]", p[1] + 10 * d[1], p[2] + 10 * d[2], p[3] + 10 * d[3] }'
}

# slides FILE OCCURRENCE BODY CENTRE AXIS ANGLE ARROW: a slider of that
# axis and angle (degrees) added by mitcad-cli on the design, driven from
# 0 to 10 mm, moves the side that moves 10 mm the way the arrow points.
slides() {
  local file=$1 occurrence=$2 body=$3 centre=$4 axis=$5 angle=$6 way=$7
  check "$file" "Slide ${axis^^} at $angle deg moves $occurrence along $way" \
    '{"cmd": "add_joint", "kind": "slider", "slide_axis": "'"$axis"'", "flip": true, "angle": "'"$angle"' deg",
      "a": {"occurrence": "Block:1", "geometry": {"body": "F4.b0", "face": "'"$A_FACE"'"}},
      "b": {"occurrence": "Post:1", "geometry": {"body": "F2.b0", "face": "'"$B_FACE"'"}}}' \
    '{"cmd": "drive_joint", "joint": "F5", "values": {"t'"$axis"'": 0}}' \
    '{"expect": {"occurrence": "'"$occurrence"'", "body": "'"$body"'", "center": ['"$centre"'], "tolerance": 1e-6}}' \
    '{"cmd": "drive_joint", "joint": "F5", "values": {"t'"$axis"'": 10}}' \
    '{"expect": {"occurrence": "'"$occurrence"'", "body": "'"$body"'", "center": '"$(moved "$centre" "$way")"', "tolerance": 1e-6}}'
}

# last_arrow COMMAND: the last slide arrow COMMAND's preview showed,
# "Slide <axis>: x,y,z".
last_arrow() {
  grep -F "Preview marker direction $1 Slide " "$UI_LOG" | tail -1 | sed "s/^.* $1 //"
}

# expect_arrow COMMAND AXIS WAY "description": the preview's slide arrow,
# captioned Slide <AXIS>, points WAY ("x,y,z"); its log is read again after
# each sync until it does (a changed input's arrow comes with its
# preview).
expect_arrow() {
  local command=$1 axis=$2 way=$3 got=""
  for _ in $(seq 1 30); do
    ui_sync
    got=$(last_arrow "$command")
    [ "$got" = "Slide $axis: $way" ] && break
  done
  [ "$got" = "Slide $axis: $way" ] || ui_fail "$4: the arrow is '$got', not 'Slide $axis: $way'"
  grep -F "Preview marker caption $command: " "$UI_LOG" | tail -1 | grep -qF ": Slide $axis" ||
    ui_fail "$4: the arrow is not captioned Slide $axis"
  echo "ok   $4 (Slide $axis: $way)"
}

# no_arrow COMMAND AFTER "description": no slide arrow of COMMAND logged
# after the last log line holding AFTER.
no_arrow() {
  local from
  ui_sync
  from=$(grep -nF -- "$2" "$UI_LOG" | tail -1 | cut -d: -f1)
  [ -n "$from" ] || ui_fail "$3: '$2' not logged"
  tail -n +"$from" "$UI_LOG" | grep -qE "Preview marker direction $1 Slide [XYZ]:" &&
    ui_fail "$3: a slide arrow is still shown"
  echo "ok   $3"
}

# axis_and_angle NAME TABLE: Joint's arrows for Slide Along Z, X and Y at
# Angle 0, then Y, X and Z at Angle 90 deg, as TABLE gives them.
axis_and_angle() {
  local name=$1
  local -n table=$2
  expect_arrow Joint Z "${table[z0]}" "$name: Slide Z at Angle 0"
  ui_step "slide along X"                  ui_choose_text "Panel Joint input slide_axis" "X"
  ui_expect_log "Joint: Slide Along = X" "$name: Slide Along X"
  expect_arrow Joint X "${table[x0]}" "$name: Slide X at Angle 0"
  ui_step "slide along Y"                  ui_choose_text "Panel Joint input slide_axis" "Y"
  ui_expect_log "Joint: Slide Along = Y" "$name: Slide Along Y"
  expect_arrow Joint Y "${table[y0]}" "$name: Slide Y at Angle 0"
  ui_mark
  ui_step "angle 90"                       ui_type_in "Panel Joint input angle" "90 deg"
  ui_expect_new "Preview Joint: ok" "$name: previewed at Angle 90 deg"
  expect_arrow Joint Y "${table[y90]}" "$name: Slide Y at Angle 90 deg"
  ui_step "slide along X"                  ui_choose_text "Panel Joint input slide_axis" "X"
  expect_arrow Joint X "${table[x90]}" "$name: Slide X at Angle 90 deg"
  ui_step "slide along Z"                  ui_choose_text "Panel Joint input slide_axis" "Z"
  expect_arrow Joint Z "${table[z90]}" "$name: Slide Z at Angle 90 deg"
}

# joint NAME: Joint of the block's front face (A) to the post's right
# face (B), a flipped slider, in the app as started.
joint() {
  local name=$1
  ui_mark
  ui_step "joint (J)"                      ui_key j
  ui_expect_new "Command Joint started" "$name: Joint started"
  ui_expect_new "Pick places:" "$name: Joint logs where its picks are"
  ui_step "pick the block's front face"    ui_click_pick "face F4.b0/$A_FACE"
  ui_expect_log "Joint Origin A: 1 face [face $A_FACE of F4.b0 in O2]" "$name: origin A on the block"
  ui_mark
  ui_step "pick the post's right face"     ui_click_pick "face F2.b0/$B_FACE"
  ui_expect_log "Joint Origin B: 1 face [face $B_FACE of F2.b0 in O1]" "$name: origin B on the post"
  ui_expect_new "Preview Joint: ok" "$name: previewed"
  ui_step "flip"                           ui_click_logged "Panel Joint input flip"
  ui_expect_log "Joint: Flip = on" "$name: flipped"
  grep -qE "Preview marker direction Joint Slide [XYZ]:" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "$name: a rigid joint shows a slide arrow"
  ui_step "slider"                         ui_choose_text "Panel Joint input kind" "Slider"
  ui_expect_log "Joint: Type = Slider" "$name: a slider"
}

echo "=== The post grounded, Floating"
model "Post:1" > "$WORK/post-held.json"
"$CLI" run "$WORK/post-held.json" --save "$WORK/post-held.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
cp "$WORK/post-held.mitcad" "$WORK/post-joint.mitcad"
ui_start_display
ui_start_app --chrome=floating --open "$WORK/post-joint.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- As-Built Joint of the block to the post, a slider"
ui_mark
ui_step "as-built joint (search)"          ui_command "As-Built Joint"
ui_expect_new "Command As-Built Joint started" "As-Built Joint started"
ui_step "the block in the browser"         ui_click_logged "Browser Root/Block:1"
ui_expect_log "As-Built Joint Component A: 1 component [component C2 in O2]" "A is the block"
ui_step "the post in the browser"          ui_click_logged "Browser Root/Post:1"
ui_expect_log "As-Built Joint Component B: 1 component [component C1 in O1]" "B is the post"
ui_expect_log "Preview As-Built Joint: ok" "previewed"
ui_step "slider"                           ui_choose_text "Panel As-Built Joint input kind" "Slider"
ui_expect_log "As-Built Joint: Type = Slider" "a slider"
expect_arrow "As-Built Joint" Z "0.000,0.000,1.000" "As-Built Joint on the post's coordinates"
ui_step "slide along X"                    ui_choose_text "Panel As-Built Joint input slide_axis" "X"
expect_arrow "As-Built Joint" X "1.000,0.000,0.000" "As-Built Joint on the post's coordinates"
ui_mark
ui_step "the Motion Origin input"          ui_click_logged "Panel As-Built Joint input origin"
ui_expect_new "Pick places:" "Motion Origin logs where its picks are"
ui_step "pick the post's right face"       ui_click_pick "face F2.b0/$B_FACE"
ui_expect_log "As-Built Joint Motion Origin: 1 face [face $B_FACE of F2.b0 in O1]" "Motion Origin on the post's face"
expect_arrow "As-Built Joint" X "0.000,1.000,0.000" "As-Built Joint on the Motion Origin's frame"
ui_step "slide along Y"                    ui_choose_text "Panel As-Built Joint input slide_axis" "Y"
expect_arrow "As-Built Joint" Y "0.000,0.000,1.000" "As-Built Joint on the Motion Origin's frame"
ui_step "revolute"                         ui_choose_text "Panel As-Built Joint input kind" "Revolute"
ui_expect_log "As-Built Joint: Type = Revolute" "a revolute as-built joint"
no_arrow "As-Built Joint" "As-Built Joint: Type = Revolute" "no slide arrow for a revolute as-built joint"
ui_step "slider again"                     ui_choose_text "Panel As-Built Joint input kind" "Slider"
expect_arrow "As-Built Joint" Y "0.000,0.000,1.000" "the arrow back for the slider"
ui_mark
ui_step "the Slide Direction input"        ui_click_logged "Panel As-Built Joint input slide_direction"
ui_expect_new "Pick places:" "Slide Direction logs where its picks are"
ui_step "pick the post's top edge"         ui_click_pick "$EDGE"
ui_expect_new "As-Built Joint Slide Direction: 1 edge [edge " "Slide Direction on the post's edge"
ui_expect_new "Preview marker direction As-Built Joint Slide direction: " "the Slide direction arrow on the edge"
no_arrow "As-Built Joint" "As-Built Joint Slide Direction: 1 edge [edge " "only the Slide direction arrow with a picked line"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command As-Built Joint cancelled" "As-Built Joint cancelled"

echo "--- Joint: Slide Along and Angle, the block moved onto the post"
joint "Post grounded"
axis_and_angle "Post grounded" POST_HELD
ui_mark
ui_step "revolute"                         ui_choose_text "Panel Joint input kind" "Revolute"
ui_expect_log "Joint: Type = Revolute" "a revolute joint"
no_arrow Joint "Joint: Type = Revolute" "no slide arrow for a revolute joint"
ui_step "cylindrical"                      ui_choose_text "Panel Joint input kind" "Cylindrical"
ui_expect_log "Joint: Type = Cylindrical" "a cylindrical joint"
no_arrow Joint "Joint: Type = Cylindrical" "no slide arrow for a cylindrical joint"
ui_step "slider again"                     ui_choose_text "Panel Joint input kind" "Slider"
expect_arrow Joint Z "${POST_HELD[z90]}" "the arrow back for the slider"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added joint Joint1 (slider): " "the slider added"
ui_expect_new "Added Joint as F5" "Joint1 is F5"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $WORK/post-joint.mitcad" "saved"
check "$WORK/post-joint.mitcad" "the joint as chosen; the block slides the way the arrow showed" \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "kind": "slider", "slide_axis": "z", "motions": ["tz"]}]}}}' \
  '{"cmd": "drive_joint", "joint": "F5", "values": {"tz": 0}}' \
  '{"expect": {"occurrence": "Block:1", "body": "Body2", "center": ['"$BLOCK_AT"'], "tolerance": 1e-6}}' \
  '{"cmd": "drive_joint", "joint": "F5", "values": {"tz": 10}}' \
  '{"expect": {"occurrence": "Block:1", "body": "Body2", "center": '"$(moved "$BLOCK_AT" "${POST_HELD[z90]}")"', "tolerance": 1e-6}}'
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== The block grounded, Docked"
model "Block:1" > "$WORK/block-held.json"
"$CLI" run "$WORK/block-held.json" --save "$WORK/block-held.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
cp "$WORK/block-held.mitcad" "$WORK/block-joint.mitcad"
ui_start_app --chrome=docked --open "$WORK/block-joint.mitcad"
ui_step "fit (F6)"                         ui_key F6
joint "Block grounded"
ui_expect_log "Preview Joint moves O1" "Block grounded: the preview moves the post"
axis_and_angle "Block grounded" BLOCK_HELD
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Joint cancelled" "Joint cancelled"
ui_stop_app

echo "=== Every arrow against the motion (mitcad-cli)"
for key in x0 y0 z0 x90 y90 z90; do
  slides "$WORK/post-held.mitcad" "Block:1" Body2 "$BLOCK_AT" "${key:0:1}" "${key:1}" "${POST_HELD[$key]}"
  slides "$WORK/block-held.mitcad" "Post:1" Body1 "$POST_AT" "${key:0:1}" "${key:1}" "${BLOCK_HELD[$key]}"
done

# The reporter's design: in its archive (dc7df6bf), or filed unpacked
# (6ee3f3a1).
content_id() {
  sha256sum "$1" | cut -c1-8
}
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1674"
mkdir -p "$WORK/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = dc7df6bf ]; then
    (cd "$WORK/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 6ee3f3a1 ] && { design=$candidate; break; }
done < <(find "$WORK/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
# The test files have the report's folder: a design not found there is a
# failure, not a skip.
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive dc7df6bf nor the design 6ee3f3a1"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1674)"
else
  echo "=== The reporter's design: its slider joint edited"
  cp "$design" "$WORK/reported.mitcad"
  UI_WINDOW_WAIT=180 ui_start_app --chrome=floating --open "$WORK/reported.mitcad"
  for _ in $(seq 1 900); do
    grep -qF -- "Opened $WORK/reported.mitcad" "$UI_LOG" && break
    sleep 0.2
  done
  ui_expect_log "Opened $WORK/reported.mitcad" "the reported design opened"
  ui_wait_idle
  ui_sync
  ui_place_valid "Timeline Joint12" || ui_fail "the slider joint is not in sight in the timeline"
  ui_mark
  ui_step "double-click the slider joint"  ui_double_click_logged "Timeline Joint12"
  ui_expect_new "Editing F33 with Joint" "editing the reporter's slider joint" 60
  ui_expect_new "Preview Joint: ok" "previewed" 60
  # Origin B on the tube's side face, whose normal is along the design's
  # X: the joint's Y along the tube, its Z across it.
  way=""
  for _ in $(seq 1 30); do
    ui_sync
    way=$(last_arrow Joint)
    case $way in "Slide Y: 0.000,0.000,1.000" | "Slide Y: 0.000,0.000,-1.000") break ;; esac
  done
  case $way in
    "Slide Y: 0.000,0.000,1.000" | "Slide Y: 0.000,0.000,-1.000") echo "ok   Slide Y along the tube ($way)" ;;
    *) ui_fail "the reporter's Slide Y arrow is '$way', not along the tube (the design's Z)" ;;
  esac
  ui_step "slide along Z"                  ui_choose_text "Panel Joint input slide_axis" "Z"
  for _ in $(seq 1 30); do
    ui_sync
    way=$(last_arrow Joint)
    case $way in "Slide Z: 1.000,0.000,0.000" | "Slide Z: -1.000,0.000,0.000") break ;; esac
  done
  case $way in
    "Slide Z: 1.000,0.000,0.000" | "Slide Z: -1.000,0.000,0.000") echo "ok   Slide Z across the tube ($way)" ;;
    *) ui_fail "the reporter's Slide Z arrow is '$way', not along the design's X" ;;
  esac
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Joint cancelled" "the edit cancelled"
  ui_stop_app
fi
ui_finish "UI Joint slide axis arrow"

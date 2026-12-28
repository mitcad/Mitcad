#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/OcctViewer.hpp app/view
# Picking edges next to faces (mitcad#29) through the real UI, on an L
# bracket: a 60 x 40 x 5 mm floor (Box1, F1) and a 60 x 5 x 40 mm wall at
# its back (Box2, F2, joined), seen from the front and above (the
# orientation cube's front-top edge), where its edges along X run across
# the view and both faces beside each edge are in sight:
#   - In Fillet's Edges input (edges and faces), a click 4 logical pixels
#     above and below an edge picks the edge, not the face there: on the
#     inside (concave) corner between the floor and the wall, where the
#     faces are nearer the eye than the edge, and on two outside (convex)
#     edges. The hover there highlights the edge, as the click picks it.
#   - A click in a face's middle still picks the face.
#   - In Fillet and Chamfer, a picked face leaves its edges available
#     (mitcad#669); each click waits for the preview's final display meshes,
#     and the previews' times are printed ("time ...", mitcad#1005).
# In three parts (UI_PICK_PART), each a test of its own with one start of the
# application, so that each stays within 100 s on a loaded machine
# (mitcad#6239):
#   edges    this test, ui-pick: the clicks beside the edges at device pixel
#            ratio 1
#   ratio-2  tools/ui-pick-ratio-2-test.sh: at ratio 2 (UI_SCALE,
#            QT_SCALE_FACTOR) what depends on it, the clicks 4 logical pixels
#            off the inside edge and one outside edge, whose pick width is in
#            device pixels (mitcad#6063)
#   faces    tools/ui-pick-faces-test.sh: the faces' middles and the edges
#            beside a picked face, at ratio 1
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-test.sh
# check-all sources: tools/cli app/framework app/commands/FilletCommands.cpp

PART=${UI_PICK_PART:-edges}
case $PART in
  edges | faces) UI_SCALE=1 ;;
  ratio-2) UI_SCALE=2 ;;
  *) echo "FAIL: UI_PICK_PART is edges, ratio-2 or faces, not '$PART'" >&2; exit 1 ;;
esac

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
STATS="$(dirname "$0")/ui-image-stats.py"
WORK=$(mktemp -d /tmp/mitcad-ui-pick.XXXXXX)
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_LOG_ORIENTATION_CUBE=1
# How far off the edges the clicks are (logical pixels): within the edges'
# pick width (6 on each side), outside the faces' (3).
OFF=4
INSIDE='E{F1:top|F2:side0}'
WALL_TOP='E{F2:side0|F2:top}'
FLOOR_FRONT='E{F1:side0|F1:top}'
# The pick places of these three edges and the two faces only: each Fillet
# otherwise tries every face, edge and vertex in the view (mitcad#6239).
export MITCAD_LOG_PICKS_ONLY='F1[.]b0/(F1:top|F2:side0|E[{](F1:top[|]F2:side0|F2:side0[|]F2:top|F1:side0[|]F1:top)[}]) at '

cat > "$WORK/bracket.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 60, "width": 40, "height": 5, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 35],
    "length": 60, "width": 5, "height": 40, "operation": "join", "participants": ["F1.b0"]}}
]
EOF
"$CLI" run "$WORK/bracket.json" --save "$WORK/bracket.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# view_dump name: a dump of the screen and the place in it of the view's
# room no card covers (ui_free_area, mitcad#5991: the cards' own changes
# are not the view's highlight, and the face check's share is of what
# the view shows).
view_dump() {
  ui_sync
  xwd -root -silent > "$WORK/$1.xwd" || ui_fail "no screenshot"
  read -r VX VY VW VH <<< "$(ui_free_area)"
}

# changed_in_view name: how many of the view's pixels differ from the dump
# "rest" (nothing highlighted).
changed_in_view() {
  python3 "$STATS" --changed "$WORK/$1.xwd" "$WORK/rest.xwd" $((X + VX * UI_SCALE)) $((Y + VY * UI_SCALE)) \
    $((VW * UI_SCALE)) $((VH * UI_SCALE)) | sed -n 's/.*"changed": \([0-9]*\).*/\1/p'
}

# edge_off name dy: the screen position dy logical pixels below the edge's
# pick place (above when negative).
edge_off() {
  local ex ey
  read -r ex ey <<< "$(ui_pick_at "edge F1.b0/$1")"
  echo "$ex" $((ey + $2 * UI_SCALE))
}

# pick_off name dy: in a new Fillet (the edges picked before would show
# their preview), the highlight under the pointer dy pixels off the edge is
# a line, not a face, and a click there picks the edge.
pick_off() {
  local changed
  ui_mark
  ui_step "fillet (F)" ui_key f
  ui_expect_new "Pick edge F1.b0/$1 at" "the edge can be picked"
  ui_step "hover $2 px off $1" xdotool mousemove $(edge_off "$1" "$2")
  view_dump hover
  changed=$(changed_in_view hover)
  [ -n "$changed" ] && [ "$changed" -gt 50 ] || ui_fail "nothing highlighted off $1 (${changed:-?} pixels)"
  [ $((changed * 20)) -lt $((VW * VH * UI_SCALE * UI_SCALE)) ] ||
    ui_fail "a face highlighted off $1 ($changed pixels changed)"
  echo "ok   the edge highlighted ($changed pixels changed)"
  ui_step "click there" xdotool click 1
  ui_expect_new "Fillet Edges: 1 edge [edge $1 of F1.b0]" "it picked the edge"
  ui_step "cancel (Esc)" ui_key Escape
  ui_expect_new "Command Fillet cancelled" "no fillet"
}

echo "=== Device pixel ratio $UI_SCALE, $PART"
ui_start_display
ui_start_app --open "$WORK/bracket.mitcad"
ui_step "front-top (the cube's edge)"      ui_click_logged "Orientation cube front-top"
ui_expect_log "Camera direction 0 0.707 -0.707" "seen from the front and above"
ui_step "fit (F6)"                         ui_key F6

if [ "$PART" != faces ]; then
  # Over the background on the view's left, where nothing is highlighted.
  ui_step "pointer off the bracket"          xdotool mousemove $(ui_view_at 3 50)
  ui_step "fillet (F)"                       ui_key f
  ui_expect_log "Pick edge F1.b0/$INSIDE at" "the inside edge can be picked"
  view_dump rest
  ui_step "cancel (Esc)"                     ui_key Escape

  echo "--- The inside (concave) edge"
  # Above it the wall, below it the floor, both nearer the eye than the edge.
  # (The floor's back bottom edge lies right behind it in this view.)
  pick_off "$INSIDE" -$OFF
  pick_off "$INSIDE" $OFF

  echo "--- Outside (convex) edges"
  OUTSIDE=("$WALL_TOP")
  [ "$PART" = edges ] && OUTSIDE+=("$FLOOR_FRONT")
  for edge in "${OUTSIDE[@]}"; do
    pick_off "$edge" -$OFF
    pick_off "$edge" $OFF
  done
  ui_finish "picking edges next to faces at device pixel ratio $UI_SCALE"
  exit 0
fi

echo "--- Faces from their middle"
ui_step "fillet (F)"                       ui_key f
for face in F1:top F2:side0; do
  ui_mark
  ui_step "click the middle of $face"      ui_click_pick "face F1.b0/$face"
  ui_expect_new "Fillet Edges: 1 face [face $face of F1.b0]" "it picked the face"
  ui_step "click it again"                 ui_click_pick "face F1.b0/$face"
  ui_expect_new "Fillet Edges: nothing" "the face taken out again"
done

ui_step "cancel (Esc)"                     ui_key Escape

# preview_shown tool what: waits for the preview and for its final display
# meshes, which the model computes a quarter of a second after the preview
# is shown: a click while it does is not taken (mitcad#1005), so the next
# click waits for them. The sync waits for that delay's timer, so a
# refinement has started by then; a preview whose bodies were meshed to the
# end before (the same fillet earlier) has none. Prints the preview's times
# from the application's log.
preview_shown() {
  ui_expect_new "Preview $1: ok" "the $2 is shown"
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Preview $1: refining the display meshes"; then
    ui_expect_new "Preview $1: display meshes refined" "the $2's final meshes are shown"
  fi
  ui_wait_idle
  tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    grep -E "^(Computing preview done in|Display meshes of preview( refinement)?:)" |
    sed "s/^/time $1 $2: /"
}

echo "--- Selected faces leave their edges available (mitcad#669)"
for tool in Fillet Chamfer; do
  ui_mark
  ui_step "$tool" ui_command "$tool"
  ui_step "pick the floor face" ui_click_pick "face F1.b0/F1:top"
  ui_expect_new "$tool Edges: 1 face" "the face picked"
  preview_shown "$tool" "face preview"
  ui_mark
  ui_step "click 4 px inside the face off its edge" xdotool mousemove $(edge_off "$INSIDE" "$OFF") click 1
  ui_expect_new "$tool Edges: 1 face, 1 edge" "edge added without taking the face out"
  preview_shown "$tool" "combined preview"
  ui_mark
  ui_step "click the face middle" ui_click_pick "face F1.b0/F1:top"
  ui_expect_new "$tool Edges: 1 edge [edge $INSIDE of F1.b0]" "only the face taken out"
  ui_step "cancel (Esc)" ui_key Escape
done

ui_finish "picking faces, and the edges beside a picked face"

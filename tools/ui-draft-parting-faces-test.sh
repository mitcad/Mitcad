#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FaceCommands.cpp app/commands/DraftType.cpp app/commands/DraftType.hpp
# check-all sources: geometry/src/parting_draft.cpp geometry/src/faceops.cpp core/model/src/features/draft.rs
# Draft's Faces in the Parting Line type (mitcad#5808) through the real UI,
# in the Docked layout and in the Floating one, on a design mitcad-cli
# makes: a quarter of a round post (radius 20 about Z, x >= 0, y <= 0,
# 60 high) whose top is cut by a plane tilted 20 degrees, highest where it
# meets the round wall halfway round (z = 40) and falling towards the axis,
# so that along the rim (the edge between the round wall F1:side0 and the
# tilted cap F4:bottom) both faces fall away from the rim.
#   - Type Parting Line lists Pull Direction, Parting Line and Faces in that
#     order; XY picked as the pull direction, the rim as the parting line,
#     Angle 15: without faces the preview fails in words that point to
#     Faces;
#   - the wall picked in Faces: Other Side is disabled, the preview builds,
#     OK adds the draft and Body1 grows (the wall leans out going down);
#   - Edit loads the face and the pull direction, Other Side disabled, and
#     previews.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-draft-parting-faces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-draft-parting-faces.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# The post (F1.b0): a cylinder whose seam (along its x axis, -X here) the
# first cut takes away, cut to x >= 0 (F2) and y <= 0 (F3), its top cut by a
# box standing on the tilted plane z = 40 + tan 20 deg ((x - y) / sqrt 2 - 20)
# (F4), whose bottom face is the cap.
cat > "$WORK/post.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "cylinder",
    "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [-1, 0, 0]},
    "center": [0, 0], "diameter": 40, "height": 60, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "corner": [-50, -50], "length": 50, "width": 100, "height": 62, "operation": "cut", "participants": ["F1.b0"]}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "corner": [0, 0], "length": 50, "width": 50, "height": 62, "operation": "cut", "participants": ["F1.b0"]}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, 32.72059531467595],
              "normal": [-0.24184476264797528, 0.24184476264797528, 0.9396926207859084],
              "x_axis": [0.7071067811865476, 0.7071067811865476, 0]},
    "corner": [-100, -100], "length": 200, "width": 200, "height": 100, "operation": "cut",
    "participants": ["F1.b0"]}},
  {"expect": {"bodies": 1}}
]
EOF
"$CLI" run "$WORK/post.json" --save "$WORK/post.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (the post)"; }

# y_of "text": the y of the last "<text> at x,y" line.
y_of() { grep -F -- "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at [0-9-]*,\([0-9-]*\).*/\1/p'; }

# volumes body: "was now" of the body's last volume change since the mark.
volumes() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/^Body .* ($1): volume \([0-9.]*\) -> \([0-9.]*\) mm3$/\1 \2/p" | tail -1
}

# scenario "layout" [app arguments...]: the whole check in one layout.
scenario() {
  local layout=$1 rim="" pull_y edges_y faces_y was now
  shift
  echo "=== $layout"
  ui_start_app --open "$WORK/post.mitcad" "$@"
  ui_step "isometric view (search)"        ui_command "Isometric View"
  ui_step "fit (F6)"                       ui_key F6
  ui_mark
  ui_step "draft (search)"                 ui_command "Draft"
  ui_expect_new "Panel Draft input type at" "$layout: the panel laid out"
  ui_mark
  ui_step "Type: Parting Line"             ui_choose "Panel Draft input type" 1
  ui_expect_new "Panel Draft input parting_faces at" "$layout: Faces shown in Parting Line"
  pull_y=$(y_of "Panel Draft input pull")
  edges_y=$(y_of "Panel Draft input parting_edges")
  faces_y=$(y_of "Panel Draft input parting_faces")
  [ -n "$pull_y" ] && [ -n "$edges_y" ] && [ -n "$faces_y" ] || ui_fail "$layout: the inputs' places were not all logged"
  [ "$pull_y" -lt "$edges_y" ] && [ "$edges_y" -lt "$faces_y" ] ||
    ui_fail "$layout: the order is not Pull Direction, Parting Line, Faces (y $pull_y, $edges_y, $faces_y)"
  echo "ok   $layout: Pull Direction, Parting Line, Faces in that order"
  ui_mark
  ui_step "the Pull Direction input"       ui_click_logged "Panel Draft input pull"
  ui_pick_origin_row XY
  ui_expect_new "Draft Pull Direction: 1 plane [plane xy]" "$layout: XY the pull direction"
  ui_mark
  ui_step "the Parting Line input"         ui_click_logged "Panel Draft input parting_edges"
  # The rim among the pick places logged last.
  for _ in $(seq 1 25); do
    start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
    rim=$(tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick edge F1.b0/" | grep -F "F1:side0" | grep -F "F4:bottom" |
      tail -1 | sed -n 's/^Pick edge \(F1\.b0\/.*\) at [0-9]*,[0-9]*$/\1/p')
    [ -n "$rim" ] && break
    sleep 0.2
  done
  [ -n "$rim" ] || ui_fail "$layout: no pick place for the rim between the wall and the cap"
  ui_step "pick the rim"                   ui_click_pick "edge $rim"
  ui_expect_new "Draft Parting Line: 1 edge" "$layout: the rim the parting line"
  ui_mark
  ui_step "angle 15"                       ui_type_in "Panel Draft input angle" "15"
  ui_expect_new "the face to draft in" "$layout: without faces the preview points to Faces"
  ui_mark
  ui_step "the Faces input"                ui_click_logged "Panel Draft input parting_faces"
  ui_step "pick the wall"                  ui_click_pick "face F1.b0/F1:side0"
  ui_expect_new "Draft Faces: 1 face" "$layout: the wall in Faces"
  ui_expect_new "Panel Draft input other_side disabled" "$layout: Other Side disabled while Faces names the face"
  ui_expect_new "Preview Draft: ok" "$layout: previewed with the wall"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added draft from a parting line of 1 edge(s), angle 15 deg" "$layout: draft added"
  ui_expect_new " (F1.b0): volume " "$layout: Body1 changed"
  read -r was now <<< "$(volumes F1.b0)"
  [ -n "${now:-}" ] || ui_fail "$layout: no volume logged for Body1"
  awk -v was="$was" -v now="$now" 'BEGIN { exit !(now - was > 1) }' ||
    ui_fail "$layout: Body1 changed from $was to $now mm3, not grown"
  echo "ok   $layout: Body1 $was -> $now mm3, the wall leans out going down"
  ui_mark
  ui_double_click_expect "Timeline Draft1" " with Draft" "$layout: editing Draft1"
  ui_expect_new "Draft Faces: 1 face" "$layout: Faces loaded"
  ui_expect_new "Draft Pull Direction: 1 plane [plane xy]" "$layout: Pull Direction loaded"
  ui_expect_new "Panel Draft input other_side disabled" "$layout: Other Side disabled on edit"
  ui_expect_new "Preview Draft: ok" "$layout: the edit previewed"
  ui_step "cancel (Esc)"                   ui_key Escape
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$layout: a recompute failed"
  ui_stop_app
}

ui_start_display
if ui_layout_part docked; then
  scenario "Docked"
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  scenario "Floating" --chrome=floating
fi
ui_finish "UI Draft Faces in Parting Line"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowVisibility.cpp app/view/CommandSketches.hpp app/OcctViewer.cpp
# check-all sources: app/PickContext.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/commands/ProfilePicks.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp tools/cli
# Extrude's Sketch drives the sketches shown for the command (mitcad#5378),
# through the real UI, on a design that mitcad-cli makes: two sketches made
# of the same rectangle, so their areas lie on top of each other, bottom
# (F1) shown by its light bulb and top (F2, the newest) hidden.
#   - Extrude with nothing selected starts on bottom, the shown sketch;
#     top, newer but hidden, is passed over and not shown.
#   - Sketch set to top (its Browser row): top shown for the command.
#   - Sketch set back to bottom: top hidden again; a window over the view
#     fills Profiles with bottom's area alone, which previews.
#   - top's light bulb turned on: a window adds top's area, and the panel
#     names both sketches; a click where the two areas lie on each other
#     picks bottom's, the Sketch's (here taking it out of Profiles).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-sketch-shown-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-sketch-shown.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
file=$work/sketches.mitcad
# A window high enough that Extrude's panel does not scroll (mitcad#3642).
UI_SCREEN_HEIGHT=1100

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$work/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 20},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
  {"cmd": "rename_feature", "uid": "F1", "name": "bottom"},
  {"cmd": "rename_feature", "uid": "F2", "name": "top"},
  {"cmd": "set_feature_visible", "uid": "F1", "visible": true},
  {"cmd": "set_feature_visible", "uid": "F2", "visible": false}
]
EOF
"$cli" run "$work/model.json" --save "$file" > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli"; }

# last_shown: the sketches the view shows, as last logged.
last_shown() {
  local line
  line=$(grep "Sketches shown: " "$UI_LOG" | tail -1)
  echo "${line#*Sketches shown: }"
}

# expect_shown "F1" "description": the view shows those sketches now.
expect_shown() {
  local shown
  ui_sync
  shown=$(last_shown)
  [ "$shown" = "$1" ] || ui_fail "$2: the view shows '$shown'"
  echo "ok   $2"
}

# not_since "text" "description": no line since the mark has the text.
not_since() {
  ui_sync
  sleep 0.5
  ui_expect_none "$1" "$2"
}

ui_start_display
ui_start_app --open "$file"
ui_step "fit (F6)"                       ui_key F6
expect_shown "F1" "bottom shown by its light bulb, top hidden"

echo "--- Extrude starts on the shown sketch"
ui_mark
ui_step "extrude (E)"                    ui_key e
ui_expect_new "Command Extrude started" "Extrude started"
ui_expect_new "Profiles: the newest sketch with unused profiles, F2, is hidden: F1 taken, which the view shows" \
  "the newer hidden top is passed over"
ui_expect_new "Extrude Profiles: 1 profile [profile $RECT of F1]" "bottom's area taken"
not_since "Sketch top shown for Extrude" "top is not shown for the command"
expect_shown "F1" "the view shows bottom only"
# A distance, so the preview builds once Profiles hold areas of one sketch.
ui_mark
ui_step "distance 5"                     ui_type_in "Panel Extrude input distance" "5"
ui_expect_new "Preview Extrude: ok" "bottom's area previewed" 30

echo "--- Sketch set to top, then back to bottom"
ui_mark
ui_step "the Sketch input"               ui_click_logged "Panel Extrude input sketch"
ui_step "top's Browser row"              ui_click_logged "Browser Root/Sketches/top"
ui_expect_new "Extrude Sketch: F2 chosen (before F1)" "the Sketch holds top"
ui_expect_new "Sketch top shown for Extrude" "top shown for the command"
expect_shown "F1, F2" "the view shows both sketches"
ui_mark
ui_step "the Sketch input"               ui_click_logged "Panel Extrude input sketch"
ui_step "bottom's Browser row"           ui_click_logged "Browser Root/Sketches/bottom"
ui_expect_new "Extrude Sketch: F1 chosen (before F2)" "the Sketch holds bottom again"
ui_expect_new "Sketch top hidden again: the Sketch of Extrude is bottom" "top hidden again"
expect_shown "F1" "the view shows bottom only again"

echo "--- A window over the view takes bottom's area alone"
ui_mark
ui_step "the Profiles input"             ui_click_logged "Panel Extrude input profiles"
ui_step "take bottom's area out"         ui_click_pick "profile F1/$RECT"
ui_expect_new "Extrude Profiles: nothing" "Profiles empty"
# The sketch, fitted before the Command card came, can reach under the cards
# over the view (mitcad#5991): Fit puts it in the room they leave, where the
# windows below are drawn.
ui_step "fit (F6)"                       ui_key F6
# Two wheel steps out at that room's middle: the fit fills the room to its
# edges (its corner reached beside the short Browser card, which the window
# below avoids), and a window from left to right takes only what lies
# wholly in it.
zoom_out_step() { xdotool mousemove $(UI_VIEW_FREE=1 ui_view_at 50 50) click 5; }
ui_step "zoom out a step"                zoom_out_step
ui_step "zoom out a step"                zoom_out_step
ui_mark
ui_step "window over the view"           ui_view_drag 1 3 3 97 97
ui_expect_new "Extrude Profiles: 1 profile [profile $RECT of F1]" "the window takes bottom's area"
ui_expect_new "Preview Extrude: ok" "the extrusion builds" 30
not_since "of F2]" "no area of top taken"

echo "--- Both sketches shown by their light bulbs"
ui_mark
ui_step "show top (light bulb)"          ui_click_logged "Browser eye Root/Sketches/top"
ui_expect_new "Visibility Root/Sketches/top: shown (during Extrude)" "top's light bulb on during Extrude"
expect_shown "F1, F2" "the view shows both sketches"
ui_mark
ui_step "window over the view"           ui_view_drag 1 3 3 97 97
ui_expect_new "Extrude Profiles: 2 profiles" "the window adds top's area"
ui_expect_new "Preview Extrude: not built: The selection holds areas of bottom and top: select areas of one sketch." \
  "the panel names both sketches" 30
ui_mark
ui_step "click where both areas lie"     ui_click_pick "profile F1/$RECT"
# The click picks bottom's area, the Sketch's, which it holds: taken out.
ui_expect_new "Extrude Profiles: 1 profile [profile $RECT of F2]" "the click picks bottom's area, the Sketch's"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Extrude cancelled" "Extrude cancelled"
not_since "Sketch top hidden again" "top stays shown by its light bulb"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI Extrude Sketch shown test"

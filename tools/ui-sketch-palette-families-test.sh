#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteFamilyButton.cpp
# check-all sources: app/sketch/PaletteFamilyButton.hpp app/sketch/PaletteCreateTools.cpp app/framework/ToolVariants.cpp
# check-all sources: app/framework/ToolVariants.hpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: app/MainWindowSketchCycle.cpp
# The Sketch Palette's tool families (mitcad#3202, GitHub
# mitcad/Mitcad#750), in an empty design, in the Floating and the Docked
# layout:
#   1. Create, Modify and Constraints in that order; Trim and Offset under
#      Modify; Lines, Rectangles, Circles and Arcs family buttons in Create;
#      no button clipped.
#   2. The pointer resting on the Lines button's corner opens its menu (Line,
#      Midpoint Line); Esc closes it without starting a tool.
#   3. A click on the corner opens it; Midpoint Line chosen from it starts
#      the tool and becomes the family's: the button then starts Midpoint
#      Line and shows checked while it is on.
#   4. Another tool started (R), the selection changed (Ctrl+A) and another
#      family's variant chosen (3-Point Circle) keep Lines' choice; the
#      toolbar takes no choice while not shared: its Circles shows 3-Point
#      Circle only while it runs (mitcad#4711), Center Diameter Circle again
#      after it.
#   5. Share variants with toolbar: the toolbar's Lines split button shows
#      Midpoint Line at once; a variant chosen from the toolbar's Arcs
#      submenu becomes the palette's too.
#   6. Remember variants on, MitCad started again (a new design): the
#      palette and the toolbar show the choices again. Both options off,
#      started again: the layout's defaults.
# Runs headless on Xvfb (see ui-test-lib.sh).

source "$(dirname "$0")/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

# no_new_line text description: no line logged since the mark has the text.
no_new_line() {
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1"; then
    ui_fail "$2: '$1' was logged"
  fi
  echo "ok   $2"
}

# split_shown path: the variant the newest "Ribbon split <path> shows <id>"
# line names, once the events are handled.
split_shown() {
  ui_sync
  grep "^Ribbon split $1 shows " "$UI_LOG" | tail -1 | sed 's/.* shows //'
}

# section_y line title: the top of a section in a "Palette section places:
# Create 380, Modify 466, …" line.
section_y() {
  sed -n "s/.*[:,] $2 \([0-9]*\).*/\1/p" <<< "$1"
}

# reveal name button: the palette scrolled by the wheel (button 5 down, 4
# up) over its scroll bar, at the right of its view (over the view the
# wheel could turn the Dimension text drop-down), until "<name> at x,y" is
# the newest place logged for it and that point is inside the view. A family
# button can be partly visible while its menu corner is below the view.
reveal() {
  local last point px py view vxy vsize vx vy vw vh
  for _ in $(seq 1 30); do
    ui_sync
    last=$(grep -F -e "$1 at " -e "$1 out of sight" "$UI_LOG" | tail -1)
    view=$(grep -E '^Palette view at ' "$UI_LOG" | tail -1)
    [ -n "$view" ] || ui_fail "no Palette view line in the log"
    read -r _ _ _ vxy _ vsize <<< "$view"
    vx=${vxy%,*}
    vy=${vxy#*,}
    vw=${vsize%x*}
    vh=${vsize#*x}
    if [[ $last == *" at "* ]]; then
      point=${last##* }
      px=${point%,*}
      py=${point#*,}
      ((px >= vx && px < vx + vw && py >= vy && py < vy + vh)) && return 0
    fi
    xdotool mousemove $((X + (vx + vw + 4) * UI_SCALE)) $((Y + (vy + vh / 2) * UI_SCALE)) click "$2"
    sleep 0.3
  done
  ui_fail "'$1' did not come into sight in the palette"
}

# menu_down entries entry: the Down presses that reach `entry` in a menu
# logged as "A | B | C" (it opens with nothing active).
menu_down() {
  local index=0 item
  IFS='|' read -ra items <<< "$1"
  for item in "${items[@]}"; do
    index=$((index + 1))
    item=${item# }
    item=${item% }
    [ "$item" = "$2" ] && { echo "$index"; return; }
  done
  ui_fail "'$2' is not in the menu: $1"
}

# family_choose family entry: the family's menu opened by a click on its
# button's corner, the entry chosen with the keys.
family_choose() {
  local before menu
  reveal "Palette paletteFamily_$1 corner" 5
  before=$(grep -c "^Palette family menu $1 (click): " "$UI_LOG")
  ui_click_logged "Palette paletteFamily_$1 corner"
  for _ in $(seq 1 25); do
    [ "$(grep -c "^Palette family menu $1 (click): " "$UI_LOG")" -gt "$before" ] && break
    sleep 0.2
  done
  menu=$(grep "^Palette family menu $1 (click): " "$UI_LOG" | tail -1)
  [ -n "$menu" ] || ui_fail "the $1 menu did not open on a click on its corner"
  xdotool key --delay 80 --repeat "$(menu_down "${menu#*: }" "$2")" Down
  ui_key Return
}

# toolbar_choose path entry: the toolbar's split button's arrow clicked,
# the entry of its submenu chosen with the keys.
toolbar_choose() {
  local before menu
  before=$(grep -c "^Ribbon menu $1: " "$UI_LOG")
  ui_click_logged "Ribbon split $1 arrow"
  for _ in $(seq 1 25); do
    [ "$(grep -c "^Ribbon menu $1: " "$UI_LOG")" -gt "$before" ] && break
    sleep 0.2
  done
  menu=$(grep "^Ribbon menu $1: " "$UI_LOG" | tail -1)
  [ -n "$menu" ] || ui_fail "the toolbar's $1 submenu did not open"
  xdotool key --delay 80 --repeat "$(menu_down "${menu#*: }" "$2")" Down
  ui_key Return
}

# place_current family: the family button's newest click place lies on the
# button whose corner was logged last: the corner's middle a little right of
# and below it (the corner is the button's lower right part). The palette
# logs a button's place again whenever it moves (mitcad#3785); a place left
# from the palette's first, unsettled layout lay above the button, and the
# click there started no tool.
place_current() {
  local place corner px py cx cy
  ui_sync
  place=$(grep -F "Palette paletteFamily_$1 at " "$UI_LOG" | tail -1)
  corner=$(grep -F "Palette paletteFamily_$1 corner at " "$UI_LOG" | tail -1)
  read -r px py <<< "$(sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p' <<< "$place")"
  read -r cx cy <<< "$(sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p' <<< "$corner")"
  [ -n "$py" ] && [ -n "$cy" ] || ui_fail "no place or corner logged for the $1 button: '$place', '$corner'"
  [ "$cx" -ge "$px" ] && [ "$cx" -le $((px + 20)) ] && [ "$cy" -ge "$py" ] && [ "$cy" -le $((py + 20)) ] ||
    ui_fail "the $1 button's place is not where its corner is: '$place', '$corner'"
  echo "ok   the $1 button's place is current"
}

# settings_clear: no remembered options or choices before a start.
settings_clear() {
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
}

ui_start_display

for layout in floating docked; do
  echo "=== The $layout layout"
  settings_clear
  # The toolbar without labels, so that the Sketch tab's Create group keeps
  # its split buttons in the Floating panel's row.
  ui_icons_only
  ui_start_app --chrome="$layout"
  ui_step "a wide window"                  xdotool windowsize "$UI_WINDOW" 1600 960
  ui_sync

  echo "--- 1. The groups as the toolbar's"
  ui_mark
  ui_step "create sketch on XY"            ui_create_sketch xy
  ui_expect_new "Palette sections: Create: Lines, point, Rectangles, Circles, Arcs, polygon, slot, spline, mirror, dimension | Modify: fillet, trim, extend, offset" \
    "Create's families and Modify's Trim and Offset"
  ui_expect_new "Palette family Lines: line" "the Lines button shows Line, the layout's default"
  ui_expect_new "Palette Modify: 4 buttons in 1 rows of 4" "Modify on one row"
  ui_expect_new "Palette buttons clipped: none" "no button is clipped"
  ui_expect_new "Palette view at " "the palette's scroll area is placed"
  # The sections' tops in the palette, whether the card's view shows them
  # or they lie below it, to be scrolled to.
  ui_expect_new "Palette section places: Create " "the sections' places are logged"
  places=$(grep "^Palette section places: " "$UI_LOG" | tail -1)
  echo "     $places"
  create_y=$(section_y "$places" Create)
  modify_y=$(section_y "$places" Modify)
  constraint_y=$(section_y "$places" Constraints)
  options_y=$(section_y "$places" "Remember variants")
  [ -n "$create_y" ] && [ -n "$modify_y" ] && [ -n "$constraint_y" ] && [ -n "$options_y" ] ||
    ui_fail "the sections' places are not all logged: $places"
  [ "$create_y" -lt "$modify_y" ] && [ "$modify_y" -lt "$constraint_y" ] && [ "$constraint_y" -lt "$options_y" ] ||
    ui_fail "not Create, Modify, Constraints, then the options from the top: $places"
  echo "ok   Modify sits between Create and Constraints, the options below the groups"

  echo "--- 2. The menu opens when the pointer rests on the corner"
  reveal "Palette paletteFamily_Lines corner" 5
  ui_mark
  ui_step "pointer on the Lines corner"    xdotool mousemove $(ui_logged_at "Palette paletteFamily_Lines corner")
  ui_expect_new "Palette family menu Lines (hover): Line | Midpoint Line" "the menu opened on the rest"
  ui_step "Esc"                            ui_key Escape
  ui_expect_new "Palette family menu Lines closed" "Esc closed it"
  no_new_line "Sketch tool " "no tool started"
  ui_step "pointer away"                   xdotool mousemove 5 5

  echo "--- 3. Midpoint Line chosen from the menu"
  ui_mark
  ui_step "Midpoint Line from the Lines menu" family_choose Lines "Midpoint Line"
  ui_expect_new "Palette family Lines chosen: line_midpoint" "Midpoint Line chosen"
  ui_expect_new "Palette family Lines: line_midpoint" "the Lines button shows Midpoint Line"
  ui_expect_new "Sketch tool Midpoint Line" "the Midpoint Line tool started"
  ui_step "end the tool (Esc)"             ui_key Escape
  # The tool's hint moved the palette while it was on (mitcad#3785).
  place_current Lines
  ui_mark
  ui_step "the Lines button"               ui_click_logged "Palette paletteFamily_Lines"
  ui_expect_new "Sketch tool Midpoint Line" "the button starts Midpoint Line"
  ui_expect_new "Palette create checked: line_midpoint" "it shows checked while the tool is on"
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 4. The choice kept; the toolbar keeps its default while not shared"
  ui_mark
  ui_step "rectangle tool (R)"             ui_key r
  ui_expect_new "Sketch tool " "another tool started"
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_step "select all (Ctrl+A)"            ui_key ctrl+a
  ui_step "3-Point Circle from the Circles menu" family_choose Circles "3-Point Circle"
  ui_expect_new "Palette family Circles: circle_3pt" "the Circles button shows 3-Point Circle"
  ui_step "end the tool (Esc)"             ui_key Escape
  no_new_line "Palette family Lines: " "Lines keeps Midpoint Line"
  no_new_line "Ribbon variant chosen " "the toolbar takes no choice while not shared"
  # The toolbar's Circles showed 3-Point Circle only while it ran
  # (mitcad#4711), its configured default again once it ended.
  ui_expect_new "Ribbon split SKETCH/CREATE/Circles shows sketch.circle_3pt" "the toolbar's Circles showed the running tool"
  [ "$(split_shown SKETCH/CREATE/Circles)" = sketch.circle ] ||
    ui_fail "the toolbar's Circles shows $(split_shown SKETCH/CREATE/Circles), not its configured default, after the tool"
  echo "ok   the toolbar's Circles shows its configured default again"
  place_current Lines
  ui_mark
  ui_step "the Lines button"               ui_click_logged "Palette paletteFamily_Lines"
  ui_expect_new "Sketch tool Midpoint Line" "the button still starts Midpoint Line"
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 5. Shared with the toolbar"
  ui_step "the palette scrolled to its options" reveal "Palette paletteShareVariants" 5
  ui_mark
  ui_step "Share variants with toolbar"    ui_click_logged "Palette paletteShareVariants"
  ui_expect_new "Tool variants shared with the toolbar: on" "shared"
  ui_expect_new "Ribbon split SKETCH/CREATE/Lines shows sketch.line_midpoint" "the toolbar's Lines shows Midpoint Line"
  ui_expect_new "Ribbon split SKETCH/CREATE/Circles shows sketch.circle_3pt" "the toolbar's Circles shows 3-Point Circle"
  ui_sync
  ui_mark
  ui_step "Center Point Arc from the toolbar" toolbar_choose SKETCH/CREATE/Arcs "Center Point Arc"
  ui_expect_new "Ribbon variant chosen SKETCH/CREATE/Arcs: sketch.arc_center" "the toolbar's choice taken"
  ui_expect_new "Ribbon split SKETCH/CREATE/Arcs shows sketch.arc_center" "the toolbar's Arcs shows it"
  ui_expect_new "Palette family Arcs: arc_center" "the palette's Arcs shows it without another command"
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 6. Remembered across a restart"
  ui_step "the palette's options in sight" reveal "Palette paletteRememberVariants" 5
  ui_mark
  ui_step "Remember variants"              ui_click_logged "Palette paletteRememberVariants"
  ui_expect_new "Tool variants remembered: on" "remembered"
  ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_stop_app
  ui_start_app --chrome="$layout"
  ui_step "a wide window"                  xdotool windowsize "$UI_WINDOW" 1600 960
  ui_sync
  ui_mark
  ui_step "create sketch on XY"            ui_create_sketch xy
  ui_expect_new "Palette family Lines: line_midpoint" "Lines shows Midpoint Line after the restart"
  ui_expect_new "Palette family Circles: circle_3pt" "Circles shows 3-Point Circle after the restart"
  ui_expect_new "Palette family Arcs: arc_center" "Arcs shows Center Point Arc after the restart"
  # The toolbar is made as the app starts, before the mark.
  ui_expect_log "Ribbon split SKETCH/CREATE/Lines shows sketch.line_midpoint" "the toolbar shows them too (still shared)"
  ui_step "the palette scrolled to its options" reveal "Palette paletteRememberVariants" 5
  ui_mark
  ui_step "Remember variants off"          ui_click_logged "Palette paletteRememberVariants"
  ui_expect_new "Tool variants remembered: off" "not remembered"
  ui_step "Share variants with toolbar in sight" reveal "Palette paletteShareVariants" 5
  ui_step "Share variants with toolbar off" ui_click_logged "Palette paletteShareVariants"
  ui_expect_new "Ribbon split SKETCH/CREATE/Lines shows sketch.line" "the toolbar's configured Line again"
  ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_stop_app
  ui_start_app --chrome="$layout"
  ui_sync
  ui_mark
  ui_step "create sketch on XY"            ui_create_sketch xy
  ui_expect_new "Palette family Lines: line" "a fresh session starts from the layout's Line"
  no_new_line "Palette family Lines: line_midpoint" "Midpoint Line is not remembered"
  ui_stop_app
done

ui_finish "UI sketch palette families"

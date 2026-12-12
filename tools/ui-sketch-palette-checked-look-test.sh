#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteFamilyButton.cpp
# check-all sources: app/sketch/PaletteSymbolFilter.cpp app/framework/GlassCard.cpp app/framework/AppTheme.cpp
# The Sketch Palette's checked buttons (mitcad#3709): the tool that is on
# shows its button with an accent outline and a light tint around its icon,
# never a fill that hides the icon, in the Docked layout as in the Floating
# one, in the light and the dark theme. A platform style's checked look had
# filled the Docked palette's buttons in the accent colour, the colour of
# the icons' strokes. For a family button's variant (Rectangles > 2-Point
# Rounded Rectangle, the reported case), single buttons (Point, Center to
# Center Slot) and a constraint (Tangent) the palette logs how the button
# is drawn as its tool comes on ("Palette <button> checked look: outline
# accent yes, fill accent no, icon shown yes"), read from the drawn button.
# Runs headless on Xvfb (see ui-test-lib.sh).

source "$(dirname "$0")/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

LOOK="outline accent yes, fill accent no, icon shown yes"

# reveal name: the palette scrolled by the wheel over its scroll bar (as
# ui-sketch-palette-families-test.sh does) until "<name> at x,y" is the
# newest place logged for it and that point is inside the view. A family
# button can be partly visible while its menu corner is below the view.
reveal() {
  local last point px py view vxy vsize vx vy vw vh wheel=5
  for attempt in $(seq 1 40); do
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
    [ "$attempt" -gt 20 ] && wheel=4
    xdotool mousemove $((X + (vx + vw + 4) * UI_SCALE)) $((Y + (vy + vh / 2) * UI_SCALE)) click "$wheel"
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
  reveal "Palette paletteFamily_$1 corner"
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

# checked button tool what: the palette's button clicked, its tool on and
# the button drawn checked with its icon inside the accent outline.
checked() {
  reveal "Palette $1"
  ui_mark
  ui_step "$3"                             ui_click_logged "Palette $1"
  ui_expect_new "Sketch tool $2" "$3: the tool is on"
  ui_expect_new "Palette $1 checked look: $LOOK" "$3: the icon shows inside the accent outline, no fill"
  ui_step "end the tool (Esc)"             ui_key Escape
}

ui_start_display

for run in "docked light" "docked dark" "floating light" "floating dark"; do
  read -r layout theme <<< "$run"
  echo "=== The $layout layout, the $theme theme"
  # Written afresh for each start (a repeated [appearance] group, mitcad#2196).
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[appearance]\ntheme=%s\nribbonLabels=icons\n\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --chrome="$layout"
  ui_expect_log "Theme: $theme (preference" "the $theme theme is taken"
  ui_step "a wide window"                  xdotool windowsize "$UI_WINDOW" 1600 960
  ui_sync
  ui_mark
  ui_step "create sketch on XY"            ui_create_sketch xy
  ui_expect_new "Palette view at " "the palette's scroll area is placed"

  echo "--- A family's variant: Rectangles > 2-Point Rounded Rectangle"
  ui_mark
  ui_step "2-Point Rounded Rectangle from the Rectangles menu" family_choose Rectangles "2-Point Rounded Rectangle"
  ui_expect_new "Palette family Rectangles: rectangle_rounded" "the Rectangles button shows it"
  ui_expect_new "Sketch tool 2-Point Rounded Rectangle" "the tool is on"
  ui_expect_new "Palette paletteFamily_Rectangles checked look: $LOOK" \
    "the Rectangles button: the icon shows inside the accent outline, no fill"
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_step "pointer away"                   xdotool mousemove 5 5

  echo "--- Single buttons and a constraint"
  checked paletteCreate_sketch.point "Point" "the Point button"
  checked paletteCreate_sketch.slot "Center to Center Slot" "the Slot button"
  checked palette_sketch.constraint.tangent "Tangent" "the Tangent button"
  ui_stop_app
done

ui_finish "UI sketch palette checked look"

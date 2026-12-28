#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteFamilyButton.cpp
# check-all sources: app/sketch/PaletteSymbolFilter.cpp app/framework/GlassCard.cpp app/framework/AppTheme.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/framework/Theme.cpp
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
# Before the tools, each start saves the palette's option sections for the
# look review of mitcad#6229 (which reads these pictures): a free line in
# the view with Unconstrained checked, Bodies and Above Sketch cleared, Show
# and Snap to open, and in the Floating layout, where sections fold, both
# folded too: build/ui-sketch-palette-checked-look${UI_PASS_SUFFIX-}/options-<layout>-<theme>.png
# and options-floating-<theme>-folded.png, overwritten by the next run.
# Runs headless on Xvfb (see ui-test-lib.sh).

source "$(dirname "$0")/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

PICTURES=$(cd "$(dirname "$0")/.." && pwd)/build/ui-sketch-palette-checked-look${UI_PASS_SUFFIX-}
mkdir -p "$PICTURES"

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

# picture name: the screen saved in the work folder, the pointer off the
# window (no hover, no tooltip).
picture() {
  xdotool mousemove 5000 5000
  ui_sync
  ui_capture "$PICTURES/$1.png"
  [ -s "$PICTURES/$1.png" ] || ui_fail "no picture $1.png"
  echo "ok   $PICTURES/$1.png"
}

# in_sight name description: the newest place logged for the name lies in
# the palette's view, which no click below scrolls then.
in_sight() {
  local view place top bottom y
  view=$(grep -E '^Palette view at ' "$UI_LOG" | tail -1)
  place=$(grep -F -e "$1 at " -e "$1 out of sight" "$UI_LOG" | tail -1)
  [[ $view =~ ^Palette\ view\ at\ -?[0-9]+,(-?[0-9]+)\ size\ [0-9]+x([0-9]+)$ ]] || ui_fail "$2: no Palette view line"
  top=${BASH_REMATCH[1]} bottom=$((BASH_REMATCH[1] + BASH_REMATCH[2]))
  # A heading's place ends with its state, "(shown)".
  [[ $place =~ \ at\ -?[0-9]+,(-?[0-9]+)(\ \([a-z]+\))?$ ]] || ui_fail "$2: no place for '$1' ($place)"
  y=${BASH_REMATCH[1]}
  ((y > top + 8 && y < bottom - 8)) || ui_fail "$2: '$1' at y $y is outside the palette's view, $top to $bottom"
  echo "ok   $2"
}

# line_drawn picture theme: the free line at (22, 18), away from the grid's
# lines and the line's middle, in the saved picture has
# the color the highlight gives it, blended in linear light as app.unit's
# color_roles counts the highlight's contrast (overInView): SketchFree
# #59a0ed under 84 % #005c5c on the light view, under 60 % #3fd6d6 on the
# dark one, each channel within 8 of 255 in one pixel of the 5 x 5 there.
line_drawn() {
  local at px py want="34 106 130" pixels
  [ "$2" = dark ] && want="75 195 224"
  at=$(ui_sketch_at 22 18) || ui_failed_within "$at"
  read -r px py <<< "$at"
  pixels=$(convert "$PICTURES/$1.png" -crop "5x5+$((px - 2))+$((py - 2))" +repage -depth 8 txt:- |
    sed -n 's/^[0-9]*,[0-9]*: *(\([0-9]*\),\([0-9]*\),\([0-9]*\).*/\1 \2 \3/p')
  awk -v want="$want" 'BEGIN { split(want, w, " ") }
    function off(a, b) { return a > b ? a - b : b - a }
    off($1, w[1]) <= 8 && off($2, w[2]) <= 8 && off($3, w[3]) <= 8 { hit = 1 }
    END { exit !hit }' <<< "$pixels" ||
    ui_fail "the highlighted line at ($px, $py) is not drawn as $want in the $2 view: $(tr '\n' ';' <<< "$pixels")"
  echo "ok   the highlighted line is drawn as $want in the $2 view"
}

# option_sections layout theme: the palette's Show and Snap to with
# Unconstrained checked over a free line, Bodies and Above Sketch cleared
# (mitcad#6229), and their pictures. The Line tool's Auto constraint section
# scrolls the palette to its end and leaves it there: wheeled back to its
# top (the settings button in the title row), then down again only as far as
# Snap to's last row needs (one step in the Floating layout, whose view is
# shorter), both sections are in sight, with the headings that fold them.
option_sections() {
  local color=005c5c
  [ "$2" = dark ] && color=3fd6d6
  ui_mark
  ui_step "line (L)"                       ui_key l
  ui_expect_new "Sketch tool Line" "the Line tool"
  ui_step "line: start"                    ui_sketch_click 10 10
  ui_step "line: end"                      ui_sketch_click 40 30
  # Both ends on the grid of either layout (5 mm in the Floating one's view,
  # 10 mm in the Docked one's), so that Snap to Grid leaves them there.
  ui_expect_new "Added line c1 from (10, 10) to (40, 30)" "a free line"
  ui_step "end the chain (Esc)"            ui_key Escape
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_palette_reveal "Palette paletteSettingsButton"
  ui_palette_reveal "Palette paletteAlignment"
  in_sight "Palette paletteDimensions" "Show's first row is in sight"
  in_sight "Palette paletteAlignment" "Snap to's last row is in sight"
  # Only the Floating layout has the folding headings.
  [ "$1" != floating ] || in_sight "Palette heading Show" "Show's heading is in sight"
  ui_mark
  ui_step "check Unconstrained"            ui_click_logged "Palette paletteShowUnconstrained"
  ui_expect_new "Palette: Unconstrained checked" "Unconstrained is checked"
  ui_expect_new "in #$color" "the free line is highlighted in the $2 view's value"
  ui_mark
  ui_step "clear Bodies"                   ui_click_logged "Palette paletteShowBodies"
  ui_expect_new "Palette: Bodies unchecked" "Bodies is cleared"
  ui_mark
  ui_step "clear Above Sketch"             ui_click_logged "Palette paletteShowAbove"
  ui_expect_new "Hide Above Sketch on" "Above Sketch is cleared"
  picture "options-$1-$2"
  line_drawn "options-$1-$2" "$2"
  # Only the Floating layout's sections fold.
  [ "$1" = floating ] || return 0
  ui_mark
  ui_step "fold Snap to"                   ui_click_logged "Palette heading Snap to"
  ui_expect_new "Palette section Snap to folded" "Snap to folds"
  ui_mark
  ui_step "fold Show"                      ui_click_logged "Palette heading Show"
  ui_expect_new "Palette section Show folded" "Show folds"
  picture "options-$1-$2-folded"
}

ui_start_display

for run in "docked light" "docked dark" "floating light" "floating dark"; do
  ui_layout_part "$run" || continue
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

  echo "--- The option sections (mitcad#6229)"
  option_sections "$layout" "$theme"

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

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
#   5. Share variants with toolbar, checked in Preferences > Sketch (opened
#      by the palette's settings button; its search, mitcad#5804): the
#      toolbar's Lines split button shows Midpoint Line at once; a variant
#      chosen from the toolbar's Arcs submenu becomes the palette's too.
#   6. Remember variants on (Preferences > Sketch), MitCad started again (a new design): the
#      palette and the toolbar show the choices again. Both options off,
#      started again: the layout's defaults.
#   7. The sections' "…" buttons (mitcad#5482, GitHub mitcad/Mitcad#1756):
#      each of Create, Modify and Constraints has one, in the last column
#      (under Create's seventh button); Create's menu lists Ellipse and
#      Text but no button's command or shown family's variant, and Ellipse
#      chosen from it starts; Esc closes Modify's without a start, Break
#      chosen from it starts; Hide/Show Constraints and Dimensions chosen
#      from Constraints' runs.
#   8. Modify's "…" menu from the keyboard (mitcad#5548): Tab brings the
#      keyboard to the button; Down, Alt+Down, F4 and the Menu key each open
#      its menu, Esc closes it without a start; opened again with Down,
#      Break chosen with Down and Return starts.
# Runs headless on Xvfb (see ui-test-lib.sh).

source "$(dirname "$0")/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

# no_new_line text description [text description]…: no line logged since the
# mark has the text, nor the next one's. Read after a ui_step, whose sync
# has waited for what the step set going.
no_new_line() {
  while [ $# -ge 2 ]; do
    ui_expect_none "$1" "$2"
    shift 2
  done
}

# split_shows path id description: the newest "Ribbon split <path> shows <id>"
# line names exactly that variant, waited for.
split_shows() {
  local i shown=""
  for i in $(seq 1 40); do
    shown=$(grep "^Ribbon split $1 shows " "$UI_LOG" | tail -1 | sed 's/.* shows //')
    [ "$shown" = "$2" ] && { echo "ok   $3"; return; }
    ui_poll_pause "$i"
  done
  ui_fail "$3: the toolbar's $1 shows '$shown', not $2"
}

# sketch_on_xy: Create Sketch by its shortcut (Alt+S), then a click on the
# XY plane it asks for. The command search, which ui_create_sketch goes
# through, types the name and syncs three times more (mitcad#6751: there are
# six sketches here). The caller marks before.
sketch_on_xy() {
  local i before
  before=$(grep -c "Sketch started on xy" "$UI_LOG")
  ui_key alt+s
  ui_expect_new "Create Sketch: select a plane" "Alt+S: Create Sketch asks for a plane"
  ui_sync
  ui_click_logged "Datum xy"
  for i in $(seq 1 40); do
    [ "$(grep -c "Sketch started on xy" "$UI_LOG")" -gt "$before" ] && return 0
    ui_poll_pause "$i"
  done
  ui_fail "no sketch started on xy"
}

# section_y line title: the top of a section in a "Palette section places:
# Create 380, Modify 466, …" line.
section_y() {
  sed -n "s/.*[:,] $2 \([0-9]*\).*/\1/p" <<< "$1"
}

# type_and_return text: typed into the field that has the keyboard, then
# Return, which the field handles after the letters.
type_and_return() {
  xdotool type --delay 10 -- "$1"
  ui_key Return
}

# variants_option "search words" object [next]: one of the variants' options
# toggled in Preferences > Sketch (mitcad#5804: the Sketch Palette's rows
# below the groups before), which the palette's settings button opens: the
# page's search finds it, Return gives it the keyboard, Space toggles it,
# Enter is OK. With `next` the option under it is toggled in the same visit
# (Tab, Space). The caller marks before.
variants_option() {
  local keys=(space) what="toggle it (Space)"
  if [ "${3:-}" = next ]; then
    keys=(space Tab space)
    what="toggle it and the option under it (Space, Tab, Space)"
  fi
  palette_top
  ui_step "the palette's settings button"  ui_click_logged "Palette paletteSettingsButton"
  ui_expect_new "Preference page sketch opened" "it opens Preferences on Sketch"
  ui_focus_dialog '^Preferences$'
  ui_step "search: $1, Return (to the option)" type_and_return "$1"
  ui_expect_new "Preferences search: Return focuses $2 on Sketch" "the search gives the option the keyboard"
  ui_step "$what, OK (Enter)"              ui_key "${keys[@]}" Return
  ui_focus_main
}

# palette_view: VX, VY, VW and VH, the palette's view as logged last.
palette_view() {
  local view vxy vsize
  view=$(grep -E '^Palette view at ' "$UI_LOG" | tail -1)
  [ -n "$view" ] || ui_fail "no Palette view line in the log"
  read -r _ _ _ vxy _ vsize <<< "$view"
  VX=${vxy%,*}
  VY=${vxy#*,}
  VW=${vsize%x*}
  VH=${vsize#*x}
}

# palette_wheel button notches: the wheel (button 5 down, 4 up) over the
# palette's scroll bar, at the right of its view (over the view the wheel
# could turn a drop-down); a notch scrolls 60 px. The sync waits for the
# places a scroll logs: no pause after the wheel. After palette_view.
palette_wheel() {
  xdotool mousemove $((X + (VX + VW + 4) * UI_SCALE)) $((Y + (VY + VH / 2) * UI_SCALE)) \
    click --repeat "$2" --delay 20 "$1"
  ui_sync
}

# palette_scrolled: how far the palette is scrolled (px), 0 when it never was.
palette_scrolled() {
  local scrolled
  scrolled=$(sed -n 's/^Palette scrolled to \([0-9]*\) of .*/\1/p' "$UI_LOG" | tail -1)
  echo "${scrolled:-0}"
}

# palette_top: the palette scrolled back to its top, where its title row is
# in sight. The card's top stays as the message band's hint goes, and so
# does the title row there: no band_rested before a click on it.
palette_top() {
  local scrolled
  scrolled=$(palette_scrolled)
  [ "$scrolled" -gt 0 ] || return 0
  palette_view
  palette_wheel 4 $(((scrolled + 59) / 60))
}

# notches_to name: the notches down that bring the button's section to the
# view's lower edge, which `reveal` sends at once (each notch with a sync of
# its own took up to half a second, mitcad#6751); at least 1. Never more than
# notch by notch: a "…" button is in its section's last row, less than 70 px
# above the next section's top. From the sections' places in the palette, as
# long as no tool ran, whose Auto constraint section scrolls the palette.
# After palette_view.
notches_to() {
  local section=Create above=0 top count=1
  case $1 in
    *" paletteMore_Create") section=Modify above=70 ;;
    *" paletteMore_Modify") section=Constraints above=70 ;;
    *" paletteMore_Constraints") section=Constraints ;;
  esac
  top=$(section_y "$(grep '^Palette section places: ' "$UI_LOG" | tail -1)" "$section")
  if [ -n "$top" ] && ! grep -q '^Sketch tool ' "$UI_LOG"; then
    count=$(((top - above - $(palette_scrolled) - VH + 59) / 60))
  fi
  [ "$count" -ge 1 ] || count=1
  echo "$count"
}

# reveal name: the palette scrolled down by the wheel until "<name> at x,y"
# is the newest place logged for it and that point is inside the view. A
# family button can be partly visible while its menu corner is below the
# view. Called after a sync (a ui_step's, band_rested's).
reveal() {
  local last point px py
  for _ in $(seq 1 30); do
    last=$(grep -F -e "$1 at " -e "$1 out of sight" "$UI_LOG" | tail -1)
    palette_view
    if [[ $last == *" at "* ]]; then
      point=${last##* }
      px=${point%,*}
      py=${point#*,}
      ((px >= VX && px < VX + VW && py >= VY && py < VY + VH)) && return 0
      palette_wheel 5 1
    else
      palette_wheel 5 "$(notches_to "$1")"
    fi
  done
  ui_fail "'$1' did not come into sight in the palette"
}

# band_hint: the message band shows a hint in full (it logs each change).
band_hint() {
  local last
  last=$(grep -E '^Message band (full|stub|freed|cleared)' "$UI_LOG" | tail -1)
  [[ $last == "Message band full: hint "* ]]
}

# band_rested: the events are handled and, in the Floating layout, the
# message band shows no hint in full: one it shows is closed with its ×, as
# waiting for it to fade took up to 6 s each time (mitcad#6751). A hint that
# goes frees the band's row, and the Sketch Palette above it is laid out
# anew, its buttons about 26 px lower: when that came between a place's
# reading and the click, the click on Create's "…" started Slot, the button
# above it. The pointer rests on the hint's text first, which keeps the hint
# from fading just before the click on the ×.
band_rested() {
  ui_sync
  [ "${layout:-}" = floating ] || return 0
  for _ in 1 2 3; do
    band_hint || return 0
    xdotool mousemove $(ui_logged_at "Message band text")
    ui_sync
    band_hint || return 0
    ui_click_logged "Message band close"
    ui_sync
  done
  if band_hint; then
    ui_fail "the message band's hint did not close on its × (3 clicks)"
  fi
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
  local before menu i
  band_rested
  reveal "Palette paletteFamily_$1 corner"
  before=$(grep -c "^Palette family menu $1 (click): " "$UI_LOG")
  ui_click_logged "Palette paletteFamily_$1 corner"
  for i in $(seq 1 40); do
    [ "$(grep -c "^Palette family menu $1 (click): " "$UI_LOG")" -gt "$before" ] && break
    ui_poll_pause "$i"
  done
  menu=$(grep "^Palette family menu $1 (click): " "$UI_LOG" | tail -1)
  [ -n "$menu" ] || ui_fail "the $1 menu did not open on a click on its corner"
  ui_key --repeat "$(menu_down "${menu#*: }" "$2")" Down
  ui_key Return
}

# toolbar_choose path entry: the toolbar's split button's arrow clicked,
# the entry of its submenu chosen with the keys.
toolbar_choose() {
  local before menu i
  before=$(grep -c "^Ribbon menu $1: " "$UI_LOG")
  ui_click_logged "Ribbon split $1 arrow"
  for i in $(seq 1 40); do
    [ "$(grep -c "^Ribbon menu $1: " "$UI_LOG")" -gt "$before" ] && break
    ui_poll_pause "$i"
  done
  menu=$(grep "^Ribbon menu $1: " "$UI_LOG" | tail -1)
  [ -n "$menu" ] || ui_fail "the toolbar's $1 submenu did not open"
  ui_key --repeat "$(menu_down "${menu#*: }" "$2")" Down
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

# more_choose section id: the section's "…" menu opened by a click on its
# button, the command chosen with the keys: Down over the enabled entries
# ("Palette more <section>: a, b, c" in the menu's order, "Palette more
# <section> disabled: b" or none).
more_choose() {
  local before
  band_rested
  reveal "Palette paletteMore_$1"
  before=$(grep -c "^Palette more $1: " "$UI_LOG")
  ui_click_logged "Palette paletteMore_$1"
  more_pick "$1" "$2" "$before" "on a click"
}

# more_keys section id: the section's "…" button has the keyboard; its menu
# opened with Down, the command chosen with Down and Return (mitcad#5548).
more_keys() {
  local before
  before=$(grep -c "^Palette more $1: " "$UI_LOG")
  ui_key Down
  more_pick "$1" "$2" "$before" "on Down"
}

# more_pick section id before how: once the section's "…" menu has opened
# (more "Palette more <section>: " lines than `before`), the command chosen
# with Down over the enabled entries and Return.
more_pick() {
  local menu disabled index=0 item i
  for i in $(seq 1 40); do
    [ "$(grep -c "^Palette more $1: " "$UI_LOG")" -gt "$3" ] && break
    ui_poll_pause "$i"
  done
  menu=$(grep "^Palette more $1: " "$UI_LOG" | tail -1)
  [ "$(grep -c "^Palette more $1: " "$UI_LOG")" -gt "$3" ] || ui_fail "the $1 section's … menu did not open $4"
  disabled=$(grep "^Palette more $1 disabled: " "$UI_LOG" | tail -1)
  IFS=',' read -ra items <<< "${menu#*: }"
  for item in "${items[@]}"; do
    item=${item# }
    [[ ", ${disabled#*: }," == *", $item,"* ]] && continue
    index=$((index + 1))
    if [ "$item" = "$2" ]; then
      ui_key --repeat "$index" Down
      ui_key Return
      return 0
    fi
  done
  ui_fail "'$2' is not an enabled entry of the $1 section's … menu: $menu ($disabled)"
}

# more_has section yes|no ids…: the section's newest "…" menu lists each id
# (yes) or none of them (no). Called once the menu's line is in the log.
more_has() {
  local menu section=$1 want=$2 id
  shift 2
  menu=$(grep "^Palette more $section: " "$UI_LOG" | tail -1)
  for id in "$@"; do
    if [[ ", ${menu#*: }," == *", $id,"* ]]; then
      [ "$want" = yes ] || ui_fail "the $section section's … menu lists $id: $menu"
    else
      [ "$want" = no ] || ui_fail "the $section section's … menu does not list $id: $menu"
    fi
  done
  echo "ok   the $section section's … menu: $want $*"
}

# tab_to name: Tab pressed until the palette's button `name` has the
# keyboard ("Palette <name> has the keyboard" logged after the press; the
# button logs it as Tab brings the keyboard to it). Five presses at a time
# through the window's other controls, until one of the palette's buttons
# has logged it, then one press at a time: Create's four family buttons and
# its "…" come before Modify's "…", so five presses do not pass it (if they
# did, the single presses would come round to it).
tab_to() {
  local start presses=5
  for _ in $(seq 1 300); do
    start=$(wc -l < "$UI_LOG")
    ui_key --repeat "$presses" Tab
    ui_sync
    if [ "$presses" = 1 ]; then
      grep -qxF -- "Palette $1 has the keyboard" < <(tail -n +$((start + 1)) "$UI_LOG") && return 0
    elif grep -q "^Palette palette.* has the keyboard" < <(tail -n +$((start + 1)) "$UI_LOG"); then
      presses=1
    fi
    ui_crashed && ui_fail "crashed while Tab went on to the $1 button"
  done
  ui_fail "300 rounds of Tab did not bring the keyboard to the $1 button"
}

# logged_x name: the x of the newest "<name> at x,y" line, read after a
# ui_step (which ends with a sync).
logged_x() {
  grep -F "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at \([0-9]*\),[0-9]*$/\1/p'
}

# settings_clear: no remembered options or choices before a start.
settings_clear() {
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
}

ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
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
  ui_step "create sketch on XY (Alt+S)"    sketch_on_xy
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
  [ -n "$create_y" ] && [ -n "$modify_y" ] && [ -n "$constraint_y" ] ||
    ui_fail "the sections' places are not all logged: $places"
  [ "$create_y" -lt "$modify_y" ] && [ "$modify_y" -lt "$constraint_y" ] ||
    ui_fail "not Create, Modify, then Constraints from the top: $places"
  echo "ok   Modify sits between Create and Constraints"
  # The variants' options are in Preferences > Sketch (mitcad#5804).
  no_new_line "Palette paletteRememberVariants" "no Remember variants in the palette" \
    "Palette paletteShareVariants" "no Share variants with toolbar in the palette"

  echo "--- 2. The menu opens when the pointer rests on the corner"
  reveal "Palette paletteFamily_Lines corner"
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
  ui_step "end the tool (Esc), select all (Ctrl+A)" ui_key Escape ctrl+a
  ui_step "3-Point Circle from the Circles menu" family_choose Circles "3-Point Circle"
  ui_expect_new "Palette family Circles: circle_3pt" "the Circles button shows 3-Point Circle"
  ui_step "end the tool (Esc)"             ui_key Escape
  no_new_line "Palette family Lines: " "Lines keeps Midpoint Line" \
    "Ribbon variant chosen " "the toolbar takes no choice while not shared"
  # The toolbar's Circles showed 3-Point Circle only while it ran
  # (mitcad#4711), its configured default again once it ended.
  ui_expect_new "Ribbon split SKETCH/CREATE/Circles shows sketch.circle_3pt" "the toolbar's Circles showed the running tool"
  split_shows SKETCH/CREATE/Circles sketch.circle "the toolbar's Circles shows its configured default again"
  place_current Lines
  ui_mark
  ui_step "the Lines button"               ui_click_logged "Palette paletteFamily_Lines"
  ui_expect_new "Sketch tool Midpoint Line" "the button still starts Midpoint Line"
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 5. Shared with the toolbar"
  ui_mark
  variants_option "Share variants with toolbar" sketchShareVariants
  ui_expect_new "Preferences: share variants with toolbar on" "Share variants with toolbar checked in Preferences"
  ui_expect_new "Tool variants shared with the toolbar: on" "shared"
  ui_expect_new "Ribbon split SKETCH/CREATE/Lines shows sketch.line_midpoint" "the toolbar's Lines shows Midpoint Line"
  ui_expect_new "Ribbon split SKETCH/CREATE/Circles shows sketch.circle_3pt" "the toolbar's Circles shows 3-Point Circle"
  ui_mark
  ui_step "Center Point Arc from the toolbar" toolbar_choose SKETCH/CREATE/Arcs "Center Point Arc"
  ui_expect_new "Ribbon variant chosen SKETCH/CREATE/Arcs: sketch.arc_center" "the toolbar's choice taken"
  ui_expect_new "Ribbon split SKETCH/CREATE/Arcs shows sketch.arc_center" "the toolbar's Arcs shows it"
  ui_expect_new "Palette family Arcs: arc_center" "the palette's Arcs shows it without another command"
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 6. Remembered across a restart"
  ui_mark
  variants_option "Remember variants" sketchRememberVariants
  ui_expect_new "Tool variants remembered: on" "remembered"
  ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_stop_app
  ui_start_app --chrome="$layout"
  ui_step "a wide window"                  xdotool windowsize "$UI_WINDOW" 1600 960
  ui_sync
  ui_mark
  ui_step "create sketch on XY (Alt+S)"    sketch_on_xy
  ui_expect_new "Palette family Lines: line_midpoint" "Lines shows Midpoint Line after the restart"
  ui_expect_new "Palette family Circles: circle_3pt" "Circles shows 3-Point Circle after the restart"
  ui_expect_new "Palette family Arcs: arc_center" "Arcs shows Center Point Arc after the restart"
  # The toolbar is made as the app starts, before the mark.
  ui_expect_log "Ribbon split SKETCH/CREATE/Lines shows sketch.line_midpoint" "the toolbar shows them too (still shared)"
  ui_mark
  # Both off in one visit: Share variants with toolbar is the row under
  # Remember variants.
  variants_option "Remember variants" sketchRememberVariants next
  ui_expect_new "Tool variants remembered: off" "not remembered"
  ui_expect_new "Tool variants shared with the toolbar: off" "not shared"
  ui_expect_new "Ribbon split SKETCH/CREATE/Lines shows sketch.line" "the toolbar's Lines changed"
  split_shows SKETCH/CREATE/Lines sketch.line "the toolbar's configured Line again"
  ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_stop_app
  ui_start_app --chrome="$layout"
  ui_sync
  ui_mark
  ui_step "create sketch on XY (Alt+S)"    sketch_on_xy
  ui_expect_new "Palette family Lines: line" "a fresh session starts from the layout's Line"
  no_new_line "Palette family Lines: line_midpoint" "Midpoint Line is not remembered"

  echo "--- 7. The sections' … menus"
  ui_expect_new "Palette more buttons: Create " "the … buttons are made"
  more=$(grep "^Palette more buttons: " "$UI_LOG" | tail -1)
  echo "     $more"
  [[ $more != *"Create 0"* && $more != *"Modify 0"* && $more != *"Constraints 0"* ]] ||
    ui_fail "a section has no … button: $more"
  ui_expect_new "Palette buttons clipped: none" "no button is clipped, the … buttons too"
  # The last column: under Create's seventh button (Slot by default), in
  # every section.
  ui_step "Create's … button in sight"     reveal "Palette paletteMore_Create"
  create_x=$(logged_x "Palette paletteMore_Create")
  slot_x=$(logged_x "Palette paletteCreate_sketch.slot")
  ui_step "Modify's … button in sight"     reveal "Palette paletteMore_Modify"
  modify_x=$(logged_x "Palette paletteMore_Modify")
  ui_step "Constraints' … button in sight" reveal "Palette paletteMore_Constraints"
  constraints_x=$(logged_x "Palette paletteMore_Constraints")
  [ -n "$create_x" ] && [ -n "$slot_x" ] && [ -n "$modify_x" ] && [ -n "$constraints_x" ] ||
    ui_fail "the … buttons' places are not all logged: $create_x $slot_x $modify_x $constraints_x"
  for x in "$create_x" "$modify_x" "$constraints_x"; do
    [ $((x - slot_x)) -le 2 ] && [ $((slot_x - x)) -le 2 ] ||
      ui_fail "a … button is not in the last column: Create $create_x, Modify $modify_x, Constraints $constraints_x, Slot $slot_x"
  done
  echo "ok   the … buttons are in the last column"

  ui_mark
  ui_step "Ellipse from Create's … menu"   more_choose Create sketch.ellipse
  ui_expect_new "Palette more Create opened (click)" "a click opened Create's … menu"
  more_has Create yes sketch.ellipse sketch.text sketch.conic
  more_has Create no sketch.line sketch.line_midpoint sketch.point sketch.rectangle_3pt sketch.circle_2pt \
    sketch.arc_tangent sketch.polygon sketch.mirror sketch.dimension
  ui_expect_new "Palette more Create chosen: sketch.ellipse" "Ellipse chosen"
  ui_expect_new "Sketch tool Ellipse" "the Ellipse tool started"
  ui_step "end the tool (Esc)"             ui_key Escape

  band_rested
  ui_step "Modify's … button in sight"     reveal "Palette paletteMore_Modify"
  ui_mark
  ui_step "Modify's … menu"                ui_click_logged "Palette paletteMore_Modify"
  ui_expect_new "Palette more Modify: " "Modify's … menu opened"
  more_has Modify yes sketch.break sketch.construction sketch.centerline
  more_has Modify no sketch.fillet sketch.trim sketch.extend sketch.offset
  ui_step "Esc"                            ui_key Escape
  ui_expect_new "Palette more Modify closed" "Esc closed it"
  no_new_line "Sketch tool " "no tool started"
  ui_mark
  ui_step "Break from Modify's … menu"     more_choose Modify sketch.break
  ui_expect_new "Palette more Modify chosen: sketch.break" "Break chosen"
  ui_expect_new "Sketch tool Break" "the Break tool started"
  ui_step "end the tool (Esc)"             ui_key Escape

  ui_mark
  ui_step "Hide/Show Constraints and Dimensions from Constraints' … menu" \
    more_choose Constraints sketch.toggle_annotations
  more_has Constraints yes sketch.auto_constrain sketch.show_unconstrained_profile sketch.toggle_annotations
  more_has Constraints no sketch.constraint.coincident sketch.equal_spacing
  ui_expect_new "Palette more Constraints chosen: sketch.toggle_annotations" "Hide/Show chosen"
  ui_expect_new "Sketch dimensions hidden, constraints hidden" "the constraints and dimensions are hidden"

  echo "--- 8. Modify's … menu from the keyboard"
  ui_mark
  ui_step "Tab to Modify's … button"       tab_to paletteMore_Modify
  # Each key opens the menu (as the key's name logs it), Esc closes it.
  for keys in Down:Down alt+Down:Alt+Down F4:F4 Menu:Menu; do
    ui_mark
    ui_step "${keys#*:} on Modify's … button" ui_key "${keys%%:*}"
    ui_expect_new "Palette more Modify opened (key ${keys#*:})" "${keys#*:} opened Modify's … menu"
    ui_expect_new "Palette more Modify: " "the menu's entries are logged"
    more_has Modify yes sketch.break sketch.construction sketch.centerline
    more_has Modify no sketch.fillet sketch.trim sketch.extend sketch.offset
    ui_step "Esc"                          ui_key Escape
    ui_expect_new "Palette more Modify closed" "Esc closed it"
    no_new_line "Palette more Modify chosen: " "no entry chosen" "Sketch tool " "no tool started"
  done
  ui_mark
  ui_step "Break from Modify's … menu with Down and Return" more_keys Modify sketch.break
  ui_expect_new "Palette more Modify opened (key Down)" "Down opened Modify's … menu again"
  ui_expect_new "Palette more Modify chosen: sketch.break" "Break chosen with the keys"
  ui_expect_new "Sketch tool Break" "the Break tool started"
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_stop_app
done

ui_finish "UI sketch palette families"

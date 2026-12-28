#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSketchCycle.cpp app/sketch/SketchToolCycle.cpp app/sketch/SketchToolCycle.hpp
# check-all sources: app/MainWindow.cpp app/MainWindowSketch3d.cpp app/framework/Ribbon.cpp app/framework/HeldKeyWatch.cpp
# check-all sources: app/framework/ToolVariants.cpp app/framework/CommandRegistry.cpp app/resources/layout/default.json
# Cycling the sketch tool families (mitcad#4711, GitHub mitcad/Mitcad#1606)
# through the real UI, in an empty design, with keys of the test's own saved
# as Keyboard Shortcuts saves them: R on Cycle Rectangles (2-Point
# Rectangle's R cleared), Ctrl+Alt+J on Cycle Arcs, Ctrl+Alt+N on Next
# Sketch Tool and Ctrl+Alt+P on Previous Sketch Tool. In the Floating and
# the Docked layout:
#   1. The saved keys do not conflict. With no tool running, Next Sketch
#      Tool starts nothing.
#   2. R five times: 2-Point, 3-Point, Center, 2-Point Rounded and Center
#      Rounded Rectangle, the toolbar's Rectangles split button showing each
#      while it runs; the sixth R: 2-Point Rectangle again.
#   3. R held down: one tool, not a race through the variants.
#   4. Next and Previous Sketch Tool step from the tool that runs and wrap.
#   5. Center Rectangle started from the command search: R goes on with
#      2-Point Rounded Rectangle.
#   6. Esc ends the tool: the toolbar's Rectangles shows 2-Point Rectangle
#      again and R enters at it.
#   7. Ctrl+Alt+J: 3-Point Arc, Center Point Arc, Tangent Arc, 3-Point Arc.
#   8. Finish Sketch and a new sketch: R starts 2-Point Rectangle.
# Then, with Remember variants and Share variants with toolbar on, Center
# Rectangle chosen from the toolbar's Rectangles menu and MitCad started
# again: R enters at Center Rectangle, and goes on with 2-Point Rounded
# Rectangle.
# Runs headless on Xvfb (see ui-test-lib.sh).

source "$(dirname "$0")/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

RECTANGLES=SKETCH/CREATE/Rectangles

# no_new_line text description: no line logged since the mark has the text.
no_new_line() {
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1"; then
    ui_fail "$2: '$1' was logged"
  fi
  echo "ok   $2"
}

# split_shown path: the variant the newest "Ribbon split <path> shows <id>"
# line names ("" when none was logged), once the events are handled.
split_shown() {
  ui_sync
  grep "^Ribbon split $1 shows " "$UI_LOG" | tail -1 | sed 's/.* shows //'
}

# expect_split path id description: the split button shows the variant;
# the layout's default also when nothing was logged.
expect_split() {
  local shown
  shown=$(split_shown "$1")
  [ "$shown" = "$2" ] || { [ -z "$shown" ] && [ "$2" = sketch.rectangle ]; } ||
    ui_fail "$3: the toolbar's $1 shows '$shown', not $2"
  echo "ok   $3"
}

# press key from to tool: the key pressed while `from` runs ("none") starts
# `to`, the tool named `tool`, and the toolbar's Rectangles shows a
# rectangle variant while it runs.
press() {
  ui_mark
  ui_step "$1"                             ui_key "$1"
  ui_expect_new "Tool family cycle $5: $2 -> $3" "$1 after $2: $3"
  ui_expect_new "Sketch tool $4" "the $4 tool started"
  case $3 in
    sketch.rectangle*) expect_split "$RECTANGLES" "$3" "the toolbar's Rectangles shows $4" ;;
  esac
}

# settings keys: the test's keys, and the variant options when asked.
settings() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[shortcuts]\nsketch.cycle_rectangles=R\nsketch.rectangle=\nsketch.cycle_arcs=Ctrl+Alt+J\n' \
    > "$UI_CONFIG/Mitcad/Mitcad.conf"
  printf 'sketch.next_tool=Ctrl+Alt+N\nsketch.previous_tool=Ctrl+Alt+P\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  if [ "${1:-}" = variants ]; then
    printf '\n[toolVariants]\nremember=true\nsync=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  fi
  # The toolbar without labels, so that the Sketch tab's Create group keeps
  # its split buttons in the Floating panel's row.
  ui_icons_only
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

ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== The $layout layout"
  settings
  ui_start_app --chrome="$layout"
  ui_step "a wide window"                  xdotool windowsize "$UI_WINDOW" 1600 960
  ui_sync
  ui_mark
  ui_step "create sketch on XY"            ui_create_sketch xy

  echo "--- 1. The saved keys; Next Sketch Tool with no tool running"
  grep -qF "Conflicting saved shortcuts" "$UI_LOG" && ui_fail "the saved shortcuts conflict"
  echo "ok   the saved keys do not conflict"
  ui_mark
  ui_step "Next Sketch Tool (Ctrl+Alt+N)"  ui_key ctrl+alt+n
  no_new_line "Sketch tool " "no tool started"

  echo "--- 2. R through the Rectangles"
  press r none sketch.rectangle "2-Point Rectangle" sketch.cycle_rectangles
  press r sketch.rectangle sketch.rectangle_3pt "3-Point Rectangle" sketch.cycle_rectangles
  press r sketch.rectangle_3pt sketch.rectangle_center "Center Rectangle" sketch.cycle_rectangles
  press r sketch.rectangle_center sketch.rectangle_rounded "2-Point Rounded Rectangle" sketch.cycle_rectangles
  press r sketch.rectangle_rounded sketch.rectangle_rounded_center "Center Rounded Rectangle" sketch.cycle_rectangles
  press r sketch.rectangle_rounded_center sketch.rectangle "2-Point Rectangle" sketch.cycle_rectangles

  echo "--- 3. R held down"
  ui_mark
  ui_step "R held for a second"            xdotool keydown r sleep 1.2 keyup r
  ui_expect_new "Tool family cycle sketch.cycle_rectangles: sketch.rectangle -> sketch.rectangle_3pt" "one step"
  ui_sync
  starts=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Tool family cycle ")
  [ "$starts" -eq 1 ] || ui_fail "a held R started $starts tools"
  echo "ok   a held R started one tool"

  echo "--- 4. Next and Previous Sketch Tool"
  press ctrl+alt+n sketch.rectangle_3pt sketch.rectangle_center "Center Rectangle" sketch.next_tool
  press ctrl+alt+p sketch.rectangle_center sketch.rectangle_3pt "3-Point Rectangle" sketch.previous_tool
  press ctrl+alt+p sketch.rectangle_3pt sketch.rectangle "2-Point Rectangle" sketch.previous_tool
  press ctrl+alt+p sketch.rectangle sketch.rectangle_rounded_center "Center Rounded Rectangle" sketch.previous_tool
  press ctrl+alt+n sketch.rectangle_rounded_center sketch.rectangle "2-Point Rectangle" sketch.next_tool

  echo "--- 5. A variant started directly"
  ui_mark
  ui_step "Center Rectangle from the search" ui_command "Center Rectangle"
  ui_expect_new "Sketch tool Center Rectangle" "Center Rectangle started"
  expect_split "$RECTANGLES" sketch.rectangle_center "the toolbar's Rectangles shows Center Rectangle"
  press r sketch.rectangle_center sketch.rectangle_rounded "2-Point Rounded Rectangle" sketch.cycle_rectangles

  echo "--- 6. Esc ends the tool"
  ui_mark
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_expect_new "Sketch tool ended: 2-Point Rounded Rectangle" "the tool ended"
  expect_split "$RECTANGLES" sketch.rectangle "the toolbar's Rectangles shows 2-Point Rectangle again"
  press r none sketch.rectangle "2-Point Rectangle" sketch.cycle_rectangles

  echo "--- 7. Ctrl+Alt+J through the Arcs"
  press ctrl+alt+j sketch.rectangle sketch.arc "3-Point Arc" sketch.cycle_arcs
  expect_split "$RECTANGLES" sketch.rectangle "the toolbar's Rectangles shows 2-Point Rectangle while an arc runs"
  press ctrl+alt+j sketch.arc sketch.arc_center "Center Point Arc" sketch.cycle_arcs
  press ctrl+alt+j sketch.arc_center sketch.arc_tangent "Tangent Arc" sketch.cycle_arcs
  press ctrl+alt+j sketch.arc_tangent sketch.arc "3-Point Arc" sketch.cycle_arcs
  ui_step "end the tool (Esc)"             ui_key Escape

  echo "--- 8. A new sketch starts the cycle again"
  ui_mark
  ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_step "create sketch on XY"            ui_create_sketch xy
  press r none sketch.rectangle "2-Point Rectangle" sketch.cycle_rectangles
  ui_step "end the tool (Esc)"             ui_key Escape
  ui_stop_app
done

echo "=== The remembered variant after a restart"
settings variants
ui_start_app --chrome=floating
ui_step "a wide window"                    xdotool windowsize "$UI_WINDOW" 1600 960
ui_sync
ui_step "create sketch on XY"              ui_create_sketch xy
ui_mark
ui_step "Center Rectangle from the toolbar" toolbar_choose "$RECTANGLES" "Center Rectangle"
ui_expect_new "Ribbon variant chosen $RECTANGLES: sketch.rectangle_center" "the toolbar's choice taken"
ui_step "end the tool (Esc)"               ui_key Escape
ui_mark
ui_step "finish sketch (Ctrl+Enter)"       ui_key ctrl+Return
ui_expect_new "Sketch finished" "the sketch finished"
ui_stop_app
ui_start_app --chrome=floating
ui_step "a wide window"                    xdotool windowsize "$UI_WINDOW" 1600 960
ui_sync
ui_step "create sketch on XY"              ui_create_sketch xy
press r none sketch.rectangle_center "Center Rectangle" sketch.cycle_rectangles
press r sketch.rectangle_center sketch.rectangle_rounded "2-Point Rounded Rectangle" sketch.cycle_rectangles
ui_step "end the tool (Esc)"               ui_key Escape
ui_stop_app

ui_finish "UI sketch tool cycle"

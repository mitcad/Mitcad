#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/OcctViewer.cpp app/browser app/build
# check-all sources: app/commands app/framework/Command.cpp tools/cli
# The context menus on a part deep in an assembly (mitcad#8052, GitHub
# mitcad/Mitcad#2109: about a minute on one of some 250 parts in several
# subassemblies), on two designs mitcad-cli makes: 250 different parts, each
# a box in a component of its own, in 5 assemblies of 5 subassemblies of 10
# parts, and the same boxes as 250 components of the root.
#   - In each, a right click on a part in the view: the first, a second with
#     its face still selected, one with nothing selected; then on its
#     component's row and its body's row in the Browser, each twice.
#   - Every menu opens within MENU_LIMIT_S (how long the script waits), and
#     asks the model no more queries on the nested part than on the flat one,
#     but for the few that belong to its place (NESTED_MORE).
#   - It wants the tree of occurrences no more often on the nested part than
#     on the flat one: a walk of the tree for each ancestor of the part is two
#     more here, also where the queries' answers are shared.
# Every menu's time, from the click until its entries are logged and until
# the application answers with the menu open, is printed for both designs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-nested-context-menu-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-nested-menu.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
MENU_LIMIT_S=10
NESTED_MORE=2

# part x y: a component Part<n> placed there with a 10 mm box.
part() {
  echo "  {\"cmd\": \"create_component\", \"name\": \"Part$N\", \"transform\": {\"translation\": [$1, $2, 0]}},"
  echo '  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],'
  echo '    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},'
}
# parts nested|flat: the design's commands, 25 columns of 10 parts.
parts() {
  local a s k
  N=0
  echo '['
  for a in 1 2 3 4 5; do
    [ "$1" = flat ] || echo "  {\"cmd\": \"create_component\", \"name\": \"Asm$a\"},"
    for s in 1 2 3 4 5; do
      [ "$1" = flat ] || echo "  {\"cmd\": \"create_component\", \"name\": \"Sub$a$s\"},"
      for k in 1 2 3 4 5 6 7 8 9 10; do
        N=$((N + 1))
        part $((20 * (5 * (a - 1) + s - 1))) $((20 * (k - 1)))
        if [ "$1" = flat ]; then
          echo '  {"cmd": "activate_component", "component": "C0"},'
        else
          echo "  {\"cmd\": \"activate_component\", \"component\": \"Sub$a$s\"},"
        fi
      done
      [ "$1" = flat ] || echo "  {\"cmd\": \"activate_component\", \"component\": \"Asm$a\"},"
    done
    [ "$1" = flat ] || echo '  {"cmd": "activate_component", "component": "C0"},'
  done
  echo '  {"cmd": "set_view_show", "construction": false}'
  echo ']'
}
for design in flat nested; do
  parts "$design" > "$WORK/$design.json"
  "$CLI" run "$WORK/$design.json" --save "$WORK/$design.mitcad" > "$WORK/cli.log" 2>&1 ||
    { tail -n 40 "$WORK/cli.log"; ui_fail "mitcad-cli ($design)"; }
done

declare -A READS TREES

# open_menu design "what" context|browser "x y": a right click there; its
# menu's time printed, its reads of the model kept; the menu closed again.
open_menu() {
  local began listed line
  ui_wait_idle
  ui_apart $4 # from the last menu's click there: no double-click
  ui_mark
  ui_now_ms
  began=$UI_NOW_MS
  xdotool mousemove $4 click 3
  while ! grep -q "^Context menu: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); do
    ui_now_ms
    [ $((UI_NOW_MS - began)) -lt $((MENU_LIMIT_S * 1000)) ] ||
      ui_fail "$1, $2: no context menu within $MENU_LIMIT_S s"
    sleep 0.02
  done
  ui_now_ms
  listed=$((UI_NOW_MS - began))
  ui_sync
  ui_now_ms
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Model reads of the $3 menu: " | tail -1)
  [ -n "$line" ] || ui_fail "$1, $2: the $3 menu's reads of the model are not shared"
  READS[$1 $2]=$(sed -n 's/^Model reads of the .*: \([0-9]*\) in .*/\1/p' <<< "$line")
  TREES[$1 $2]=$(sed -n 's/^Model reads of the .*; components \([0-9]*\) times.*/\1/p' <<< "$line")
  [ -n "${TREES[$1 $2]}" ] || ui_fail "$1, $2: how often the $3 menu wants the occurrences is not logged: $line"
  echo "ok   $1, $2: entries after $listed ms, shown and answering after $((UI_NOW_MS - began)) ms; $line"
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^(Selection|Context menu) timing: " | sed 's/^/       /'
  ui_step "close the menu (Esc)"           ui_key Escape
}

# open_row "path" "child": the row's branch opened, unless the child is in sight.
open_row() {
  ui_place_valid "Browser $1/$2" && return
  ui_mark
  ui_step "open $1 (its arrow)"            ui_click_logged "Browser arrow $1"
  ui_expect_new "Browser row expanded: $1" "$1 is open"
}

# row_menus design "what" "row": the row's menu twice, its place read anew for
# each: the first one selects the row, which can move the rows.
row_menus() {
  local at time
  for time in "first" "still selected"; do
    at=$(ui_logged_at "Browser $3") || ui_failed_within "$at"
    open_menu "$1" "$2, $time" browser "$at"
  done
}

# menus design occurrence "row" "opened row|child"...: all the menus of a part.
menus() {
  local design=$1 occurrence=$2 row=$3 at body place
  shift 3
  UI_WINDOW_WAIT=60 ui_start_app --open "$WORK/$design.mitcad"
  ui_expect_log "Opened $WORK/$design.mitcad" "the $design design opened"
  ui_step "top view (search)"              ui_command "Top View"
  ui_step "fit (F6)"                       ui_key F6
  ui_wait_idle
  ui_sync
  body=$(sed -n "s|^\(Body [^ ]* in $occurrence\) at .*|\1|p" "$UI_LOG" | tail -1)
  [ -n "$body" ] || ui_fail "the body of $occurrence is not in the view"
  at=$(ui_logged_at "$body") || ui_failed_within "$at"
  # Fitted, a part is so small that its corners and edges can take a click
  # on its middle. Zoomed in about that middle, which stays put, it is a
  # face's (as in ui-browser-rows-test.sh).
  ui_mark
  ui_step "zoom in at the part's middle"   xdotool mousemove $at click --repeat 14 --delay 60 4
  ui_expect_new "$body at" "the zoom ended, the places are logged anew"
  open_menu "$design" "view, first" context "$at"
  grep "^Selected: 1 face " "$UI_LOG" | tail -1 | grep -qF " in $occurrence]" ||
    ui_fail "the right click did not select a face of $occurrence: $(grep "^Selected: " "$UI_LOG" | tail -1)"
  open_menu "$design" "view, still selected" context "$at"
  ui_step "clear the selection (Esc)"      ui_key Escape
  open_menu "$design" "view, again" context "$at"
  ui_step "clear the selection (Esc)"      ui_key Escape

  for place in "$@"; do
    open_row "${place%|*}" "${place#*|}"
  done
  row_menus "$design" "component row" "$row"
  open_row "$row" "Bodies"
  # The body has its component's name. Its row can be open but below the rows
  # in sight, so it is looked for there before the folder's arrow is clicked,
  # which would fold it.
  body=${row##*/}
  body=${body%:*}
  ui_browser_reveal "Browser $row/Bodies/$body"
  open_row "$row/Bodies" "$body"
  row_menus "$design" "body row" "$row/Bodies/$body"
  ui_stop_app
}

ui_start_display

echo "--- 250 parts in the root"
menus flat O5 "Root/Part5:1"

echo "--- 250 parts in 25 subassemblies of 5 assemblies"
# Asm3 is O113 (after two assemblies of 1 + 5 * 11 components), Sub33 O136,
# its fifth part O141.
menus nested O113/O136/O141 "Root/Asm3:1/Sub33:1/Part125:1" \
  "Root/Asm3:1|Sub33:1" "Root/Asm3:1/Sub33:1|Part125:1"

echo "--- What the menus asked the model"
for what in "view, first" "view, still selected" "view, again" "component row, first" \
  "component row, still selected" "body row, first" "body row, still selected"; do
  flat=${READS[flat $what]} nested=${READS[nested $what]}
  [ "$nested" -le $((flat + NESTED_MORE)) ] ||
    ui_fail "$what: $nested queries on the nested part, $flat on the flat one"
  echo "ok   $what: $nested queries on the nested part, $flat on the flat one"
  flat=${TREES[flat $what]} nested=${TREES[nested $what]}
  [ "$nested" -le "$flat" ] ||
    ui_fail "$what: the occurrences wanted $nested times on the nested part, $flat times on the flat one"
  echo "ok   $what: the occurrences wanted $nested times on the nested part, $flat times on the flat one"
done

ui_finish "UI context menus in a nested assembly"

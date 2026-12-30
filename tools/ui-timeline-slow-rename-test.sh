#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp
# check-all sources: app/browser/MainWindowTimelinePanel.cpp app/browser/TimelineWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestSync.cpp tools/cli
# check-all sources: tools/ui-scripts/timeline-slow-rename.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-slow-rename-list.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-slow-rename.json
# A slow second click renames a timeline feature, as on a Browser row
# (mitcad#4576, GitHub mitcad/Mitcad#1580), through the real UI on a design
# that mitcad-cli makes (tools/ui-scripts/timeline-slow-rename.json:
# Sketch1, Extrude1, Plane1):
# In the Floating layout (the Docked one:
# tools/ui-timeline-slow-rename-docked-test.sh, twice a day, mitcad#6063):
#   - The strip (the shared input
#     script tools/ui-scripts/timeline-slow-rename.mitcad-ui): a first
#     click selects and opens no editor; a second click on the selected
#     feature after the double-click interval opens the strip's editor,
#     Enter renames, Esc keeps the name; a double-click edits the feature
#     once and renames nothing; a Shift+click, a click while two features
#     are selected and a drag rename nothing; the context menu's Rename
#     still opens the editor; F2 on the feature selected with a first
#     click opens it too, Enter renames, Esc keeps the name (mitcad#4695:
#     the driver's press gives the strip and the list the keyboard focus,
#     as a person's click does); with Fillet's panel open the slow second
#     click is refused as the menu's Rename, once in the band, and opens
#     no editor (mitcad#5426).
#   - The History list (timeline-slow-rename-list.mitcad-ui,
#     the History list chosen in the settings): the same in the rows, the
#     editor in the row; a click on the selected row's eye renames nothing.
#   - The Timeline in its own window (View › Panels › Timeline in Separate
#     Window), with real pointer input: the slow second
#     click opens the editor there and Enter renames; a click on another
#     feature right after a second click cancels it.
# The double-click interval is the test's (MITCAD_TEST_DOUBLE_CLICK_MS,
# mitcad#6063): short in the shared scripts, whose driver sends a
# double-click as one, so that a wait longer than it is short too; long with
# the real pointer, where the second and the next click must both reach the
# application within it, however loaded the machine.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-slow-rename-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# The layout this run checks: Floating, the default one. The Docked pass is
# a test of its own, tools/ui-timeline-slow-rename-docked-test.sh, which
# runs this script with docked, twice a day (mitcad#6063).
UI_LAYOUT_PASS=${UI_LAYOUT_PASS:-floating}
# The double-click interval of the shared scripts and of the real pointer's
# part (milliseconds), and there a pause longer than it (seconds).
SCRIPT_INTERVAL=200
POINTER_INTERVAL=1200
POINTER_PAUSE=1.5
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-slow-rename.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The driver's own tick (mitcad#5994): the "longer than a double-click"
# windows are the scripts' sleeps, three of the interval, not the tick.
export MITCAD_TEST_WORK=$work
design=$work/slow-rename.mitcad
"$cli" run "$here/ui-scripts/timeline-slow-rename.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display

# presentation strip|list: the settings the next start reads, the timeline
# as a strip or a History list (and nothing else kept from a run before).
presentation() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[timeline]\npresentation=%s\n' "$1" > "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# count PATTERN: the log's lines that match it.
count() { grep -cE "$1" "$UI_LOG"; }

# run_script NAME LAYOUT: a shared script on the design in that layout;
# Extrude1 renamed, the feature edited once (the double-click), and the
# slow second click renaming twice (Extrude1 and Block), never in the
# other gestures (F2 included); Sketch1 renamed with F2 and Enter; in
# Fillet the slow second click refused, each refusal once in the band.
run_script() {
  local name=$1 layout=$2 edits
  echo "=== $name, $layout"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$name.mitcad-ui
  export MITCAD_TEST_DOUBLE_CLICK_MS=$SCRIPT_INTERVAL
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name, $layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name, $layout: the driver failed"; exit 1; }
  UI_RUNNER=""
  unset MITCAD_TEST_INPUT
  ui_expect_log 'TestDriver: done' "$name, $layout: the script ran to its end"
  # (ui_expect_log matches a fixed text, not a pattern.)
  ui_expect_log "Double-click interval: $SCRIPT_INTERVAL ms" "$name, $layout: the scripts' double-click interval"
  ui_expect_log 'Renamed Extrude1 to Block' "$name, $layout: the slow second click renamed Extrude1"
  ui_expect_log 'Renamed Sketch1 to Profile' "$name, $layout: F2 and Enter renamed Sketch1 (mitcad#4695)"
  edits=$(count '^Editing F2 with Extrude')
  [ "$edits" = 1 ] || ui_fail "$name, $layout: the double-click edited $edits times, once expected"
  echo "ok   $name, $layout: the double-click edited the feature once"
  # With Fillet's panel open the slow second click asks and is refused
  # (mitcad#5426): the first click there may be one too, if the feature was
  # already the only one selected.
  refused=$(count '^Timeline slow click rename of Plane1 refused: Finish the command or the sketch first[.]$')
  [ "$refused" -ge 1 ] || ui_fail "$name, $layout: the slow second click in Fillet was not refused"
  [ "$(count '^Timeline slow click renames ')" = $((2 + refused)) ] ||
    ui_fail "$name, $layout: $(count '^Timeline slow click renames ') slow second clicks asked, $((2 + refused)) expected"
  echo "ok   $name, $layout: two slow second clicks renamed, $refused refused in Fillet, no other gesture"
  [ "$(count '^Status error: Finish the command or the sketch first[.]$')" = "$refused" ] ||
    ui_fail "$name, $layout: $(count '^Status error: Finish the command or the sketch first[.]$') refusals in the band, $refused expected"
  echo "ok   $name, $layout: each refusal said once"
}

# window_at NAME: the screen point of NAME's cell in the Timeline's own
# window: its place in that window (the last "Timeline NAME at x,y" since
# WINDOW_MARK) plus the window's place on the screen (the last "Timeline in
# its own window: x,y …", "Timeline window placed: x,y …" or "Timeline
# window shown: x,y …" since then).
window_at() {
  local since="" line="" px py wx wy
  for _ in $(seq 1 25); do
    since=$(tail -n +$((WINDOW_MARK + 1)) "$UI_LOG")
    line=$(grep -E "^Timeline $1 at -?[0-9]+,-?[0-9]+$" <<< "$since" | tail -1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  [ -n "$line" ] || ui_fail "no place of $1 in the Timeline's own window"
  read -r px py <<< "$(sed -E 's/.* at (-?[0-9]+),(-?[0-9]+)$/\1 \2/' <<< "$line")"
  line=$(grep -E '^Timeline (in its own window|window placed|window shown): -?[0-9]+,-?[0-9]+ ' <<< "$since" | tail -1)
  [ -n "$line" ] || ui_fail "no place of the Timeline's own window"
  read -r wx wy <<< "$(sed -E 's/^[^:]*: (-?[0-9]+),(-?[0-9]+) .*/\1 \2/' <<< "$line")"
  echo $(((wx + px) * UI_SCALE)) $(((wy + py) * UI_SCALE))
}

# window_run LAYOUT: the Timeline in its own window, with real pointer
# input (the in-process driver's clicks reach the design window only).
window_run() {
  local layout=$1 at sketch plane
  echo "=== The Timeline in its own window, $layout"
  presentation strip
  export MITCAD_TEST_DOUBLE_CLICK_MS=$POINTER_INTERVAL
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --open "$design"
  ui_expect_log "Double-click interval: $POINTER_INTERVAL ms" "$layout: the pointer's double-click interval"
  ui_mark
  WINDOW_MARK=$UI_MARK
  ui_step "Timeline in Separate Window (search)" ui_command "Timeline in Separate Window"
  ui_expect_new "Timeline in its own window: " "$layout: the Timeline in its own window"
  sleep 1 # its place settles
  ui_focus_dialog '^Timeline$'
  at=$(window_at Extrude1) || ui_failed_within "$at"
  ui_mark
  xdotool mousemove $at click 1
  ui_sync
  sleep "$POINTER_PAUSE" # longer than a double-click
  ui_sync
  grep -q '^Renaming ' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$layout: the first click opened an editor"
  echo "ok   $layout: the first click selects, no editor"
  xdotool mousemove $at click 1
  ui_expect_new "Renaming Extrude1 in the timeline" "$layout: the slow second click opens the editor"
  ui_sync
  ui_key ctrl+a
  xdotool type --delay 40 "Block"
  ui_key Return
  ui_expect_new "Renamed Extrude1 to Block" "$layout: Enter renames Extrude1 to Block"
  ui_sync
  # A click on another feature right after the second click: no rename.
  sketch=$(window_at Sketch1) || ui_failed_within "$sketch"
  plane=$(window_at Plane1) || ui_failed_within "$plane"
  xdotool mousemove $sketch click 1
  ui_sync
  sleep "$POINTER_PAUSE"
  ui_mark
  xdotool mousemove $sketch click 1 mousemove $plane click 1
  sleep "$POINTER_PAUSE"
  ui_sync
  ui_expect_new "Timeline slow click on Sketch1 cancelled" "$layout: the click on Plane1 cancels Sketch1's rename"
  grep -q '^Renaming ' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "$layout: a rename editor opened after the click on another feature"
  echo "ok   $layout: no editor after the click on another feature"
  ui_stop_app
}

presentation strip
run_script timeline-slow-rename "$UI_LAYOUT_PASS"
presentation list
run_script timeline-slow-rename-list "$UI_LAYOUT_PASS"
window_run "$UI_LAYOUT_PASS"
ui_finish 'UI timeline slow second click rename'

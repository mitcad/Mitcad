#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FloatingPanelWindow.cpp app/framework/FloatingPanelWindow.hpp
# check-all sources: app/framework/TestDriverDocks.cpp app/framework/DockState.cpp app/MainWindowDocks.cpp
# check-all sources: tools/ui-scripts/floating-panel-owner-float.mitcad-ui
# check-all sources: tools/ui-scripts/floating-panel-owner-restored.mitcad-ui
# The floated panels without task bar entries of their own (mitcad#4368,
# after mitcad#4326; GitHub mitcad/Mitcad#1488), as the X server holds
# them: two Docked starts of MitCad with the input scripts
# tools/ui-scripts/floating-panel-owner-*.mitcad-ui:
#   1. float: nothing kept; the Browser floated with its Float button, the
#      Command panel floated at a place, the Timeline floated, hidden from
#      View › Panels and shown again; kept when MitCad ends.
#   2. restored: the next start restores the three floating.
# After each, the test driver's expect-dock-owned has read each panel's
# native window through MitCad's own X connection and logged it; this test
# then reads the same windows again with xprop, as another X client (a
# task bar) does: _NET_WM_STATE has _NET_WM_STATE_SKIP_TASKBAR,
# WM_TRANSIENT_FOR is the main window, _NET_WM_WINDOW_TYPE is
# _NET_WM_WINDOW_TYPE_NORMAL (tiling, maximize and resizing stay,
# mitcad#3259), and with a window manager WM_STATE is Normal (mapped, not
# minimized). The script waits meanwhile for the file this test makes
# ($MITCAD_PANEL_OWNER_READ/<stage>).
#
# Runs headless on Xvfb (see ui-test-lib.sh) with openbox, a window manager
# that takes and keeps the EWMH properties (it writes _NET_WM_STATE back
# itself, and removes it when a window is withdrawn, as the desktops' window
# managers do). Without openbox the test notes so and reads the properties
# as MitCad wrote them, with no window manager taking them. Without xprop
# (x11-utils, tools/dev-env/install-packages.sh) it notes so and keeps the
# driver's own read of the same properties from the X server.
# MitCad is started here, not with ui_start_app (as
# tools/ui-dock-state-test.sh), so that it ends by itself after each script
# and keeps its docks.
# Usage: tools/ui-floating-panel-owner-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
ui_layout_only docked "panels floated from the Docked layout's docks"
WM_PID=""
stop_wm() {
  if [ -n "$WM_PID" ]; then
    kill "$WM_PID" 2> /dev/null
    wait "$WM_PID" 2> /dev/null
  fi
  WM_PID=""
}
trap 'ui_cleanup; stop_wm' EXIT
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
READ_DIR=$UI_CONFIG/panel-owner-read
export MITCAD_PANEL_OWNER_READ=$READ_DIR
mkdir -p "$READ_DIR"
HAVE_XPROP=1
if ! command -v xprop > /dev/null 2>&1; then
  HAVE_XPROP=0
  echo "note: xprop (x11-utils) is not installed: the floated panels' properties as the test driver read them from the X server, not read again"
fi

# start_wm: openbox on the test's display, until it has taken the screen
# (_NET_SUPPORTING_WM_CHECK on the root window).
start_wm() {
  if ! command -v openbox > /dev/null 2>&1; then
    echo "note: openbox is not installed: no window manager, the properties as MitCad wrote them"
    return
  fi
  openbox --sm-disable > "$UI_CONFIG/openbox.log" 2>&1 &
  WM_PID=$!
  for _ in $(seq 1 100); do
    kill -0 "$WM_PID" 2> /dev/null || break
    if [ "$HAVE_XPROP" = 0 ]; then
      # No xprop to see openbox take the screen: give it a second.
      sleep 1
      if kill -0 "$WM_PID" 2> /dev/null; then
        echo "ok   openbox runs on the test display"
        return
      fi
      break
    fi
    if xprop -root _NET_SUPPORTING_WM_CHECK 2> /dev/null | grep -q 'window id'; then
      echo "ok   openbox manages the test display"
      return
    fi
    sleep 0.1
  done
  ui_fail "openbox did not start on the test display: $(tail -5 "$UI_CONFIG/openbox.log")"
}

# read_with_xprop stage: each floated panel's X window, read with xprop.
read_with_xprop() {
  local stage=$1 dock line window main state transient owner type first wmstate
  for dock in browserDock commandDock timelineDock; do
    line=$(grep -E "^TestDriver: dock $dock owned by the main window: " "$UI_LOG" | tail -1)
    if [[ ! $line =~ window\ (0x[0-9a-f]+),\ main\ window\ (0x[0-9a-f]+) ]]; then
      ui_fail "$stage: no X windows logged for $dock"
    fi
    window=${BASH_REMATCH[1]}
    main=${BASH_REMATCH[2]}
    if [ "$HAVE_XPROP" = 0 ]; then
      echo "ok   $stage: $dock's X window $window as the driver read it: ${line#*; }"
      continue
    fi
    # The window manager takes the window a moment after MitCad shows it.
    for _ in $(seq 1 25); do
      state=$(xprop -id "$window" _NET_WM_STATE 2>&1)
      wmstate=$(xprop -id "$window" WM_STATE 2>&1)
      if [[ $state == *_NET_WM_STATE_SKIP_TASKBAR* ]] &&
        { [ -z "$WM_PID" ] || [[ $wmstate == *"window state: Normal"* ]]; }; then
        break
      fi
      sleep 0.2
    done
    case "$state" in
    *_NET_WM_STATE_SKIP_TASKBAR*) ;;
    *) ui_fail "$stage: $dock's window $window is in the task bar: $state" ;;
    esac
    transient=$(xprop -id "$window" WM_TRANSIENT_FOR 2>&1)
    owner=$(grep -oE '0x[0-9a-f]+' <<< "$transient" | tail -1)
    if [ -z "$owner" ] || [ $((owner)) -ne $((main)) ]; then
      ui_fail "$stage: $dock's window $window is not transient for the main window $main: $transient"
    fi
    type=$(xprop -id "$window" _NET_WM_WINDOW_TYPE 2>&1)
    first=$(sed -nE 's/^_NET_WM_WINDOW_TYPE\(ATOM\) = ([A-Z_]+).*/\1/p' <<< "$type")
    if [ "$first" != _NET_WM_WINDOW_TYPE_NORMAL ]; then
      ui_fail "$stage: $dock's window $window is not a normal window: $type"
    fi
    if [ -n "$WM_PID" ]; then
      case "$wmstate" in
      *"window state: Normal"*) ;;
      *) ui_fail "$stage: the window manager does not show $dock's window $window: $wmstate" ;;
      esac
    fi
    echo "ok   $stage: $dock's X window $window: _NET_WM_STATE_SKIP_TASKBAR, WM_TRANSIENT_FOR the main window $main, _NET_WM_WINDOW_TYPE_NORMAL"
  done
}

# run name script: one Docked start of MitCad running
# tools/ui-scripts/floating-panel-owner-<script>.mitcad-ui; once the driver
# has logged the three panels owned, read_with_xprop and the file the
# script waits for. The app ends with the script.
run() {
  local name=$1 script=$2 read=0
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/floating-panel-owner-$script.mitcad-ui
  "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=docked > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    if [ "$read" = 0 ] && grep -q '^TestDriver: dock timelineDock owned by the main window: ' "$UI_LOG"; then
      read_with_xprop "$name"
      touch "$READ_DIR/$script"
      read=1
    fi
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the floating panel driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the floating panel driver failed: $(grep -E 'TestDriver|Floating panel' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  [ "$read" = 1 ] || ui_fail "$name: the floated panels were never logged as owned by the main window"
  ui_expect_log 'TestDriver: done' "$name"
  grep -E '^TestDriver: dock [a-zA-Z]+ owned |^Floating panel |^Dock state' "$UI_LOG" | sed 's/^/     /'
}

ui_start_display
start_wm

run "1. floated: the Float button, a place, shown again from View › Panels" float
ui_expect_log 'Dock state saved: ' "1. the docks kept when MitCad ends"
for dock in browserDock commandDock timelineDock; do
  grep -qE "^floating.$dock.screen=" "$CONF" || ui_fail "1. the floating $dock is not kept"
done
echo "ok   1. the three floating panels kept"

run "2. restored floating at the next start" restored

ui_finish 'UI floated panels owned by the main window (X11 properties)'

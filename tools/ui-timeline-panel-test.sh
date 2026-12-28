#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/MainWindowTimelinePanel.cpp app/browser/TimelineWindow.cpp
# check-all sources: app/browser/TimelineWindow.hpp app/browser/TimelineWindowPlace.hpp
# check-all sources: app/framework/ToolbarPanelReveal.cpp app/framework/ToolbarPanelReveal.hpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp
# check-all sources: app/browser/MainWindowTimelineList.cpp app/MainWindow.cpp app/WindowManager.cpp
# check-all sources: tools/ui-scripts/timeline-panel-hide.mitcad-ui tools/ui-scripts/timeline-panel-hide-restart.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-panel-hide-tabs.mitcad-ui app/MainWindowDocks.cpp
# check-all sources: tools/ui-scripts/timeline-panel-hide-tabs-floating.mitcad-ui app/WindowManager.hpp
# check-all sources: app/MainWindowPanelLayouts.cpp app/framework/PanelLayouts.cpp app/framework/TestDriverDocks.cpp
# View › Panels › Timeline and Timeline in Separate Window (mitcad#3663,
# GitHub mitcad/Mitcad#1238) through the real UI, in the Floating and the
# Docked layout, each with a fresh profile and two starts of MitCad running
# the shared input scripts, and in the Docked layout a third start:
#   1. tools/ui-scripts/timeline-panel-hide.mitcad-ui: Alt+Shift+T hides the
#      Timeline (the view's room grows, the way back said once), a rest at
#      the view's bottom edge reveals it over the view (the room stays), its
#      filter menu keeps it, it goes once the pointer left it, Search
#      Timeline and View › Panels › Timeline show it, the strip in a window
#      of its own is hidden by Alt+Shift+T with that window active, Restore
#      Default Layout gives the default back; it ends hidden in its window.
#   2. tools/ui-scripts/timeline-panel-hide-restart.mitcad-ui: hidden at the
#      next start, shown again in its window, back in the design window,
#      revealed at the edge, Alt+Shift+T shows it and keeps it so.
#   3. Docked, a fresh profile: tools/ui-scripts/timeline-panel-hide-tabs.mitcad-ui
#      (mitcad#4494, GitHub mitcad/Mitcad#1560): two designs as tabs, each
#      with its floated Timeline, one in sight, through tab switches,
#      Alt+Shift+T and Preferences › Display › Timeline; a separate design
#      window's Timeline covering the first's; that window's Timeline moved
#      away, Alt+Shift+T off and on: the first's shown again (mitcad#4544).
#   4. Floating, a fresh profile: tools/ui-scripts/timeline-panel-hide-tabs-floating.mitcad-ui
#      (mitcad#4544): two designs as tabs with Timeline in Separate Window,
#      one Timeline window in sight through tab switches and Alt+Shift+T.
# A window on a second display and its recovery when that display is gone
# need a real second display: checked by hand (the unit test
# timeline_window_place covers the placement rule).
#
# Runs headless on Xvfb (see ui-test-lib.sh). MitCad is started here, not with
# ui_start_app: the scripts drive the window from their first line.
# Usage: tools/ui-timeline-panel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
CONF=$UI_CONFIG/Mitcad/Mitcad.conf

# run layout script name: one start of MitCad in the layout, running
# tools/ui-scripts/timeline-panel-hide<script>.mitcad-ui; the app ends with it.
run() {
  local layout=$1 name=$3
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/timeline-panel-hide$2.mitcad-ui
  "$UI_APP" --no-recovery --ui=qt --no-mcp "--chrome=$layout" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the timeline panel driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the timeline panel driver failed: $(grep -E 'TestDriver|^Timeline (hidden|shown|revealed|reveal band|in its|back|window|restored)' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name"
  grep -E '^Timeline (hidden|shown|revealed|reveal band|in its|back|window|restored|dragged)' "$UI_LOG" | sed 's/^/     /'
}

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  # The room the Timeline takes from the view, as one number that grows when
  # it hides: Floating, the top of the navigation bar (the bottom cards'
  # row moves down); Docked, the view's height. The scripts read these.
  # Floating reads only a layout without the message band: the band sits
  # between the navigation bar and the Timeline, so a hint or notice that
  # shows at one reading and has faded at another would move the bar by the
  # band's row (the captures wait for the band to fade, 6 s).
  if [[ $layout == floating ]]; then
    export MITCAD_TIMELINE_SHOWN_ROOM='^Floating cards: (?=.*; timelineDock \d)(?!.*; messageBandCard ).*; navigationBar \d+,(\d+) '
    export MITCAD_TIMELINE_HIDDEN_ROOM='^Floating cards: (?!.*; timelineDock )(?!.*; messageBandCard ).*; navigationBar \d+,(\d+) '
    export MITCAD_TIMELINE_ROOM='^Floating cards: (?!.*; messageBandCard ).*; navigationBar \d+,(\d+) '
    export MITCAD_TIMELINE_WINDOW_SHOWN='^Timeline window shown: '
  else
    export MITCAD_TIMELINE_SHOWN_ROOM='^View area \d+ \d+ \d+ (\d+)$'
    export MITCAD_TIMELINE_HIDDEN_ROOM='^View area \d+ \d+ \d+ (\d+)$'
    export MITCAD_TIMELINE_ROOM='^View area \d+ \d+ \d+ (\d+)$'
    export MITCAD_TIMELINE_WINDOW_SHOWN='^Timeline shown$'
  fi
  # A fresh profile for each layout (the way back is said once per profile).
  mkdir -p "$(dirname "$CONF")"
  : > "$CONF"
  run "$layout" "" "$layout: hidden, revealed, shown, in its own window, the default layout"
  grep -q '^timelineHidden=true$' "$CONF" || ui_fail "$layout: the hidden state is not kept in $CONF"
  echo "ok   $layout: the hidden state kept in the settings"
  if [[ $layout == floating ]]; then
    grep -q '^timelineWindow\\detached=true$' "$CONF" || ui_fail "$layout: the window of its own is not kept in $CONF"
    grep -q '^timelineWindow\\geometry=' "$CONF" || ui_fail "$layout: the window's place is not kept in $CONF"
    echo "ok   $layout: the window of its own and its place kept in the settings"
  fi
  run "$layout" "-restart" "$layout: hidden after the restart, in its window, revealed, shown again"
  grep -q '^timelineHidden=false$' "$CONF" || ui_fail "$layout: the shown state is not kept in $CONF"
  echo "ok   $layout: the shown state kept in the settings"
  if [[ $layout == floating ]]; then
    grep -q '^timelineWindow\\detached=false$' "$CONF" || ui_fail "$layout: back in the design window is not kept in $CONF"
    echo "ok   $layout: back in the design window kept in the settings"
    : > "$CONF"
    run "$layout" "-tabs-floating" "$layout: one Timeline window in sight with two designs as tabs"
    grep -E '^TestDriver: floating timelineWindow ' "$UI_LOG" | sed 's/^/     /'
  fi
  if [[ $layout == docked ]]; then
    : > "$CONF"
    run "$layout" "-tabs" "$layout: one floated Timeline in sight with two designs as tabs and windows"
    grep -E '^Floating (panel|panels) ' "$UI_LOG" | sed 's/^/     /'
  fi
done

ui_finish 'UI timeline panel test'

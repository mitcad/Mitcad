#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PlaneNormalMarkers.cpp app/view/PlaneNormalMarkers.hpp app/framework/PointingMarker.cpp
# check-all sources: app/framework/PointingMarker.hpp app/framework/ManipulatorOverlay.cpp app/framework/CommandSession.cpp
# check-all sources: app/commands/ConstructCommands.cpp app/MainWindowOrigin.cpp app/MainWindowBrowserHover.cpp
# check-all sources: app/MainWindow.cpp app/framework/Theme.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-normal-marker.mitcad-ui tools/ui-scripts/plane-normal-marker.json
# The Plane normal marker (mitcad#6564, GitHub mitcad/Mitcad#1910) through
# the real UI (tools/ui-scripts/plane-normal-marker.mitcad-ui) on a design
# that mitcad-cli makes (tools/ui-scripts/plane-normal-marker.json): it
# starts at the plane's origin, is left out where the command's own arrow
# shows the normal, reads on a light and a dark view, and shows on a
# finished construction plane selected, or hovered in the view or the
# Browser, not while a command runs nor for a hidden plane.
#
# Its files stay in build/ui-plane-normal-marker, written over by the next
# run. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plane-normal-marker-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-plane-normal-marker
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the script's color-scheme request, so that the view,
# whose background follows the theme, stays light.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/plane-normal-marker.mitcad-ui
"$cli" run "$here/ui-scripts/plane-normal-marker.json" --save "$work/plane-normal-marker.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run plane-normal-marker.json failed"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plane-normal-marker.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'plane normal marker driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preview marker color Offset Plane normal: #e6ebf1 on a dark view' 'light ink on a dark view'
ui_expect_log 'Plane normal F3 world 0.000,0.000,100.000 direction 0.000,0.000,-1.000' "a finished plane's saved normal from its origin"
ui_expect_log 'Plane normal F5 in O1 world 0.000,180.000,0.000' "a placed component's plane where its occurrence places it"
ui_expect_log 'TestDriver: done' 'the Plane normal marker'
ui_finish 'UI plane normal marker'

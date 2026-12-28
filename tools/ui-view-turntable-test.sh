#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/LiveTurntable.hpp app/view/LiveTurntableView.cpp app/view/ViewTurntable.cpp
# check-all sources: app/view/Turntable.cpp app/view/ViewNavigation.hpp app/view/Navigation.hpp
# check-all sources: app/view/NavigationPreferences.hpp app/view/NavigationBar.cpp app/framework/NavigationBarPins.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp app/view/SpaceMouseView.cpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/view-turntable.mitcad-ui tools/ui-scripts/turntable.json
# View › Turntable (mitcad#3249, GitHub mitcad/Mitcad#897) through the real
# UI: the shared input script tools/ui-scripts/view-turntable.mitcad-ui
# (also run by tools/ui-windows-view-turntable-test.ps1) on the block that
# mitcad-cli makes (tools/ui-scripts/turntable.json), in the Floating and
# then the Docked layout, each with settings of its own: Turntable pinned
# to the navigation bar after Edit Parameters; a click turns the view about
# the design's Z axis through the block's middle at 30°/s; Preferences ›
# Navigation's Turntable speed applies at once and is saved; a second click
# stops it after successive full turns, the camera turned about the axis
# by the angle turned, its tilt, target and zoom kept, the design's
# revision unchanged; the wheel, an arrow key and Fit stop it too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-turntable-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-view-turntable.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
# The Preferences dialog keeps its changes with OK, its default button.
export MITCAD_TEST_PREFERENCES_DONE=Return
export MITCAD_TEST_INPUT=$here/ui-scripts/view-turntable.mitcad-ui
"$cli" run "$here/ui-scripts/turntable.json" --save "$work/turntable.mitcad" || exit 1
ui_start_display
settings_root=$XDG_CONFIG_HOME
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== View › Turntable ($chrome)"
  # Settings of the round's own: the default pins and speed each time.
  export XDG_CONFIG_HOME=$settings_root/$chrome
  mkdir -p "$XDG_CONFIG_HOME"
  cp "$work/turntable.mitcad" "$work/run-$chrome.mitcad" || { ui_fail 'the design could not be copied'; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/run-$chrome.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View turntable off (a second click): ' "$chrome: the second click stopped the turn"
  ui_expect_log 'View turntable off (the wheel): ' "$chrome: the wheel stopped the turn"
  ui_expect_log 'View turntable off (an arrow key): ' "$chrome: an arrow key stopped the turn"
  ui_expect_log 'View turntable off (Fit): ' "$chrome: Fit stopped the turn"
  ui_expect_log 'TestDriver: done' "$chrome: View › Turntable (mitcad#3249): every step of the script"
done
ui_finish 'UI view turntable'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/OcctViewerCubePlace.cpp
# check-all sources: app/OcctViewerCubeNavigate.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/cube-hidden.mitcad-ui
# Show the orientation cube on Preferences › Display (mitcad#5428) through
# the real UI (tools/ui-scripts/cube-hidden.mitcad-ui), Floating, on the
# demo block and a new design: cleared, the cube and its whole corner
# hidden in both windows and taking no click, the view still turned by
# Home, the keys 7 and 1 and View › Standard Views; selected again, the
# cube back at the place it was moved to; Restore Defaults shows it again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-hidden-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The screenshots stay in the git-ignored build folder.
work=$root/build/ui-cube-hidden
mkdir -p "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/cube-hidden.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --demo
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hidden cube driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -E 'TestDriver|Orientation cube|Preferences: orientation' "$UI_LOG" | tail -20 >&2; exit 1; }
ui_expect_log 'Preferences: orientation cube hidden' 'Show the orientation cube cleared in Preferences'
ui_expect_log 'View settings shared with 1 other window(s): keys 0x200000' 'the other window followed'
ui_expect_log 'Floating cube corner: hidden' 'the Floating layout keeps no room for the hidden cube'
ui_expect_log 'Preferences: orientation cube shown' 'selected again: the cube back'
ui_expect_log 'TestDriver: done' 'the cube hidden and shown again in two windows'
ui_finish 'UI hidden orientation cube'

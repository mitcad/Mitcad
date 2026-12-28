#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/update app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverWindowFit.cpp tools/ui-scripts/preferences-check-updates.mitcad-ui
# check-all sources: app/framework/PreferencesPageLayout.hpp
# Check for Updates… on the Updates page of Preferences (mitcad#3838)
# through the real UI, the shared input script
# tools/ui-scripts/preferences-check-updates.mitcad-ui (also run by
# tools/ui-windows-preferences-check-updates-test.ps1 and
# tools/ui-macos-preferences-check-updates-test.sh) with the update tests'
# fake offer (no server, no request), in the Floating and the Docked
# layout, on a test screen of the smallest supported size, 1366 x 768
# (mitcad#3890): the button on the page, the dialog within the screen and
# within 1366 x 690; the channel changed and not accepted asked for that
# check alone; the offer with Install (the notice's tallest state) on the
# page, whole in view with its texts whole, the dialog still within 1366 x
# 690; Install and "downloaded" on the page while Preferences stays open;
# Escape (Cancel) saves nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-check-updates-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
# The smallest supported screen (mitcad#25, mitcad#3890): the page with its
# notice in the tallest state must fit it.
UI_SCREEN_WIDTH=1366
UI_SCREEN_HEIGHT=768
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-check-updates.mitcad-ui
# The administrator's switch off (ui-test-lib.sh sets it: it disables the
# page's Channel choice) and the start-up check off in the test's own
# settings: no automatic check, and the fake offer answers the button
# without a request.
unset MITCAD_NO_UPDATE_CHECK
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[updates]\nautomatic=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# run_layout chrome: the script in that layout, its log checked.
run_layout() {
  echo "--- the $1 layout"
  ui_start_app --ui=qt --no-mcp --chrome="$1"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the Check for Updates driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the shared steps ran to their end"
  ui_expect_log 'Automatic update checks are off' "$1: the start-up check is off"
  grep -q 'turned off by the administrator' "$UI_LOG" && ui_fail "$1: the administrator's switch was on"
  ui_expect_log 'Preferences: Check for Updates on the channel prerelease' \
    "$1: the button checks on the channel the page shows"
  ui_expect_log 'Update check: on the channel prerelease, not the saved one' \
    "$1: the channel changed in the dialog, not saved, is asked for this check"
  ui_expect_log 'Update notice in Preferences (offer): MitCad 999.0.0 is available' "$1: the offer on the page"
  ui_expect_log 'Update notice in Preferences (message): MitCad 999.0.0 is downloaded.' \
    "$1: Install on the page, downloaded"
  grep -q '^Preferences: update checks ' "$UI_LOG" && ui_fail "$1: Escape (Cancel) saved the update settings"
  echo "ok   $1: Escape (Cancel) saved nothing"
}

ui_start_display
run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Check for Updates in Preferences'

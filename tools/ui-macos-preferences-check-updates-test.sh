#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/update app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/preferences-check-updates.mitcad-ui
# Check for Updates… on the Updates page of the Settings window (mitcad#3838)
# on macOS, through the test driver (tools/ui-scripts/preferences-check-updates.mitcad-ui,
# the same script as the Linux and Windows tests') with the update tests'
# fake offer (the driver's step update-fake-offer: no server, no request):
# the button on the page, the window within the screen and within 1366 x
# 690 (what the smallest supported screen, 1366 x 768, shows; mitcad#3890;
# the Settings window has no OK or Cancel, and the fit check asks for none
# there); the check on the channel the page shows (the Settings window
# saves a change at once); the offer with Install (the notice's tallest
# state) whole on the page, the window still within 1366 x 690; Install
# and "downloaded" on the page while the window stays open.
# Usage: tools/ui-macos-preferences-check-updates-test.sh <app> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <app> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${2:-ui-macos-preferences-check-updates}"
UI_TIMEOUT=240

# The administrator's switch off (ui_init sets it: it disables the page's
# Channel choice) and the start-up check off in the run's own settings
# (nocodo.fi/Mitcad.ini on macOS): no automatic check, and the fake offer
# answers the button without a request.
unset MITCAD_NO_UPDATE_CHECK
mkdir -p "$MITCAD_SETTINGS_DIR/nocodo.fi"
printf '\n[updates]\nautomatic=false\n' >> "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/preferences-check-updates.mitcad-ui \
  ui_run_app preferences-check-updates --ui=qt --no-recovery --no-mcp
ui_expect_log 'TestDriver: done' "the shared steps ran to their end"
ui_expect_no_log 'TestDriver: FAIL' "no failed driver assertion"
ui_expect_log 'Automatic update checks are off' "the start-up check is off"
ui_expect_log '^Preferences: Check for Updates on the channel prerelease$' \
  "the button checks on the channel the page shows"
ui_expect_log '^Update notice in Preferences \(offer\): MitCad 999\.0\.0 is available' "the offer on the page"
ui_expect_log '^Update notice in Preferences \(message\): MitCad 999\.0\.0 is downloaded\.' \
  "Install on the page, downloaded"
[ "$UI_FAILURES" = 0 ] || exit 1

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/cloud/CloudConsent.cpp
# check-all sources: app/cloud/CloudController.cpp app/cloud/MainWindowCloud.cpp app/framework/TestDriver.cpp
# The Start page's MitCad Cloud card (mitcad#2322) through the real UI, with
# fresh preferences, the service at a local address where nothing answers
# (MITCAD_CLOUD_SERVICE=http://127.0.0.1:9), the keychain off and a
# browser that does nothing (MITCAD_TEST_CLOUD_BROWSER=true):
#   1. MitCad starts on the Start page: the card under Resources shows the
#      cloud off ("Start page cloud: off") with Turn on MitCad Cloud and the
#      line with the terms' links, its place logged, and nothing was asked
#      of the service (no resume, no registration, no sign-in in the log);
#   2. a click on Turn on MitCad Cloud (cloud.turn_on) starts the one
#      sign-in, with no tick box or further question; on means connected,
#      so with nothing answering the sign-in does not finish: Escape closes
#      its dialog, the cloud stays off and cloud/enabled is not written as
#      on (the controller writes it, with the terms' version, only once a
#      sign-in succeeds: the cloud UI tests' journeys).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-cloud-card-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=http://127.0.0.1:9 MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER=true
# The preference itself decides, not the test hook (cloud/CloudConsent.hpp).
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
ui_start_display
ui_start_app --ui=qt --no-mcp

ui_expect_log 'Start page at launch: shown' 'the Start page at launch'
ui_expect_log 'Start page cloud: off' 'the cloud card shows the cloud off with fresh preferences'
ui_expect_log 'Start page cloud card at ' 'the cloud card'"'"'s place'
ui_expect_log 'Start page cloud turn on at ' 'Turn on MitCad Cloud in sight'
ui_expect_log 'Start page cloud terms at ' 'the line with the terms'"'"' links'
ui_sync
# Nothing was asked of the service before the click.
if grep -qE '^Cloud: (resume failed|registering|signed in|the app.s identity)' "$UI_LOG"; then
  ui_fail 'the service was contacted before MitCad Cloud was turned on'
fi
echo "ok   nothing asked of the service while the cloud is off"

ui_mark
ui_step 'Turn on MitCad Cloud' ui_click_logged 'Start page cloud turn on'
ui_expect_new 'Start page chosen: Turn on MitCad Cloud' 'the click starts the sign-in, no further question'
ui_expect_new 'Cloud: connecting' 'the sign-in is the step that connects'
ui_sync
ui_key Escape
ui_expect_new 'Cloud: the sign-in did not finish; MitCad Cloud stays off' 'a sign-in that does not finish leaves it off'
settings=$UI_CONFIG/Mitcad/Mitcad.conf
if awk '/^\[/ { group = $0 } group == "[cloud]" && /^enabled=true$/ { found = 1 } END { exit !found }' "$settings" 2> /dev/null; then
  ui_fail 'cloud/enabled was written as on though the sign-in did not finish'
fi
echo "ok   cloud/enabled not on after a sign-in that did not finish"
ui_finish 'UI Start page: the MitCad Cloud card off with fresh preferences, nothing sent, and Turn On starting the sign-in'

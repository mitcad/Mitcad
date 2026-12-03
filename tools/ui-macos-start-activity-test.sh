#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartActivity.cpp app/cloud/CloudActivity.cpp
# check-all sources: app/cloud/CloudController.cpp core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's MitCad Cloud card's Activity (mitcad#2347) on macOS: the
# shared steps tools/ui-scripts/start-activity.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario activity), with fresh preferences (MitCad Cloud off) and curl
# as the browser of the sign-in and of the one-time web links: no Activity
# while off; Turn on MitCad Cloud and the card shows Ada's five newest
# entries, three unread, with the count; the count goes to 0; a click on the
# newest opens the publication's page; Show All; Sign Out removes the
# Activity. The Linux test (tools/ui-start-activity-test.sh) also checks the
# stand-in's read marks and web links.
#
# Usage: tools/ui-macos-start-activity-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-start-activity-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work"
"$cli" cloud test-server --address-file "$work/address" --scenario activity > "$work/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null' EXIT
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_START_PAGE=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_TEST_LOG_URLS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/start-activity.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app start-activity --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Cloud activity: 5 entries, 3 unread$' 'the five newest entries, three unread'
ui_expect_log '^Start page activity: 3 unread: \*vote Cable clip \| vote Hex key holder \| \*comment Cable clip \| \*remix Cable clip \| reply Sketch snaps to the wrong point$' 'the card entries, the unread ones marked'
ui_expect_log '^Cloud activity: marked read 3, 0 unread$' 'the entries shown marked read'
ui_expect_log '^Start page activity: open /m/a1$' 'a click opens the publication page'
ui_expect_log '^Cloud activity: marked read all, 0 unread$' 'Show All marks the feed read'
ui_expect_log '^Start page activity: hidden$' 'no Activity once MitCad Cloud is off'
ui_expect_log '^TestDriver: done' 'the shared Activity steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Activity step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start page MitCad Cloud Activity'

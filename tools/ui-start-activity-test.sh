#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartActivity.cpp app/cloud/CloudActivity.cpp
# check-all sources: app/cloud/CloudController.cpp core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's MitCad Cloud card's Activity (mitcad#2347) on Xvfb
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server --scenario activity), with fresh preferences (MitCad Cloud
# off), the keychain off and curl as the browser of the sign-in and of the
# one-time web links: the shared steps tools/ui-scripts/start-activity.mitcad-ui
# (also run on Windows and macOS): no Activity while off and nothing asked;
# Turn on MitCad Cloud signs in and the card shows Ada's five newest
# entries, three unread, with the count; shown a moment, the count goes to
# 0; a click on the newest opens the publication's page signed in; Show All
# opens the activity page signed in; Sign Out removes the Activity. The
# stand-in then holds every entry read and the web links made for /m/a1 and
# /activity.
# Kept in the tests' cleanup, with its script: no other test tells what the
# card's Activity shows and opens.
# Usage: tools/ui-start-activity-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-activity.XXXXXX") || exit 2
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" cloud test-server --address-file "$WORK/address" --scenario activity > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_LOG_URLS=1
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
# Room for the whole card under Resources.
export UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1200}

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/start-activity.mitcad-ui \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of start-activity.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of start-activity.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Cloud activity: 5 entries, 3 unread' 'the five newest entries, three unread'
ui_expect_log 'Start page activity: 3 unread: *vote Cable clip | vote Hex key holder | *comment Cable clip | *remix Cable clip | reply Sketch snaps to the wrong point' 'the card'"'"'s entries, the unread ones marked'
ui_expect_log 'Cloud activity: marked read 3, 0 unread' 'the entries shown marked read'
ui_expect_log 'Start page activity: open /m/a1' 'a click opens the publication'"'"'s page'
ui_expect_log 'Cloud activity: marked read all, 0 unread' 'Show All marks the feed read'
ui_expect_log 'Start page activity: hidden' 'no Activity once MitCad Cloud is off'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -qE 'refresh_token|access_token|Bearer |#code=' "$UI_LOG"; then
  ui_fail 'a token or a link'"'"'s code is in the log'
fi
echo "ok   no token in the log"

curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/activity" > "$WORK/activity.json" ||
  ui_fail "the stand-in's control activity"
python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(0 if s["unread"] == 0 and len(s["entries"]) == 6 else 1)' \
  "$WORK/activity.json" || { cat "$WORK/activity.json"; echo; ui_fail "every entry read on the stand-in"; }
echo "ok   every entry read on the stand-in"
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/identity" > "$WORK/identity.json" ||
  ui_fail "the stand-in's control identity"
python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); n=s["web_links_next"]; sys.exit(0 if "/m/a1" in n and "/activity" in n and set(s["web_links_by"]) == {"Ada Example"} else 1)' \
  "$WORK/identity.json" || { cat "$WORK/identity.json"; echo; ui_fail "the web links for /m/a1 and /activity"; }
echo "ok   the web links for /m/a1 and /activity, Ada's"
ui_finish 'UI Start page: the MitCad Cloud card'"'"'s Activity, its unread count, read marks, a click and Show All'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's Community row (mitcad#2335) on Xvfb against the stand-in
# for the service that mitcad-cli serves (cloud test-server --scenario
# community), with fresh preferences (MitCad Cloud off), the keychain off
# and curl as the browser of the sign-in: the shared steps
# tools/ui-scripts/start-community.mitcad-ui (also run on Windows and
# macOS): no row while off and nothing asked; Turn on MitCad Cloud signs in
# and the row appears; the categories and the cards with their thumbnails;
# a chip, a card's tag (taken away by its chip again, mitcad#2386) and the
# search box narrow them; a card's details, whose tag narrows the gallery
# too, with Copy to My
# Projects and View on the Web; the copy opens as a new project, which the
# Projects list shows; Sign Out removes the row. The stand-in then holds
# Ada's copy of the publication with its files.
# Usage: tools/ui-start-community-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-start-community.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" cloud test-server --address-file "$WORK/address" --scenario community > "$WORK/server.log" 2>&1 &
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
export MITCAD_THUMBNAIL_DIR=$WORK/thumbnails
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/start-community.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of start-community.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of start-community.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Start page community row: shown' 'the row once MitCad Cloud is on'
ui_expect_log 'Start page community cards: 5 of 5 ' 'the five publications as cards'
ui_expect_log 'Start page community cards: 2 of 2 ' 'the chip Tools narrows them'
ui_expect_log 'Cloud community: search all tagged printable' "a card's tag narrows them"
ui_expect_log 'Start page community cards: 2 of 2 (p5 Single-board computer case | p1 Planetary gear set)' 'the two tagged printable'
ui_expect_log 'Start page community tag removed: printable' "the tag's chip takes it away"
ui_expect_log 'Start page community cards: 1 of 1 (p1 Planetary gear set)' 'the search box narrows them'
ui_expect_log 'Cloud community: search "gear" tagged gears' 'a tag of the details narrows them'
ui_expect_log 'Start page community details: p1 Planetary gear set; license CC BY 4.0; copy' 'the details with Copy'
ui_expect_log 'Cloud community: copied p1 into Planetary gears' 'Copy to My Projects'
ui_expect_log 'Start page community row: hidden' 'no row once MitCad Cloud is off'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG"; then
  ui_fail 'a token is in the log'
fi
echo "ok   no token in the log"
# The pictures kept on this computer, by the Start page's preview rules.
[ -n "$(ls -A "$WORK/thumbnails/community" 2> /dev/null)" ] || ui_fail "no picture kept in $WORK/thumbnails/community"
echo "ok   the thumbnails kept on this computer"

curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$WORK/fake.json" ||
  ui_fail "the stand-in's control community"
python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); f=s["forks"]; sys.exit(0 if len(f) == 1 and f[0]["account"] == "Ada Example" and f[0]["project"] == "Ada Example/Planetary gears" and f[0]["files"] == 2 else 1)' \
  "$WORK/fake.json" || { cat "$WORK/fake.json"; echo; ui_fail "Ada's copy of the publication"; }
echo "ok   Ada's copy of the publication with its files"
ui_finish 'UI Start page: the Community row while MitCad Cloud is on, its gallery, tags, search, details and Copy to My Projects'

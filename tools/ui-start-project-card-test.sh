#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartProjectCard.cpp app/cloud/CloudSpaces.cpp app/cloud/SpaceData.cpp
# check-all sources: app/web/WebPage.cpp core/cloud core/gltf core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's project card (mitcad#2363, mitcad#2387) on Xvfb against
# the stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario groups), with fresh preferences (MitCad Cloud off), the
# keychain off and curl as the browser of the sign-in: the shared steps
# tools/ui-scripts/start-project-card.mitcad-ui (also run on Windows and
# macOS): Turn on MitCad Cloud; Terrace's card shows a draft; its tags'
# pencil edits the tags in place; its description's pencil edits the
# description in place; Publish… starts with that description and Publish
# makes a publication; the card then says Published. The stand-in then
# holds Terrace's tags and description and its publication, which carries
# the project's tags and description.
# Usage: tools/ui-start-project-card-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-start-project-card.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

export MITCAD_PROJECTS_DIR=$WORK/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

"$CLI" cloud test-server --address-file "$WORK/address" --scenario groups > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_LOG_URLS=1
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
# Room for the card with Publish…'s fields.
export UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1200}

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/start-project-card.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of start-project-card.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of start-project-card.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Start page project card: Terrace; tags none; draft' 'the card shows a draft'
ui_expect_log 'Start page project card tags: garden | deck' 'the pencil edits the tags'
ui_expect_log 'Start page project card description: A deck for the garden.' 'the pencil edits the description'
ui_expect_log 'Start page publish description: A deck for the garden.' 'Publish... starts with the description'
ui_expect_log 'Start page publish: made p1' 'Publish makes a publication'
ui_expect_log 'Start page project card: Terrace; tags garden | deck; published' 'the card then says Published'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG"; then
  ui_fail 'a token is in the log'
fi
echo "ok   no token in the log"

curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$WORK/community.json" ||
  ui_fail "the stand-in's control community"
python3 -I -c 'import json,sys; p=json.load(open(sys.argv[1]))["publications"]; sys.exit(0 if len(p) == 1 and p[0]["short_id"] == "p1" and p[0]["tags"] == ["garden", "deck"] and p[0]["description"] == "A deck for the garden." else 1)' \
  "$WORK/community.json" || { cat "$WORK/community.json"; echo; ui_fail "the stand-in's publication"; }
echo "ok   the stand-in holds the publication with the project's tags and description"
ui_finish 'UI Start page: the project card, its tags and description edited in place, Publish... and Published'

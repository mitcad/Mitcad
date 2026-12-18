#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartGroups.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# check-all sources: app/projects/ProjectPicker.cpp app/files/MainWindowProjects.cpp app/files/MainWindowLocks.cpp
# The Start page's Community found and opened without copying (mitcad#2978)
# on Xvfb against the stand-in for the service that mitcad-cli serves
# (cloud test-server --scenario community), with fresh preferences (MitCad
# Cloud off), the keychain off and curl as the browser of the sign-in: the
# shared steps tools/ui-scripts/start-community-open.mitcad-ui (also run on
# Windows and macOS): Open Project… without Browse Community… while off;
# Turn on MitCad Cloud; the card's Browse Community chooses the row; a
# publication's Open fetches it into the cache of Community parts and opens
# it read-only, an edit refused with Copy to My Projects offered; opened
# again from the cache; Open Project… lists Browse Community… while on and
# not once signed out. Then the cache holds the part, and the service has
# the projects it had before and no fork (mitcad#2983).
# Usage: tools/ui-start-community-open-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-start-community-open.XXXXXX")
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
# The service's projects, every account's, as its state lists them.
service_projects() {
  curl -s -X POST "$SERVICE/fake/state" | python3 -I -c 'import json, sys; print("\n".join(sorted(json.load(sys.stdin)["projects"])))'
}
projects=$(service_projects)
[ -n "$projects" ] || ui_fail "the stand-in service lists no projects"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_THUMBNAIL_DIR=$WORK/thumbnails
export MITCAD_COMMUNITY_PARTS_DIR=$WORK/parts
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/start-community-open.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of start-community-open.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of start-community-open.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Start page community: browse from the cloud card' "the card's Browse Community"
ui_expect_log 'Start page community details: p4 Hex key holder; license MIT; copy' 'the details with Copy and Open'
ui_expect_log 'Cloud community: part p4 fetched' 'Open fetches the publication into the cache'
ui_expect_log 'Community publication opened read-only: Hex key holder' 'its design read-only'
ui_expect_log 'Community publication tab: Hex key holder (Community, read-only)' 'its tab says so'
ui_expect_log 'Community publication: edit refused (read-only)' 'an edit refused'
ui_expect_log 'Message band action Copy to My Projects at ' 'Copy to My Projects offered'
ui_expect_log 'Cloud community: part p4 from the cache' 'opened again from the cache'
ui_expect_log 'Project picker Open a Project: browse community' "Open Project…'s Browse Community…"
ui_expect_log 'Start page community: browse from Open Project' 'the Community shown from Open Project'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -qE 'Cloud community: (copying|copied)' "$UI_LOG"; then
  ui_fail 'Open made a copy in the projects'
fi
echo "ok   nothing copied into the projects"
[ "$(service_projects)" = "$projects" ] || ui_fail "Open changed the projects in MitCad Cloud: $(service_projects)"
echo "ok   no project added to the account"
forks=$(curl -s -X POST "$SERVICE/fake/community" | python3 -I -c 'import json, sys; c = json.load(sys.stdin); print(len(c["forks"]), c["opens"])')
[ "$forks" = "0 1" ] || ui_fail "forks and opens: $forks, expected 0 1"
echo "ok   opened once from the service, without a fork"
if grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG"; then
  ui_fail 'a token is in the log'
fi
echo "ok   no token in the log"

# The publication in the cache of Community parts, with its record.
record=$(find "$WORK/parts" -name community-part.json -print -quit)
[ -n "$record" ] || ui_fail "no part kept in $WORK/parts"
[ -f "$(dirname "$record")/hex-key-holder.mitcad" ] || ui_fail "the design is not in $(dirname "$record")"
echo "ok   the publication kept in the cache"
# Not among the recent designs: the cache is not the user's.
if grep -qE 'Start page recent designs \(all\): .*hex-key-holder' "$UI_LOG"; then
  ui_fail 'the cached design joined the recent designs'
fi
echo "ok   the cached design is no recent design"
ui_finish 'UI Start page: Browse Community, Open read-only from the cache, an edit refused, Browse Community in Open Project'

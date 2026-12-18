#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartGroups.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# check-all sources: app/projects/ProjectPicker.cpp app/files/MainWindowProjects.cpp app/files/MainWindowLocks.cpp
# The Start page's Community found and opened without copying (mitcad#2978)
# on macOS: the shared steps tools/ui-scripts/start-community-open.mitcad-ui
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server --scenario community), with fresh preferences (MitCad Cloud
# off) and curl as the browser of the sign-in: Open Project… without Browse
# Community… while off; Turn on MitCad Cloud; the card's Browse Community;
# a publication's Open read-only from the cache of Community parts, an edit
# refused with Copy to My Projects offered; opened again from the cache;
# Open Project… lists Browse Community… while on and not once signed out;
# Open leaves the service's projects as they were and makes no fork
# (mitcad#2983).
# The Linux test (tools/ui-start-community-open-test.sh) also checks the
# part kept in the cache.
#
# Usage: tools/ui-macos-start-community-open-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-start-community-open-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work"
"$cli" cloud test-server --address-file "$work/address" --scenario community > "$work/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null' EXIT
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
# The service's projects, every account's, as its state lists them.
service_projects() {
  curl -s -X POST "$(cat "$work/address")/fake/state" |
    python3 -I -c 'import json, sys; print("\n".join(sorted(json.load(sys.stdin)["projects"])))'
}
projects=$(service_projects)
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_START_PAGE=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_TEST_LOG_URLS=1 \
  MITCAD_THUMBNAIL_DIR=$work/thumbnails MITCAD_COMMUNITY_PARTS_DIR=$work/parts \
  MITCAD_TEST_INPUT=$here/ui-scripts/start-community-open.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app start-community-open --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Start page community: browse from the cloud card$' "the card's Browse Community"
ui_expect_log '^Start page community details: p4 Hex key holder; license MIT; copy$' 'the details with Copy and Open'
ui_expect_log '^Cloud community: part p4 fetched$' 'Open fetches the publication into the cache'
ui_expect_log '^Community publication opened read-only: Hex key holder$' 'its design read-only'
ui_expect_log '^Community publication tab: Hex key holder \(Community, read-only\)$' 'its tab says so'
ui_expect_log '^Community publication: edit refused \(read-only\)$' 'an edit refused'
ui_expect_log '^Message band action Copy to My Projects at ' 'Copy to My Projects offered'
ui_expect_log '^Cloud community: part p4 from the cache$' 'opened again from the cache'
ui_expect_log '^Project picker Open a Project: browse community$' "Open Project's Browse Community"
ui_expect_log '^Start page community: browse from Open Project$' 'the Community shown from Open Project'
ui_expect_log '^TestDriver: done' 'the shared Community Open steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Community Open step'
if [ -n "$projects" ] && [ "$(service_projects)" = "$projects" ]; then
  ui_pass 'no project added to the account'
else
  ui_fail "Open changed the projects in MitCad Cloud: $(service_projects)"
fi
forks=$(curl -s -X POST "$(cat "$work/address")/fake/community" |
  python3 -I -c 'import json, sys; c = json.load(sys.stdin); print(len(c["forks"]), c["opens"])')
if [ "$forks" = '0 1' ]; then
  ui_pass 'opened once from the service, without a fork'
else
  ui_fail "forks and opens: $forks, expected 0 1"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start page Community Open'

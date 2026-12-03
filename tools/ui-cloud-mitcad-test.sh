#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files core/cloud core/vcs/src/projects core/ffi/src/cloud.rs tools/cli
# MitCad Cloud projects in the app (mitcad#1957) against the stand-in for
# the service that mitcad-cli serves (cloud test-server), on Xvfb:
#   1. The shared steps tools/ui-scripts/cloud-mitcad.mitcad-ui (also run on
#      Windows and macOS): sign in through the loopback address, Open from
#      MitCad Cloud (a Restricted file hidden), Save uploads
#      a version with the project's picture .mitcad/preview.png
#      (mitcad#2357, checked in the stand-in), someone else's edit lock in the band (read-only, Ask to
#      Edit, Start Editing), Rights….
#   2. The shared steps tools/ui-scripts/cloud-mitcad-troubles.mitcad-ui
#      against the stand-in's troubles: an offline save waits; someone saved
#      first meanwhile: the whole-file choice (Keep Mine) and the upload on
#      the newer version; a full storage keeps the save on this computer,
#      says so in the band, and Retry Now uploads it once there is space;
#      Sign Out.
#
# UI_CLOUD_SHOTS=<folder> keeps every step's screenshot there (the
# journey reviewer's pictures; tools/ui-cloud-mitcad-look.sh takes them in
# light and dark); UI_CLOUD_WIDTH=<pixels> sizes the window first.
# Usage: tools/ui-cloud-mitcad-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-cloud-mitcad.XXXXXX")
SHOTS=${UI_CLOUD_SHOTS:-$WORK/shots}
mkdir -p "$SHOTS"
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# start_server [scenario]: a fresh stand-in, its address in SERVICE.
start_server() {
  stop_server
  rm -f "$WORK/address"
  "$CLI" cloud test-server --address-file "$WORK/address" ${1:+--scenario "$1"} > "$WORK/server.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$WORK/address" ] && break
    sleep 0.1
  done
  [ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
  SERVICE=$(cat "$WORK/address")
  export MITCAD_CLOUD_SERVICE=$SERVICE
  echo "ok   the stand-in service at $SERVICE"
}

# versions path: how many versions the stand-in has of a file.
versions() {
  curl -s -X POST "$SERVICE/fake/state" |
    python3 -I -c 'import json,sys; s=json.load(sys.stdin); print(next(f["versions"] for f in s["files"] if f["name"]==sys.argv[1]))' "$1"
}

expect_versions() {
  local actual
  actual=$(versions "$1")
  [ "$actual" = "$2" ] || ui_fail "$3: $1 has $actual versions in the stand-in, expected $2"
  echo "ok   $3"
}

sized() {
  [ -n "${UI_CLOUD_WIDTH:-}" ] && xdotool windowsize "$UI_WINDOW" "$UI_CLOUD_WIDTH" 900 2> /dev/null
  ui_sync
}

# MitCad Cloud on for the run (off by default, mitcad#2322).
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$SHOTS

echo "--- 1. The shared steps"
start_server journeys
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-mitcad.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
sized
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the shared MitCad Cloud steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the shared MitCad Cloud steps failed'; }
UI_RUNNER=""
ui_expect_log 'Cloud: signed in as Ada Example' 'signed in through the loopback address'
ui_expect_log 'Cloud: opened Gearbox, 3 files fetched, 0 without access' 'opened, the Restricted file hidden'
ui_expect_log 'Cloud: preview written: .mitcad/preview.png (1200 x 900, ' 'the save wrote the project picture'
ui_expect_log 'Cloud: upload: 2 sent, 0 held, done' 'the save uploaded with its picture'
ui_expect_log 'Cloud band: Ben Example finished editing. [Start Editing]' 'the lock freed, told live'
ui_expect_log 'TestDriver: done' 'the shared MitCad Cloud steps'
expect_versions ".mitcad/preview.png" 1 "the save uploaded .mitcad/preview.png (mitcad#2357)"
grep -q 'Cloud: keychain off (test)' "$UI_LOG" || ui_fail 'the sign-in went to a keychain in a test'
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
echo "ok   no token in the log"

echo "--- 2. Offline, someone saved first, storage full"
start_server troubles
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-mitcad-troubles.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
sized
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the MitCad Cloud troubles timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the MitCad Cloud troubles failed'; }
UI_RUNNER=""
ui_expect_log 'Cloud: upload: 0 sent, 0 held, network' 'an offline save waits'
ui_expect_log 'Cloud choice: keep_mine' 'the lost race: Keep Mine'
ui_expect_log "Cloud band: Could not upload: Example Machines's storage is full." 'the storage full in the band'
ui_expect_log 'TestDriver: done' 'the MitCad Cloud troubles'
DESIGN=$(grep -o 'Cloud: design [a-z-]*\.mitcad' "$UI_LOG" | tail -1 | sed 's/Cloud: design //')
[ -n "$DESIGN" ] || ui_fail "no design opened"
# Ben's, then Ada's first, Ben's of the scenario, Ada's kept one, Ada's
# after the storage had room again.
expect_versions "$DESIGN" 5 "every save is a version, Ben's in history"
WORKING=$(dirname "$(find "$UI_DATA" -path "*/.mitcad/local/cloud.json" | head -1)")
WORKING=$(dirname "$(dirname "$WORKING")")
[ -f "$WORKING/$DESIGN" ] || ui_fail "no working copy with $DESIGN under the data folder"
[ -e "$WORKING/motor-mount.mitcad" ] && ui_fail "the Restricted file was fetched"
echo "ok   the working copy in the data folder, without the Restricted file"
ui_finish "UI MitCad Cloud projects"

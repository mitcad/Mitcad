#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files core/cloud core/ffi/src/cloud.rs tools/cli
# MitCad Cloud projects in the app (mitcad#1957) on macOS: the shared steps
# tools/ui-scripts/cloud-mitcad.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario journeys):
# sign in through the loopback address, Open from MitCad Cloud, Save
# uploads a version, someone else's edit lock in the band, Ask to Edit,
# Start Editing, Rights…. The Linux test (tools/ui-cloud-mitcad-test.sh)
# adds offline saves, a lost race and a full storage with real input.
#
# Usage: tools/ui-macos-cloud-mitcad-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-cloud-mitcad-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work/shots"
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; ui_cleanup' EXIT
# run <scenario> <script>: a fresh stand-in, the app driven by the script.
run() {
  [ -n "$server" ] && kill "$server" 2> /dev/null
  rm -f "$work/address"
  "$cli" cloud test-server --address-file "$work/address" --scenario "$1" > "$work/server-$1.log" 2>&1 &
  server=$!
  for _ in $(seq 1 100); do
    [ -s "$work/address" ] && break
    sleep 0.1
  done
  [ -s "$work/address" ] || { cat "$work/server-$1.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
  MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 \
    MITCAD_TEST_CLOUD_WORKING_COPIES="$work/working-copies-$1" \
    MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_CLOUD_SHOTS=$work/shots \
    MITCAD_TEST_INPUT=$here/ui-scripts/$2 \
    ui_run_app "cloud-$1" --ui=qt --no-recovery --no-mcp --no-native-dialogs
}
run journeys cloud-mitcad.mitcad-ui
ui_expect_log '^Cloud: signed in as Ada Example$' 'signed in through the loopback address'
ui_expect_log '^Cloud: opened Gearbox, 3 files fetched, 0 without access$' 'opened, the Restricted file hidden'
ui_expect_log '^Cloud: preview written: [.]mitcad/preview[.]png \(1200 x 900, ' 'the save wrote the project picture'
ui_expect_log '^Cloud: upload: 2 sent, 0 held, done$' 'the save uploaded with its picture'
ui_expect_log '^Cloud band: Ben Example finished editing[.] \[Start Editing\]$' 'the lock freed, told live'
ui_expect_log '^TestDriver: done' 'the shared MitCad Cloud steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed MitCad Cloud step'
run troubles cloud-mitcad-troubles.mitcad-ui
ui_expect_log '^Cloud: upload: 0 sent, 0 held, network$' 'an offline save waits'
ui_expect_log '^Cloud choice: keep_mine$' 'the lost race: Keep Mine'
ui_expect_log "^Cloud band: Could not upload: Example Machines's storage is full[.]" 'the storage full in the band'
ui_expect_log '^TestDriver: done' 'the MitCad Cloud troubles'
ui_expect_no_log 'TestDriver: FAIL' 'no failed MitCad Cloud trouble step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt MitCad Cloud projects'

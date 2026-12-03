#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartProjectCard.cpp app/cloud/CloudSpaces.cpp app/cloud/SpaceData.cpp
# check-all sources: app/web/WebPage.cpp core/cloud core/gltf core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's project card (mitcad#2363, mitcad#2387) on macOS: the
# shared steps tools/ui-scripts/start-project-card.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario groups), with fresh preferences (MitCad Cloud off) and curl as
# the browser of the sign-in: Turn on MitCad Cloud; Terrace's card shows a
# draft; its tags' pencil edits the tags in place; its description's pencil
# edits the description in place; Publish… starts with that description
# and Publish makes a publication; the card then says Published. The Linux
# test (tools/ui-start-project-card-test.sh) also checks the stand-in's
# publication.
#
# Usage: tools/ui-macos-start-project-card-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-start-project-card-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work"
"$cli" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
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
  MITCAD_TEST_INPUT=$here/ui-scripts/start-project-card.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app start-project-card --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Start page project card: Terrace; tags none; draft$' 'the card shows a draft'
ui_expect_log '^Start page project card tags: garden \| deck$' 'the pencil edits the tags'
ui_expect_log '^Start page project card description: A deck for the garden\.$' 'the pencil edits the description'
ui_expect_log '^Start page publish description: A deck for the garden\.$' 'Publish… starts with the description'
ui_expect_log '^Start page publish: made p1$' 'Publish makes a publication'
ui_expect_log '^Start page project card: Terrace; tags garden \| deck; published$' 'the card then says Published'
ui_expect_log '^TestDriver: done' 'the shared project card steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed project card step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start page project card'

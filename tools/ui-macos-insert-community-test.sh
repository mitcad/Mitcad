#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# Insert from Community (mitcad#2360) on macOS: the shared steps
# tools/ui-scripts/insert-community.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario community),
# with fresh preferences (MitCad Cloud off) and curl as the browser of the
# sign-in: no Community source while off; Turn on MitCad Cloud; Insert from
# Community in its own window with the published projects only, Show
# drafts, the search; Insert inserts the part linked with its license and
# attribution in its properties, as one undo step; again from the cache;
# Sign Out takes the Community source away. The Linux test (tools/ui-insert-community-test.sh) also checks the
# part's record in the cache and the stand-in's fork.
#
# Usage: tools/ui-macos-insert-community-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-insert-community-test.sh <app> <cli> <output>' >&2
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
unset MITCAD_TEST_CLOUD_ENABLED MITCAD_START_PAGE
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" \
  MITCAD_THUMBNAIL_DIR=$work/thumbnails MITCAD_COMMUNITY_PARTS_DIR=$work/parts \
  MITCAD_TEST_INPUT=$here/ui-scripts/insert-community.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app insert-community --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Insert from Community button: Insert \(off\)$' 'its own window, Insert off until a card is chosen'
ui_expect_log '^Insert from Community cards: 5 of 5 ' 'the five published projects as cards'
ui_expect_log '^Insert from Community cards: 7 of 7 \(.*Desk organizer \(draft\)' 'Show drafts lists the draft, marked'
ui_expect_log '^Insert from Community details: p4 Hex key holder; license MIT; insert$' 'the details with Insert'
ui_expect_log '^Inserted component hex-key-holder \(linked\) from the Community p4, license MIT$' 'the part inserted linked'
ui_expect_log '^Insert from Community properties of hex-key-holder: Title, Author, License, Attribution,' 'its license and attribution kept'
ui_expect_log '^Undo: Insert Hex key holder from the Community$' 'one undo step'
ui_expect_log '^Cloud community: part p4 from the cache$' 'inserted again from the cache'
ui_expect_log '^TestDriver: done' 'the shared Insert from Community steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Insert from Community step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Insert from Community'

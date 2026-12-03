#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's Community row (mitcad#2335) on macOS: the shared steps
# tools/ui-scripts/start-community.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario community),
# with fresh preferences (MitCad Cloud off) and curl as the browser of the
# sign-in: no row while off; Turn on MitCad Cloud and the row appears; the
# cards, a chip, a card's tag and its chip (mitcad#2386) and the search box;
# a card's details and a tag of them; Copy to My Projects
# opens the new project, which the Projects list shows; Sign Out removes
# the row. The Linux test (tools/ui-start-community-test.sh) also checks
# the thumbnails kept and the stand-in's copy.
#
# Usage: tools/ui-macos-start-community-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-start-community-test.sh <app> <cli> <output>' >&2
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
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_START_PAGE=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_TEST_LOG_URLS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/start-community.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app start-community --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Start page community row: shown$' 'the row once MitCad Cloud is on'
ui_expect_log '^Start page community cards: 5 of 5 ' 'the five publications as cards'
ui_expect_log '^Start page community cards: 2 of 2 ' 'the chip Tools narrows them'
ui_expect_log '^Cloud community: search all tagged printable$' "a card's tag narrows them"
ui_expect_log '^Start page community cards: 2 of 2 \(p5 Single-board computer case \| p1 Planetary gear set\)$' 'the two tagged printable'
ui_expect_log '^Start page community tag removed: printable$' "the tag's chip takes it away"
ui_expect_log '^Start page community cards: 1 of 1 \(p1 Planetary gear set\)$' 'the search box narrows them'
ui_expect_log '^Cloud community: search "gear" tagged gears$' 'a tag of the details narrows them'
ui_expect_log '^Start page community details: p1 Planetary gear set; license CC BY 4\.0; copy$' 'the details with Copy'
ui_expect_log '^Cloud community: copied p1 into Planetary gears$' 'Copy to My Projects'
ui_expect_log '^Start page community row: hidden$' 'no row once MitCad Cloud is off'
ui_expect_log '^TestDriver: done' 'the shared Community steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Community step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start page Community row'

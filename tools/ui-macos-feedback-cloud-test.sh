#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# Feedback through MitCad Cloud (mitcad#1961) on macOS: the shared steps
# tools/ui-scripts/feedback-cloud.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario feedback):
# without an account first (mitcad-cloud#36: the key registered, the
# report filed, My Reports with the reply, Open in MitCad Cloud), then
# signed in, Send Feedback goes to MitCad Cloud, a similar report with Me
# Too, the preview with Who Sees It, Send uploads the screenshot and the
# design's zip privately, My Reports with the team's reply, answered from
# there, and a file added to it (mitcad#7096). The Linux test
# (tools/ui-feedback-cloud-test.sh) adds an internal error's report with
# its duplicate key, the path without an account, an organisation's
# private policy and a report that waits offline.
#
# Usage: tools/ui-macos-feedback-cloud-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-feedback-cloud-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=360
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work/shots"
"$cli" cloud test-server --address-file "$work/address" --scenario feedback > "$work/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null; ui_cleanup' EXIT
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_FEEDBACK_SHOTS=$work/shots \
  MITCAD_FEEDBACK_DESIGN=$here/cli/tests/v1_boss.mitcad \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-cloud.mitcad-ui \
  ui_run_app feedback-cloud --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Cloud identity: registered, installation$' 'sent without an account: the key registered'
ui_expect_log '^My reports row: Bug: Sketch snaps to the wrong point; Needs info; Public; 1 replies$' 'My Reports without an account'
ui_expect_log '^Cloud web link: opened$' 'Open in MitCad Cloud'
ui_expect_log '^Cloud: signed in as Ada Example$' 'signed in'
ui_expect_log '^Feedback Me Too taken: Fillet fails on a shelled body$' 'Me Too on the similar report'
ui_expect_log '^Report to MitCad Cloud as Ada Example: text public, diagnostics public, screenshot private, logs private, design private, files private$' 'Who Sees It preselected'
ui_expect_log '^Cloud report sent: issue 3, public, 2 attachments, new issue; 1 occurrences$' 'sent as a new issue'
ui_expect_log '^My reports: opened in MitCad Cloud$' 'signed in, Help › My Reports opens the web'
ui_expect_log '^My reports row: Bug: Fillet preview flickers; Needs info; Public; 1 replies$' 'My Reports with the status'
ui_expect_log '^My reports answer sent: Bug: Fillet preview flickers$' 'the answer to the team sent'
ui_expect_log '^My reports files sent$' 'a file added to the sent report'
ui_expect_log '^TestDriver: done' 'the shared feedback steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed feedback step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt feedback through MitCad Cloud'

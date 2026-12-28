#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud/CloudController.cpp app/files/RemoteTask.cpp core/cloud tools/cli
# Report Sent's buttons after a report from Send Feedback (mitcad#7095) on
# macOS, as tools/ui-feedback-sent-buttons-test.sh on Linux: the shared
# steps tools/ui-scripts/feedback-sent-buttons.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server), which
# holds the feedback policy's answer while Preview is pressed twice; the form
# says meanwhile that it waits for MitCad Cloud (mitcad#7148).
#
# Usage: tools/ui-macos-feedback-sent-buttons-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-feedback-sent-buttons-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work"
"$cli" cloud test-server --address-file "$work/address" > "$work/server.log" 2>&1 &
server=$!
holder=""
trap 'kill "$server" $holder 2> /dev/null' EXIT
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
service=$(cat "$work/address")

# fake control json: one of the stand-in's /fake/ controls.
fake() {
  curl -s -f -X POST -H 'Content-Type: application/json' -d "$2" "$service/fake/$1"
}

# Beside the app: the policy held from the first picture to the second.
hold_policy() {
  until [ -s "$work/signed-out-sent.png" ]; do sleep 0.2; done
  fake hold-answers '{"of": "/feedback/policy"}' > /dev/null
  until [ -s "$work/pressed-twice.png" ]; do sleep 0.2; done
  fake hold-answers '{}' > /dev/null && echo released > "$work/released"
}
hold_policy &
holder=$!

MITCAD_CLOUD_SERVICE=$service MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_TEST_LOG_URLS=1 MITCAD_TEST_WORK=$work \
  MITCAD_FEEDBACK_DESIGN=$here/cli/tests/v1_boss.mitcad \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-sent-buttons.mitcad-ui \
  ui_run_app feedback-sent-buttons --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'MitCad went on after each way out of Report Sent'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ -s "$work/released" ] || { echo 'FAIL: Preview was not pressed twice while the policy was held' >&2; exit 1; }
fake feedback '{}' > "$work/feedback.json"
python3 -I -c '
import json, sys
reports = json.load(open(sys.argv[1]))["reports"]
titles = ["Bug: Sent without an account", "Bug: Pressed twice", "Bug: Opened after", "Bug: Closed with Escape"]
sys.exit(0 if [r["title"] for r in reports] == titles and all(r["submits"] == 1 for r in reports) else 1)
' "$work/feedback.json" || { cat "$work/feedback.json"; echo 'FAIL: the service has not the four reports, each once' >&2; exit 1; }
echo 'ok   the service has the four reports, each submitted once'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Report Sent's buttons after Send Feedback"

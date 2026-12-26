#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/files/RemoteTask.cpp
# check-all sources: app/files/RemoteTask.hpp app/report/ReportCloud.cpp app/report/ReportCenter.cpp
# check-all sources: app/report/ReportCenter.hpp app/WindowManager.cpp core/cloud/src/api.rs
# check-all sources: core/cloud/src/feedback.rs core/cloud/src/fake core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/cloud-close-report.mitcad-ui tools/ui-scripts/panel-message-top.json
# Closing a window while a report is sent to MitCad Cloud (mitcad#6498).
# Against the stand-in that mitcad-cli serves (cloud test-server), which
# takes the report and keeps its answer back while /fake/hold-answers names
# it (at most 60 s): cloud-close-report.mitcad-ui closes the design whose
# report is being sent, finds it gone at once and the other window at work,
# and asks that one to send the waiting reports. Once the answer comes the
# stand-in has the report once, submitted once, with its design whole, and
# nothing waits on this computer.
# Usage: tools/ui-cloud-close-report-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-cloud-close-report.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$WORK/first.mitcad" ||
  ui_fail "the designs were not made"
cp "$WORK/first.mitcad" "$WORK/second.mitcad"
"$CLI" cloud test-server --address-file "$WORK/address" > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

# fake control json: one of the stand-in's /fake/ controls; its answer in
# $WORK/fake.json.
fake() {
  curl -s -f -X POST -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" > "$WORK/fake.json" ||
    ui_fail "the stand-in did not take $1"
}

# check python-expression description: true of the control's answer (`s`).
check() {
  python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(0 if eval(sys.argv[2]) else 1)' \
    "$WORK/fake.json" "$1" || { cat "$WORK/fake.json"; echo; ui_fail "$2"; }
  echo "ok   $2"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK

echo "--- The design closed while its report's answer is held"
fake hold-answers '{"of": "/submit"}'
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-close-report.mitcad-ui ui_start_app --ui=qt --no-mcp
held=yes
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  if [ "$held" = yes ] && [ -s "$WORK/second-asked.png" ]; then
    fake hold-answers '{}'
    held=no
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
[ "$held" = no ] || ui_fail "the other window did not ask while the answer was held"
ui_expect_log 'TestDriver: done' 'the window closed at once and the other one went on'

fake feedback '{}'
check 'len(s["reports"]) == 1 and s["reports"][0]["title"] == "Bug: Left behind"' 'the service has the report once'
check 's["reports"][0]["submitted"] and s["reports"][0]["submits"] == 1' 'it was submitted once'
check '[(a["section"], a["stored"]) for a in s["reports"][0]["attachments"]] == [("design", True)]' \
  'its design arrived whole'
OUTBOX=$UI_DATA/Mitcad/Mitcad/reports/outbox
[ -d "$OUTBOX" ] || ui_fail "there was no outbox at $OUTBOX"
[ -z "$(ls -A "$OUTBOX")" ] || ui_fail "the outbox is not empty: $(ls -A "$OUTBOX")"
echo "ok   nothing waits on this computer"
ui_finish "UI closing a window while its report is sent"

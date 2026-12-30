#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud/CloudController.cpp app/files/RemoteTask.cpp
# check-all sources: core/cloud/src/feedback.rs core/cloud/src/fake core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/feedback-sent-buttons.mitcad-ui tools/cli/tests/v1_boss.mitcad
# Report Sent's buttons after a report from Send Feedback (mitcad#7095: MitCad
# ended on Close, as Preview… had been pressed twice while it waited for
# MitCad Cloud's policy). Against the stand-in that mitcad-cli serves (cloud
# test-server), which holds the policy's answer while /fake/hold-answers
# names it: feedback-sent-buttons.mitcad-ui sends four reports and closes
# Report Sent with Open in MitCad Cloud, Close, Open Report and Escape, and
# cancels one form while its preview waits. The form says that it waits for
# MitCad Cloud while the answer is held (mitcad#7148). The stand-in then has
# the four reports, each submitted once.
# Usage: tools/ui-feedback-sent-buttons-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-feedback-sent-buttons.XXXXXX") || exit 2
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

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
export MITCAD_FEEDBACK_DESIGN=$root/tools/cli/tests/v1_boss.mitcad

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/feedback-sent-buttons.mitcad-ui ui_start_app --ui=qt --no-mcp
held=not-yet
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  if [ "$held" = not-yet ] && [ -s "$WORK/signed-out-sent.png" ]; then
    fake hold-answers '{"of": "/feedback/policy"}'
    held=yes
  elif [ "$held" = yes ] && [ -s "$WORK/pressed-twice.png" ]; then
    fake hold-answers '{}'
    held=no
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
[ "$held" = no ] || ui_fail "Preview was not pressed twice while the policy was held"
ui_expect_log 'TestDriver: done' 'MitCad went on after each way out of Report Sent'
closed=$(grep -c '^Send Feedback: the form closed after Send$' "$UI_LOG")
[ "$closed" = 4 ] || ui_fail "the form's close after Send logged $closed times, not 4"
previews=$(grep -c '^Report preview: ' "$UI_LOG")
[ "$previews" = 4 ] || ui_fail "$previews previews shown, not 4"
echo "ok   one preview and one close of the form for each report"

fake feedback '{}'
check '[r["title"] for r in s["reports"]] == ["Bug: Sent without an account", "Bug: Pressed twice", "Bug: Opened after", "Bug: Closed with Escape"]' \
  'the service has the four reports, and not the cancelled one'
check 'all(r["submitted"] and r["submits"] == 1 for r in s["reports"])' 'each was submitted once'
ui_finish "UI Report Sent's buttons after Send Feedback"

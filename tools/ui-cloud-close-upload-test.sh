#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/files/RemoteTask.cpp
# check-all sources: app/files/RemoteTask.hpp app/files/VersionQueue.cpp app/WindowManager.cpp
# check-all sources: core/cloud/src/api.rs core/cloud/src/workcopy.rs core/cloud/src/fake core/ffi/src/cloud.rs
# check-all sources: tools/cli tools/ui-scripts/cloud-close-upload.mitcad-ui
# check-all sources: tools/ui-scripts/cloud-quit-upload.mitcad-ui tools/ui-scripts/cloud-close-upload-check.py
# check-all sources: tools/ui-scripts/panel-message-top.json
# Closing a MitCad Cloud design while its upload has no answer
# (mitcad#6484). Against the stand-in that mitcad-cli serves (cloud
# test-server), which stores a design's new version and keeps the answer
# back while /fake/hold-uploads is on (at most 60 s):
#   1. cloud-close-upload.mitcad-ui: the tab closes at once, the design
#      opened again waits for the upload and opens whole once the answer
#      comes. The working copy then is the service's newest versions.
#   2. cloud-quit-upload.mitcad-ui: File › Exit ends MitCad while the answer
#      is still held; the working copy is whole and the save waits for the
#      next start (what that start does with it: core/cloud's test
#      an_upload_whose_answer_never_came_asks_nothing).
# Usage: tools/ui-cloud-close-upload-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-cloud-close-upload.XXXXXX") || exit 2
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$WORK/part.mitcad" ||
  ui_fail "the second design was not made"
"$CLI" cloud test-server --address-file "$WORK/address" > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

# hold true|false: whether the stand-in keeps the uploads' answers back.
hold() {
  curl -s -f -X POST -H 'Content-Type: application/json' -d "{\"hold\": $1}" "$SERVICE/fake/hold-uploads" \
    > /dev/null || ui_fail "the stand-in did not take hold-uploads"
}

# copy_is whole|ended: the working copy on the disk against the stand-in.
copy_is() {
  local state
  state=$(find "$UI_DATA" -path '*/.mitcad/local/cloud.json' -print -quit)
  [ -n "$state" ] || ui_fail "there is no working copy"
  curl -s -f -X POST "$SERVICE/fake/state" > "$WORK/state.json" || ui_fail "the stand-in does not answer"
  python3 -I "$here/ui-scripts/cloud-close-upload-check.py" "$1" "$state" "$WORK/state.json" ||
    ui_fail "the working copy is not whole ($1)"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK

echo "--- 1. The tab closed while the upload's answer is held, the design opened again"
hold true
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-close-upload.mitcad-ui ui_start_app --ui=qt --no-mcp
held=yes
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  if [ "$held" = yes ] && [ -s "$WORK/open-waits.png" ]; then
    hold false
    held=no
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps of the closed tab timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps of the closed tab failed'; }
UI_RUNNER=""
[ "$held" = no ] || ui_fail "the design was not opened again while the answer was held"
ui_expect_log 'TestDriver: done' "the tab closed at once and the design opened again"
copy_is whole
echo "ok   the working copy is the service's newest versions"

echo "--- 2. MitCad quits while the upload's answer is held"
hold true
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-quit-upload.mitcad-ui ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'MitCad did not quit'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'MitCad did not end cleanly'; }
UI_RUNNER=""
grep -q 'TestDriver: done\|^TestDriver: FAIL' "$UI_LOG" && ui_fail 'the steps went on: MitCad did not quit'
ui_expect_log 'Remote task upload: not waited for any longer' 'the upload given up after its moment'
copy_is ended
echo "ok   the working copy is whole, the save waits for the next start"
ui_finish "UI closing a MitCad Cloud design during its upload"

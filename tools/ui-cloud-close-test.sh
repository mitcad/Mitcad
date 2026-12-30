#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/files/RemoteTask.cpp
# check-all sources: app/files/RemoteTask.hpp app/WindowManager.cpp app/framework/ProcessEnd.cpp app/main.cpp
# check-all sources: core/cloud/src/api.rs core/cloud/src/fake core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/cloud-close-held.mitcad-ui tools/ui-scripts/cloud-quit-held.mitcad-ui
# check-all sources: tools/ui-scripts/panel-message-top.json
# Closing a MitCad Cloud design while the service does not answer
# (mitcad#6469): the window that closes does not wait for the release of its
# edit lock. Against the stand-in that mitcad-cli serves (cloud
# test-server), which leaves the releases without an answer while
# /fake/hold-releases is on (at most 60 s):
#   1. cloud-close-held.mitcad-ui: the cloud design's tab closes and the
#      design beside it is worked with while the release is held; let go, it
#      arrives and the lock is free.
#   2. cloud-quit-held.mitcad-ui: File › Exit ends MitCad while the release
#      is still held (the lock is still there after MitCad has ended).
# Usage: tools/ui-cloud-close-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-cloud-close.XXXXXX") || exit 2
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$WORK/part.mitcad" ||
  ui_fail "the second design was not made"
"$CLI" cloud test-server --address-file "$WORK/address" --scenario journeys > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

# hold true|false: whether the stand-in leaves the releases unanswered.
hold() {
  curl -s -f -X POST -H 'Content-Type: application/json' -d "{\"hold\": $1}" "$SERVICE/fake/hold-releases" \
    > /dev/null || ui_fail "the stand-in did not take hold-releases"
}

# locks: who holds edit locks in the stand-in, one line each.
locks() {
  curl -s -X POST "$SERVICE/fake/state" |
    python3 -I -c 'import json, sys; print("\n".join(f["lock"] for f in json.load(sys.stdin)["files"] if f["lock"]))'
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK

echo "--- 1. The tab closed while the release is held"
hold true
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-close-held.mitcad-ui ui_start_app --ui=qt --no-mcp
held=yes
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  if [ "$held" = yes ] && [ -s "$WORK/window-answers.png" ]; then
    [ "$(locks)" = "Ada Example" ] || ui_fail "the lock went before its release was answered"
    hold false
    held=no
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps of the closed tab timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps of the closed tab failed'; }
UI_RUNNER=""
[ "$held" = no ] || ui_fail "the other design was not worked with while the release was held"
ui_expect_log 'TestDriver: done' "the design beside worked with while the release was held"
[ -z "$(locks)" ] || ui_fail "a lock is left in the stand-in: $(locks)"
echo "ok   the release arrived after its window had closed"

echo "--- 2. MitCad quits while the release is held"
hold true
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-quit-held.mitcad-ui ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'MitCad did not quit'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'MitCad did not end cleanly'; }
UI_RUNNER=""
[ "$(locks)" = "Ada Example" ] || ui_fail "MitCad waited until its release was answered"
echo "ok   MitCad ended while the release was held"
grep -q 'TestDriver: done\|^TestDriver: FAIL' "$UI_LOG" && ui_fail 'the steps went on: MitCad did not quit'
ui_expect_log 'Remote task lock_release: not waited for any longer' 'the release given up after its moment'
ui_finish "UI closing a MitCad Cloud design without an answer"

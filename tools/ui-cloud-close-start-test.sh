#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/MainWindow.cpp
# check-all sources: app/MainWindowStart.cpp app/files/MainWindowProjects.cpp app/files/RemoteTask.cpp
# check-all sources: app/WindowManager.cpp core/cloud/src/api.rs core/cloud/src/workcopy.rs core/cloud/src/fake
# check-all sources: core/ffi/src/cloud.rs tools/cli tools/ui-scripts/cloud-close-start.mitcad-ui
# check-all sources: tools/ui-scripts/panel-message-top.json
# A MitCad Cloud design that leaves a window which stays open
# (mitcad#6925): closed as the last one to the Start page, also with a save
# made at the close, or replaced by a design outside its project, it
# releases its edit lock, and its band and read-only state go with it.
# Against the stand-in that mitcad-cli serves (cloud test-server), whose
# locks are read while the window is open: cloud-close-start.mitcad-ui takes
# a picture at each such point and goes on once this script has made the
# file it waits for.
# Usage: tools/ui-cloud-close-start-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-cloud-close-start.XXXXXX") || exit 2
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$WORK/part.mitcad" ||
  ui_fail "the design outside the project was not made"
"$CLI" cloud test-server --address-file "$WORK/address" > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

# fake control json: one of the stand-in's /fake/ controls.
fake() {
  curl -s -f -X POST -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" > /dev/null ||
    ui_fail "the stand-in did not take $1"
}

# locks: the edit locks in the stand-in, a line "<holder>: <file>" each.
locks() {
  curl -s -X POST "$SERVICE/fake/state" |
    python3 -I -c 'import json, sys
print("\n".join(f["lock"] + ": " + f["name"] for f in json.load(sys.stdin)["files"] if f["lock"]))'
}

# at_picture picture: waits until the script has taken the picture.
at_picture() {
  for _ in $(seq 1 450); do
    [ -s "$WORK/$1.png" ] && return
    kill -0 "$UI_RUNNER" 2> /dev/null || { tail -40 "$UI_LOG" >&2; ui_fail "the steps ended before $1"; }
    sleep 0.2
  done
  ui_fail "the steps did not reach $1"
}

# lock_free description: no lock is left at the service, while MitCad runs.
lock_free() {
  local held=""
  for _ in $(seq 1 75); do
    held=$(locks) || ui_fail "$1: the stand-in did not tell its locks"
    [ -z "$held" ] && break
    sleep 0.2
  done
  [ -z "$held" ] || ui_fail "$1: still locked by $held"
  kill -0 "$UI_RUNNER" 2> /dev/null || ui_fail "$1: MitCad ended"
  echo "ok   $1"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK

fake hold-releases '{"hold": true}'
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-close-start.mitcad-ui ui_start_app --ui=qt --no-mcp

at_picture start-page
held=$(locks)
[ "${held%%: *}" = "Ada Example" ] || ui_fail "the lock went before its release was answered: '$held'"
design=${held#*: }
echo "ok   the Start page shown while the release has no answer"
fake hold-releases '{"hold": false}'
lock_free "the lock is free with the window on the Start page"
: > "$WORK/start-free"

at_picture again
[ "$(locks)" = "Ada Example: $design" ] || ui_fail "the design opened again has no lock: '$(locks)'"
echo "ok   the design opened again took its lock again"
: > "$WORK/again-held"

at_picture saved
lock_free "the lock is free after the upload of the save made at the close"
: > "$WORK/saved-free"

at_picture outside
lock_free "the lock is free with a design outside the project in the window"
: > "$WORK/outside-free"

at_picture ours
[ "$(locks)" = "Ada Example: $design" ] || ui_fail "the design opened a third time has no lock: '$(locks)'"
fake unlock "{\"path\": \"$design\"}"
fake lock "{\"as\": \"ben@example.invalid\", \"path\": \"$design\"}"
: > "$WORK/theirs"

at_picture last
[ "$(locks)" = "Ben Example: $design" ] || ui_fail "Ben's lock did not stay: '$(locks)'"
echo "ok   the other user's lock stayed"
: > "$WORK/last-seen"

for _ in $(seq 1 150); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the bands and the read-only state went with the design'
ui_finish "UI a MitCad Cloud design that leaves a window which stays open"

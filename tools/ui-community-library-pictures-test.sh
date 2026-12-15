#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/LibraryPreviews.cpp app/files/LibraryDialogs.cpp app/library/PartPicker.cpp
# check-all sources: core/cloud/src/fake tools/ui-scripts/community-library-pictures.mitcad-ui
# check-all sources: tools/ui-scripts/community-library-pictures-update.mitcad-ui
# A Community component's picture changed by MitCad Cloud after it was kept
# (mitcad#4684), against the stand-in for the service that mitcad-cli
# serves (cloud test-server, its libraries scenario), on Xvfb, in two runs:
# the first (tools/ui-scripts/community-library-pictures.mitcad-ui) fetches
# the Hex bolt's picture in Insert from Library and keeps it with its ETag;
# then the stand-in renders the picture again without a new version
# (/fake/library-previews); the second
# (tools/ui-scripts/community-library-pictures-update.mitcad-ui) shows the
# kept picture without asking, Update fetches the changed one and the tile
# shows it, a second Update gets a 304 and downloads nothing.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-community-library-pictures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-community-library-pictures.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" --scenario libraries > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100

# run_steps script what: one run of the app with the steps of `script`.
run_steps() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1 ui_start_app --ui=qt --no-mcp --demo
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$2: the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$2: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}

ui_start_display

echo "--- 1. The picture fetched and kept"
run_steps community-library-pictures.mitcad-ui 'the first run'
ui_expect_log 'Library preview fetched: example-bolts/hex-bolt' "the Hex bolt's picture fetched"
ui_expect_log 'Part picker picture of example-bolts/hex-bolt: 128x96 from the kept file' 'the tile shows it'
validators=$(find "$XDG_CACHE_HOME" -path '*/library-previews/*.json' | head -n 1)
[ -n "$validators" ] || ui_fail "no validators kept beside the picture"
grep -q '"etag":"\\"' "$validators" || { cat "$validators"; ui_fail "the picture's ETag is not kept"; }
first_etag=$(cat "$validators")
echo "ok   the picture's ETag kept beside it"

echo "--- 2. The service renders the picture again"
rendered=$(curl -s -X POST -H 'Content-Type: application/json' -d '{"library": "example-bolts"}' \
  "$SERVICE/fake/library-previews")
case "$rendered" in
  *'"previews":1'*) echo "ok   the stand-in rendered the picture again" ;;
  *) ui_fail "the stand-in did not render the picture again: $rendered" ;;
esac

echo "--- 3. Update fetches the changed picture, then a 304"
run_steps community-library-pictures-update.mitcad-ui 'the second run'
ui_expect_log 'Library preview fetched: example-bolts/hex-bolt' 'Update fetched the changed picture'
ui_expect_log 'Part picker picture of example-bolts/hex-bolt: 160x120 from the kept file' 'the tile shows the new picture'
ui_expect_log 'Library preview unchanged: example-bolts/hex-bolt' 'the second Update got a 304'
[ "$(cat "$validators")" != "$first_etag" ] || ui_fail "the new picture's ETag is not kept"
echo "ok   the new picture's ETag kept"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Community Library pictures fetched again on Update"

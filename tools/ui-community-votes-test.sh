#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/ComponentVotes.cpp app/cloud/ComponentReportDialog.cpp app/cloud/CloudLibraryData.cpp
# check-all sources: app/files/LibraryDialogs.cpp core/cloud tools/ui-scripts/community-votes.mitcad-ui
# check-all sources: tools/ui-scripts/community-votes-check.py
# Votes on and a report of a Community component in Insert from Library
# (mitcad#1962) against the stand-in for the service that mitcad-cli serves
# (cloud test-server, its libraries scenario), on Xvfb, by the steps
# tools/ui-scripts/community-votes.mitcad-ui: a vote up asks to sign in and
# is counted, taken back, then down; a wrong dimension reported; the
# library got, the installed component voted up. Then the stand-in holds
# the one vote and the report as typed (community-votes-check.py).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-community-votes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-community-votes.XXXXXX")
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
# The library cache: the test's own, empty.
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
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/community-votes.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --demo
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
curl -s -X POST "$SERVICE/fake/libraries" > "$work/libraries.json"
python3 -I "$here/ui-scripts/community-votes-check.py" "$work/libraries.json" ||
  ui_fail "the stand-in does not hold the vote and the report as given"
echo "ok   the stand-in holds the vote and the report"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI votes and reports of Community components test"

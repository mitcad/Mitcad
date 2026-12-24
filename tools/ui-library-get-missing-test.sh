#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/LibrarySettings.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudServiceAddress.cpp app/cloud/CloudCommunity.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli tools/ui-scripts/library-get-missing.mitcad-ui
# Get Missing Libraries in Components in This Design (mitcad#6099) on Xvfb,
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its library-versions scenario), by the steps
# tools/ui-scripts/library-get-missing.mitcad-ui: a design with a component
# of a git library and two of a Community library (at 1.0.0 and 1.1.0),
# opened with an empty library cache. Not signed in, the git library is
# fetched and the Community one is not; signed in, both of its versions are
# got from MitCad Cloud. Library Sources then holds the git library alone,
# also without the Community library's address that was saved there.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-library-get-missing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-get-missing.XXXXXX")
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

echo "--- The stand-in service"
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

echo "--- The design, made with the library cache of another computer"
brackets=$work/brackets
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; }; }
made "$CLI" library init "$brackets" --id test-brackets --name "Test brackets" --license MIT
made "$CLI" library add "$brackets" "$here/cli/tests/v1_boss.mitcad" --id boss-bracket --name "Boss bracket" \
  --category brackets
made git -C "$brackets" add -A
made git -C "$brackets" commit -q -m "Brackets"
made git -C "$brackets" tag v1.0.0
export MITCAD_LIBRARIES_DIR=$work/other-computer
made "$CLI" library fetch "$brackets"
for version in 1.0.0 1.1.0; do
  made "$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
    \"library\": \"example-bolts\", \"version\": \"$version\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}"
done
bolts=$SERVICE/libraries/example-bolts
cat > "$work/design.json" << JSON
[
  {"cmd": "insert_component", "library": {"id": "test-brackets", "url": "$brackets", "rev": "v1.0.0",
   "component": "boss-bracket"}},
  {"cmd": "insert_component", "library": {"id": "example-bolts", "url": "$bolts", "rev": "v1.0.0",
   "component": "hex-bolt"}},
  {"cmd": "insert_component", "library": {"id": "example-bolts", "url": "$bolts", "rev": "v1.1.0",
   "component": "hex-bolt"}}
]
JSON
made "$CLI" run "$work/design.json" --save "$work/design.mitcad"
echo "ok   a design with a component of a git library and two of a Community library"

# This computer's library cache: empty.
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries
export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_GIT_LIBRARY=$brackets
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-get-missing.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/design.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
ui_expect_log 'Components in This Design: got example-bolts 1.0.0 from the Community library' \
  "the version the design uses, not only the newest"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Get Missing Libraries test"

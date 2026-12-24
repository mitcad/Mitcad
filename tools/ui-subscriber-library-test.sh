#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp
# check-all sources: app/library/PartGridLook.cpp app/library/PartPicker.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli tools/ui-scripts/subscriber-library.mitcad-ui
# A library for Pro subscribers that is on this computer, without a
# subscription (mitcad#6093), on Xvfb against the stand-in for the service
# that mitcad-cli serves (cloud test-server, its subscriber-libraries
# scenario), by the steps tools/ui-scripts/subscriber-library.mitcad-ui: the
# version on this computer is chosen and inserted, signed out; the newer one
# says that it needs a subscription in the Version row, and Insert on it and
# Components in This Design say the same, getting nothing. Before that the
# check box Show Pro and Enterprise libraries and the badges on the tiles;
# last MitCad Cloud's switch turned off while the application runs, which
# takes the check box, the badges and the words away and leaves the version
# on this computer.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-subscriber-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-subscriber-library.XXXXXX")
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
"$CLI" cloud test-server --address-file "$work/address" --scenario subscriber-libraries > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

echo "--- precision-pins 1.0.0 in the library cache, as got during a subscription"
control() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" ||
    ui_fail "the stand-in's control $1 failed"
}
# The command line has no sign-in: the version is open while it is got.
control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "everyone"}'
"$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
  \"library\": \"precision-pins\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}" \
  > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "precision-pins 1.0.0 was not got"; }
control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "pro"}'
# The level it would have been got with, kept beside the clone.
clone=$(find "$MITCAD_LIBRARIES_DIR" -maxdepth 3 -name HEAD | head -n 1)
[ -n "$clone" ] || ui_fail "no clone of precision-pins in the library cache"
printf '{"1.0.0":"pro"}' > "$(dirname "$clone")/mitcad-access.json"
control precision-pins '{"version": "1.1.0", "access": "pro"}'
echo "ok   precision-pins 1.0.0 on this computer, 1.1.0 for Pro subscribers in the service"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  # Step 5: the script's picture asks for MitCad Cloud's switch off.
  if [ -e "$work/switch-off.png" ] && [ ! -e "$work/switched-off" ]; then
    control library-shown '{"shown": false}'
    : > "$work/switched-off"
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI subscriber library test"

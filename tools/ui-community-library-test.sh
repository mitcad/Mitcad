#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp app/library
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/LibraryPreviews.cpp app/cloud/CloudCommunity.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli tools/ui-scripts/community-library.mitcad-ui
# Community Library in Insert from Library (mitcad#4070, mitcad#4192)
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its library-versions scenario: the library approved at
# 1.0.0 and at the newer 1.1.0), on Xvfb, by the steps
# tools/ui-scripts/community-library.mitcad-ui: signed in, Community Library
# opens Insert from Library with the Source Community; the catalogue's Hex
# bolt is listed before its library is got, with its picture and its
# library's versions, and the main button is Download (mitcad#6917); 1.0.0
# chosen, a download the service refuses leaves Download, the next one gets
# it without a question and selects the Hex bolt as an installed component
# to configure, and the same button, now Insert, places
# it; Components in This Design's Check for Newer Versions names 1.1.0,
# getting nothing; the group moved once more in the service, opened again,
# the library is listed as installed once,
# its Version row offers 1.1.0 as not downloaded and chooses it (Download;
# Insert on 1.0.0); a double-click downloads it and places nothing, Insert
# places it; the first part keeps 1.0.0. Then the
# library cache holds the got library with both versions.
#
# The curators have the Hex bolt's group elsewhere than its manifest
# (mitcad#6930, /fake/library-group-move): it stays in the group it was
# selected in when its library is got; after another move, the group shown
# and its star go where the group is.
#
# UI_PICTURES=<folder> keeps the pictures of the window with Download and
# with Insert (tools/ui-library-download-look.sh).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-community-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-community-library.XXXXXX")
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
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

# move_group FROM TO: the curators move a group of the tree.
move_group() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "{\"from\": \"$1\", \"to\": \"$2\"}" \
    "$SERVICE/fake/library-group-move" || ui_fail "the stand-in did not move the group $1"
}
move_group Fasteners/Screws Workshop/Bolts

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/community-library.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --demo
# control used_up: the stand-in's downloads of the day used up, or not.
control() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "{\"used_up\": $1}" \
    "$SERVICE/fake/library-downloads" || ui_fail "the stand-in's control library-downloads failed"
}
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  # Step 5: the script's picture asks for the group's second move.
  if [ -e "$work/move-group.png" ] && [ ! -e "$work/moved-group" ]; then
    move_group Workshop/Bolts Workshop/Screws
    : > "$work/moved-group"
  fi
  # Step 3: the script's pictures ask for a refused download, then not.
  if [ -e "$work/step-refused.png" ] && [ ! -e "$work/did-refused" ]; then
    control true
    : > "$work/did-refused"
  fi
  if [ -e "$work/step-allowed.png" ] && [ ! -e "$work/did-allowed" ]; then
    control false
    : > "$work/did-allowed"
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
ui_expect_log 'Library preview fetched: example-bolts/hex-bolt' "the Hex bolt's picture before its library is got"
ui_expect_log 'Library browser fetched example-bolts: selected example-bolts/hex-bolt' \
  "the Hex bolt selected as an installed component after the get"
ui_expect_log 'Library browser selected example-bolts/hex-bolt: version 1.1.0 not downloaded' \
  "the newer version offered for the library got once"
ui_expect_log 'Library browser got example-bolts 1.1.0 from the Community library' "the newer version got"
ui_expect_log 'a newer version in the Community library: 1.1.0 (not downloaded)' \
  "Check for Newer Versions named the newer version"

# The library cache holds the got library (a clone of its own).
find "$MITCAD_LIBRARIES_DIR" -mindepth 1 -maxdepth 1 | grep -q . ||
  ui_fail "the library cache is empty after the get"
echo "ok   the library cache holds the got library"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
if [ -n "${UI_PICTURES:-}" ]; then
  mkdir -p "$UI_PICTURES"
  cp "$work/step-allowed.png" "$UI_PICTURES/download.png"
  cp "$work/look-insert.png" "$UI_PICTURES/insert.png"
fi

ui_finish "UI Community Library in Insert from Library test"

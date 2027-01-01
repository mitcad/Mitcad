#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp app/library core/cloud core/vcs
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp app/cloud/CloudController.cpp
# check-all sources: app/files/MainWindowLibraryManager.cpp core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/publish-library-cloud.mitcad-ui tools/ui-scripts/publish-library-cloud-check.py
# check-all sources: tools/ui-scripts/publish-library-cloud-bench.json app/web/ComponentView.cpp
# Publish to Library to MitCad Cloud (mitcad#2907) against the stand-in for
# the service that mitcad-cli serves (cloud test-server, its libraries
# scenario), on Xvfb, by the shared steps
# tools/ui-scripts/publish-library-cloud.mitcad-ui (the Windows counterpart
# is tools/ui-windows-publish-library-cloud-test.ps1, the macOS one
# tools/ui-macos-publish-library-cloud-test.sh): the design Bench published
# to a new library, Garden Parts, made by MitCad in the documents folder's
# Libraries/garden-parts and sent to MitCad Cloud, in review; Git library
# (advanced) closed, its fields hidden until it is opened; Bench published
# again to the same library, its version raised to 0.1.1 by itself; the
# Library Manager opened on it. The stand-in holds both versions in review,
# each component with its 3D view and its table of sizes (mitcad#8141), and
# the library's folder both components.
#
# git's configuration and HOME are the test's own; the design and the
# documents folder are outside the checkout (mitcad#1574).
# Usage: tools/ui-publish-library-cloud-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-publish-library-cloud.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
# The Mitcad documents folder, where new libraries are made, and the
# libraries' MitCad Cloud projects: the test's own.
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries
mkdir -p "$MITCAD_PROJECTS_DIR"

echo "--- The design Bench"
"$CLI" run "$here/ui-scripts/publish-library-cloud-bench.json" --save "$work/Bench.mitcad" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the design was not made"
}
echo "ok   the design is made"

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
export MITCAD_TEST_INPUT=$here/ui-scripts/publish-library-cloud.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Bench.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

# What the stand-in holds: garden-parts 0.1.0 and 0.1.1 in review; the
# library's folder: both components at 0.1.1.
curl -s -X POST "$SERVICE/fake/libraries" > "$work/libraries.json"
python3 -I "$here/ui-scripts/publish-library-cloud-check.py" "$work/libraries.json" \
  "$MITCAD_PROJECTS_DIR/Libraries/garden-parts" ||
  ui_fail "the stand-in or the library folder does not hold the two versions"
echo "ok   the stand-in holds both versions in review, the library folder both components"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Publish to Library to MitCad Cloud test"

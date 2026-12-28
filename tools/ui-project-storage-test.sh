#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ProjectStorage.cpp app/files/ProjectDialogs.cpp app/files/ProjectSettings.cpp
# check-all sources: app/files/MainWindowProjects.cpp app/cloud/MainWindowCloud.cpp app/MainWindowStart.cpp
# check-all sources: app/files/StartAddCard.cpp tools/ui-scripts/project-storage.mitcad-ui tools/ui-scripts/panel-message-top.json
# A project's Storage as one control (mitcad#2628) against the stand-in for
# the service that mitcad-cli serves (cloud test-server), on Xvfb, by the
# shared steps tools/ui-scripts/project-storage.mitcad-ui (the Windows
# counterpart is tools/ui-windows-project-storage-test.ps1, the macOS one
# tools/ui-macos-project-storage-test.sh): New Project and Project Settings
# offer Local and Git while MitCad Cloud is off and MitCad Cloud too once it
# is on; New Project's MitCad Cloud opens its card; Project Settings' change
# Local -> MitCad Cloud opens the card's move form (the move itself:
# tools/ui-cloud-move-project-test.sh).
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574).
# Usage: tools/ui-project-storage-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-project-storage.XXXXXX")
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
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

echo "--- The project Lamp: a design in a folder"
mkdir -p "$work/Lamp/parts"
"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$work/Lamp/parts/shade.mitcad" > "$work/setup.log" 2>&1 &&
  "$CLI" project create "$work/Lamp" --author "Ada Tester <ada@example.invalid>" >> "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the project was not made"
}
echo "ok   the project is made"

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
# The preference decides (off with fresh preferences), not the test hook:
# the steps turn it on.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/project-storage.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Lamp/parts/shade.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI project storage test"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/resources/layout/default.json app/files/MainWindowProjectMenu.cpp app/files/ProjectMenu.cpp
# check-all sources: app/cloud/AccountIndicator.cpp app/cloud/MainWindowCloud.cpp app/files/MainWindowFiles.cpp
# check-all sources: core/cloud tools/cli tools/ui-scripts/file-menu.mitcad-ui
# The File menu of mitcad#2628 on Xvfb, by the shared steps
# tools/ui-scripts/file-menu.mitcad-ui (the Windows counterpart is
# tools/ui-windows-file-menu-test.ps1, the macOS one
# tools/ui-macos-file-menu-test.sh), against the stand-in for MitCad Cloud
# that mitcad-cli serves (cloud test-server): with no project, in a MitCad
# Cloud project (an untitled design published as Hook) with its Sync, Open
# in Browser and Close Project, and in the Local project Rama made here.
#
# git's configuration and HOME are the test's own.
# Usage: tools/ui-file-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-file-menu.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME" "$work/shots" "$work/local"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

echo "--- The Local project Rama with its design plate.mitcad"
echo '[{"comment": "A design of the Local project."}]' > "$work/plate.json"
"$CLI" project init "$work/local/Rama" --author 'Ada Tester <ada@example.invalid>' > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli project init"; }
"$CLI" run "$work/plate.json" --save "$work/local/Rama/plate.mitcad" >> "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run"; }
echo "ok   the Local project Rama"

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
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
export MITCAD_CLOUD_SHOTS=$work/shots
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/file-menu.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI File menu test"

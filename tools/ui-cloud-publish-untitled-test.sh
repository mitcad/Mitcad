#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartAddCard.cpp app/MainWindowStart.cpp app/files/PublicationFiles.cpp
# check-all sources: core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/cloud-publish-untitled.mitcad-ui tools/ui-scripts/cloud-publish-untitled-check.py
# Publish Design to MitCad Cloud… of an untitled design (owner 26.11.2026)
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its groups scenario for the gallery's categories), on
# Xvfb, by the shared steps tools/ui-scripts/cloud-publish-untitled.mitcad-ui
# (the Windows counterpart is tools/ui-windows-cloud-publish-untitled-test.ps1,
# the macOS one tools/ui-macos-cloud-publish-untitled-test.sh): MitCad
# started on a new, untitled design; Publish asks no Save question, the
# design goes as the project Hook and is saved there; the stand-in holds the
# project Hook with the one design Hook.mitcad and its publication.
#
# git's configuration and HOME are the test's own.
# Usage: tools/ui-cloud-publish-untitled-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-untitled.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME" "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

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
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-untitled.mitcad-ui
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

# What the stand-in received: the project Hook with the one design
# Hook.mitcad, published with a picture and a 3D view.
curl -s -X POST "$SERVICE/fake/state" > "$work/state.json"
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$work/community.json"
python3 -I "$here/ui-scripts/cloud-publish-untitled-check.py" "$work/state.json" "$work/community.json" ||
  ui_fail "the stand-in did not receive the project Hook with its one design and its publication"
echo "ok   the stand-in received the project Hook with its one design and its publication"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Publish an untitled design to MitCad Cloud test"

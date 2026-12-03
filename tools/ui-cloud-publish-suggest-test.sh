#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/agent/ChatController.cpp app/agent/MainWindowChat.cpp core/cloud tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp tools/ui-scripts/cloud-publish-suggest-check.py
# check-all sources: tools/ui-scripts/cloud-publish-suggest.mitcad-ui tools/ui-scripts/panel-message-top.json
# Suggest with AI in MitCad Cloud's publish form (mitcad#2609) against the
# stand-in for the service that mitcad-cli serves (cloud test-server, its
# groups scenario for the gallery's categories), on Xvfb, by the shared
# steps tools/ui-scripts/cloud-publish-suggest.mitcad-ui (the Windows
# counterpart is tools/ui-windows-cloud-publish-suggest-test.ps1, the macOS
# one tools/ui-macos-cloud-publish-suggest-test.sh): no chat agent, so no
# Suggest with AI; live MCP's cloud_publish_suggest fills the add card's
# publish form (title, description with its Extra categories line, tags,
# category) and its note shows; an unknown category is refused; an edit
# takes the note away; Publish publishes what was filled, which the
# stand-in's gallery holds.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574).
# Usage: tools/ui-cloud-publish-suggest-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-suggest.XXXXXX")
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

echo "--- The project Garden with the design Bench"
mkdir -p "$work/Garden/parts"
"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$work/Garden/parts/Bench.mitcad" > "$work/setup.log" 2>&1 &&
  "$CLI" project create "$work/Garden" --author "Ada Tester <ada@example.invalid>" >> "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the project was not made"
}
echo "ok   the project is made"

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
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-suggest.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Garden/parts/Bench.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

# What the stand-in's gallery holds: the publication of Garden Bench with
# the fields the AI filled.
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$work/community.json"
python3 -I "$here/ui-scripts/cloud-publish-suggest-check.py" "$work/community.json" ||
  ui_fail "the stand-in's gallery does not hold Garden Bench's publication with the fields the AI filled"
echo "ok   the stand-in's gallery holds the publication with the fields the AI filled"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Suggest with AI in MitCad Cloud's publish form test"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/agent/ChatController.cpp app/agent/MainWindowChat.cpp core/cloud tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp tools/ui-scripts/cloud-publish-suggest-check.py
# check-all sources: tools/ui-scripts/cloud-publish-suggest.mitcad-ui tools/ui-scripts/panel-message-top.json
# Suggest with AI in MitCad Cloud's publish form (mitcad#2609) on macOS, in
# the Qt frontend, as tools/ui-cloud-publish-suggest-test.sh on Linux,
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server), by the shared steps
# tools/ui-scripts/cloud-publish-suggest.mitcad-ui: no chat agent, so no
# Suggest with AI; live MCP's cloud_publish_suggest fills the add card's
# publish form and its note shows; an unknown category is refused; an edit
# takes the note away; Publish publishes what was filled, which the
# stand-in's gallery holds.
# Usage: tools/ui-macos-cloud-publish-suggest-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cloud-publish-suggest}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-suggest.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"; ui_cleanup' EXIT
mkdir -p "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/Garden/parts"

# The project Garden with the design Bench.
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/Garden/parts/Bench.mitcad" > "$UI_OUT/setup.log" 2>&1 &&
  "$cli" project create "$work/Garden" --author "Mac Tester <mac@example.invalid>" >> "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

# The stand-in service.
rm -f "$work/address"
"$cli" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
export MITCAD_CLOUD_SERVICE
MITCAD_CLOUD_SERVICE=$(cat "$work/address")

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-suggest.mitcad-ui \
  ui_run_app cloud-publish-suggest --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$work/Garden/parts/Bench.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

# What the stand-in's gallery holds: the publication of Garden Bench with
# the fields the AI filled.
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$MITCAD_CLOUD_SERVICE/fake/community" > "$work/community.json"
if python3 -I "$here/ui-scripts/cloud-publish-suggest-check.py" "$work/community.json"; then
  ui_pass "the stand-in's gallery holds the publication with the fields the AI filled"
else
  ui_fail "the stand-in's gallery does not hold Garden Bench's publication with the fields the AI filled"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt Suggest with AI in MitCad Cloud's publish form"

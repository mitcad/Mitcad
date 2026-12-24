#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/cloud/MainWindowCloud.cpp app/cloud/MainWindowCloudLinks.cpp app/cloud/CloudController.cpp
# check-all sources: core/mcp/src/agent_content.rs core/ffi/src/agent_content.rs core/ffi/src/cloud.rs core/cloud tools/cli/cloud.cpp
# Opening a project of MitCad Cloud with instructions for AI assistants
# (mitcad#5776, mitcad#6100) against the stand-in for the service that
# mitcad-cli serves (cloud test-server --scenario instructions), on Xvfb:
# instructions written here, none, and of unknown origin; Preview
# Instructions…, Open, Open Without AI Instructions for one design (after an
# earlier approval, with another design of the project open) and for a whole
# project, Cancel, and Enable Instructions later (the steps:
# tools/ui-scripts/agent-content-cloud.mitcad-ui). Then
# tools/ui-agent-content-cloud-check.py: the approvals' file disables
# exactly the designs opened without their instructions, the working
# copies' files are byte for byte the service's, and nothing was uploaded.
# Usage: tools/ui-agent-content-cloud-test.sh
source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-agent-content-cloud.XXXXXX")
mkdir -p "$WORK/shots"
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" cloud test-server --address-file "$WORK/address" --scenario instructions > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
export MITCAD_CLOUD_SERVICE=$SERVICE
curl -s -X POST "$SERVICE/fake/state" > "$WORK/before.json"
eval "$(python3 -I "$here/ui-agent-content-cloud-check.py" links "$WORK/before.json")"
[ -n "${MITCAD_LINK_COVER:-}" ] || ui_fail "no ids from the stand-in"
echo "ok   the stand-in service at $SERVICE"

export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$WORK/shots
export MITCAD_AGENT_APPROVALS=$WORK/approvals.json
# What Preview Instructions shows of the bracket: its headings and texts.
export MITCAD_PREVIEW_TEXT="Project Instructions
Use the shop's hole table.
Design Instructions: bracket.mitcad
Keep the four mounting holes."

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/agent-content-cloud.mitcad-ui MITCAD_TEST_STEP_MS=20 MITCAD_TEST_SETTLE_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 400); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the warning, the preview, one design and a project opened without instructions, enabled later'

curl -s -X POST "$SERVICE/fake/state" > "$WORK/after.json"
python3 -I "$here/ui-agent-content-cloud-check.py" files "$WORK/after.json" "$MITCAD_AGENT_APPROVALS" "$UI_DATA" ||
  ui_fail 'the approvals or the files are not as expected'
# The log, which an agent can read, never has a withheld text.
grep -q 'Weld from the outside' "$UI_LOG" && ui_fail 'an instruction is in the log'
echo "ok   no instruction in the log"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
echo "ok   no token in the log"
ui_finish "UI instructions for AI assistants from MitCad Cloud"

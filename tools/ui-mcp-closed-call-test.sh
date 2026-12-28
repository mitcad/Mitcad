#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/mcp/LiveServer.cpp app/mcp/SocketLifetime.cpp app/MainWindowJobs.cpp
# check-all sources: app/MainWindowMcp.cpp app/framework/DocumentSession.cpp tools/cli
# An agent's connection that closes while its model call runs (mitcad#5466),
# through the real UI on Xvfb and the actual MCP bridge
# (`mitcad-cli mcp --connect`). The call runs inside its socket's readyRead
# and waits for its model job in the progress loop; the client's end came
# in that loop and freed the socket under Qt's emission (an access
# violation once the call returned). Each job is made 4 s longer
# (MITCAD_TEST_JOB_SLEEP_MS) so that the bridge can be killed while it runs:
#   1. model_command edit_feature: the progress dialog shows, the bridge is
#      killed; MitCad keeps running, the agent indicator says no agent, the
#      job ends, a new bridge connects (the indicator names it) and its
#      calls run.
#   2. The same with sketch.move, the last call of the report.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-closed-call-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-closed-call.XXXXXX)
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# A 60 x 40 x 20 block, and a sketch with one free point (p1) to move.
jq -cn --arg r "$RECT" '[{cmd: "sketch.create"},
  {cmd: "sketch.add_rectangle", sketch: "F1", corner: [0, 0], width: 60, height: 40},
  {cmd: "add_feature", def: {type: "extrude", profiles: [{sketch: "F1", region: $r}],
    extent: {type: "distance", distance: 20}, operation: "new_body"}},
  {cmd: "sketch.create"},
  {cmd: "sketch.add_point", sketch: "F3", at: [10, 10]}]' > "$WORK/design.json"
"$CLI" run "$WORK/design.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; exit 1; }
export MITCAD_TEST_JOB_SLEEP_MS="edit_feature=4000,sketch.move=4000"

# ---------------------------------------------------------------------------
# One bridge at a time: JSON-RPC lines through two FIFOs (as
# ui-mcp-long-query-test.sh); it reads fd 7 and writes fd 8.

MCP_ID=0

send() { printf '%s\n' "$1" >&7; }

# answer id: reads the answer to request id into answer.json.
answer() {
  local id=$1 line
  while :; do
    IFS= read -r -t 120 -u 8 line || ui_fail "no answer to request $id from the bridge"
    [ -z "$line" ] && continue
    printf '%s\n' "$line" > "$WORK/answer.json"
    jq -e 'has("id") or (has("method") | not)' "$WORK/answer.json" > /dev/null || continue
    jq -e --argjson id "$id" '.id == $id' "$WORK/answer.json" > /dev/null ||
      ui_fail "the answer has another request's id: $(head -c 2000 "$WORK/answer.json")"
    return 0
  done
}

# bridge_start name: a bridge process, initialized, in BRIDGE.
bridge_start() {
  local name=$1
  mkfifo "$WORK/to-$name" "$WORK/from-$name"
  "$CLI" mcp --connect < "$WORK/to-$name" > "$WORK/from-$name" 2> "$WORK/$name.err" &
  BRIDGE=$!
  exec 7> "$WORK/to-$name"
  exec 8< "$WORK/from-$name"
  MCP_ID=$((MCP_ID + 1))
  send "$(jq -cn --argjson id "$MCP_ID" --arg name "$name" '{jsonrpc: "2.0", id: $id, method: "initialize",
    params: {protocolVersion: "2025-11-25", capabilities: {}, clientInfo: {name: ("mitcad-closed-call-" + $name), version: "1"}}}')"
  answer "$MCP_ID"
  jq -e '.result.protocolVersion == "2025-11-25"' "$WORK/answer.json" > /dev/null || ui_fail "initialize of $name failed"
  send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
}

# bridge_kill: the bridge process ends at once; the system closes its
# connection, as when an agent's process ends.
bridge_kill() {
  kill -KILL "$BRIDGE" 2> /dev/null
  wait "$BRIDGE" 2> /dev/null
  BRIDGE=""
  exec 7>&- 8<&-
}

# call name arguments: sends a tools/call without waiting for it.
call() {
  MCP_ID=$((MCP_ID + 1))
  send "$(jq -cn --argjson id "$MCP_ID" --arg name "$1" --argjson arguments "$2" \
    '{jsonrpc: "2.0", id: $id, method: "tools/call", params: {name: $name, arguments: $arguments}}')"
}

# tool name arguments: a tools/call and its result in result.json.
tool() {
  call "$1" "$2"
  answer "$MCP_ID"
  jq -e 'has("error") | not' "$WORK/answer.json" > /dev/null ||
    ui_fail "protocol error: $(head -c 2000 "$WORK/answer.json")"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = false ] ||
    ui_fail "unexpected result: $(head -c 2000 "$WORK/answer.json")"
  jq -c '.result.structuredContent' "$WORK/answer.json" > "$WORK/result.json"
}

# expect 'jq condition' description: on the last result.
expect() {
  jq -e "$1" "$WORK/result.json" > /dev/null || ui_fail "$2: $(head -c 2000 "$WORK/result.json")"
  echo "ok   $2"
}

# wait_idle: document_list until the design is idle.
wait_idle() {
  for _ in $(seq 1 120); do
    tool document_list '{}'
    jq -e '.documents[0] | .editable and (.busy | not)' "$WORK/result.json" > /dev/null && return 0
    sleep 0.5
  done
  ui_fail "the design did not become idle: $(head -c 2000 "$WORK/result.json")"
}

# closed_during name command: the bridge `name` sends the model command
# (its job is named by its cmd), is killed once the job's progress dialog
# shows; MitCad goes on and the next bridge's calls run.
closed_during() {
  local name=$1 command=$2 label
  label=$(jq -r .cmd <<< "$command")
  ui_mark
  bridge_start "$name"
  ui_expect_new "Agent indicator: connected: mitcad-closed-call-$name" "the agent indicator names the $name bridge" 10
  wait_idle
  ui_mark
  call model_command "$(jq -cn --argjson c "$command" '{command: $c}')"
  ui_expect_new "Progress dialog shown: $label" "the $name call waits for its model job in the progress loop" 10
  bridge_kill
  ui_busy || ui_fail "the job ended before the bridge was killed"
  echo "ok   the $name bridge was killed while its call ran"
  ui_expect_new "Agent indicator: no agent" "the agent indicator says no agent once the connection closed" 10
  ui_crashed && ui_fail "MitCad ended when the connection closed during the $name call"
  # The job's end, after the closed connection: its result goes nowhere.
  ui_expect_new "Computing $label done in" "the $label job ended" 30
  ui_crashed && ui_fail "MitCad ended after the $name call returned"
  echo "ok   MitCad keeps running after the $name call returned"
}

ui_start_display
ui_open_in_current_window
ui_start_app --no-native-dialogs --mcp-folder "$WORK" --open "$WORK/design.mitcad"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"

echo "--- 1. The connection closes during a model command (edit_feature)"
closed_during first "$(jq -cn --arg r "$RECT" '{cmd: "edit_feature", uid: "F2", def: {type: "extrude",
  profiles: [{sketch: "F1", region: $r}], extent: {type: "distance", distance: 25}, operation: "new_body"}}')"

echo "--- 2. The connection closes during sketch.move"
closed_during second '{"cmd": "sketch.move", "sketch": "F3", "entities": ["p1"], "by": [5, 0]}'

echo "--- 3. A new connection after both"
ui_mark
bridge_start third
ui_expect_new "Agent indicator: connected: mitcad-closed-call-third" "the agent indicator names the new bridge" 10
wait_idle
tool model_query '{"query": {"query": "bodies"}}'
expect '(.result | length) == 1' "the design has its block"
tool model_query '{"query": {"query": "timeline"}}'
expect 'tostring | test("F3")' "the design answers its timeline"
ui_crashed && ui_fail "MitCad ended"
exec 7>&-
wait "$BRIDGE" || ui_fail "the last bridge ended with an error: $(cat "$WORK/third.err")"
BRIDGE=""
exec 8<&-
ui_stop_app
ui_finish "MCP closed call"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcp.cpp app/mcp/LiveServer.cpp app/MainWindowJobs.cpp
# check-all sources: app/framework/DocumentSession.cpp core/ffi/src/mcp.rs core/ffi/src/mcp/render.rs
# check-all sources: core/model/src/preview.rs core/model/src/preview/lines.rs tools/cli
# A long live MCP model_render (mitcad#5519), through the real UI on Xvfb
# and the actual MCP bridge (`mitcad-cli mcp --connect`), two clients at
# once. The live server drew its picture on the window's thread: a large
# design, a large size or several views stopped the window until the
# picture was done, and nothing could cancel it. A design of two
# 60 x 40 x 20 blocks; the job's test delay
# (MITCAD_TEST_RECOMPUTE_DELAY_MS, ending early on a cancel) makes each
# picture as long as a large design's:
#   1. model_render runs as a model job, not on the window's thread: the
#      progress dialog shows; the window answers while the picture is
#      drawn; a second client's model_query is answered busy with
#      retry_after_ms at once; the first client's notifications/cancelled
#      ends the call within two seconds with "the computation was
#      canceled"; the next query runs.
#   2. The progress dialog's Esc (the user's Cancel) ends the call with
#      "the computation was canceled", the job ending less than a second
#      after the cancel; the next query runs.
#   3. A picture drawn to its end answers as before: the PNG image, the
#      camera, both bodies, the full size and no warnings
#      (tools/ui-mcp-live.py compares the live picture with the headless
#      server's).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-long-render-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-long-render.XXXXXX)
BRIDGE=""
SECOND=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; [ -n "$SECOND" ] && kill "$SECOND" 2> /dev/null;
  ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
jq -cn --arg r "$RECT" '[{cmd: "sketch.create"},
  {cmd: "sketch.add_rectangle", sketch: "F1", corner: [0, 0], width: 60, height: 40},
  {cmd: "add_feature", def: {type: "extrude", profiles: [{sketch: "F1", region: $r}],
    extent: {type: "distance", distance: 20}, operation: "new_body"}},
  {cmd: "sketch.create"},
  {cmd: "sketch.add_rectangle", sketch: "F3", corner: [80, 0], width: 60, height: 40},
  {cmd: "add_feature", def: {type: "extrude", profiles: [{sketch: "F3", region: $r}],
    extent: {type: "distance", distance: 20}, operation: "new_body"}}]' > "$WORK/blocks.json"
"$CLI" run "$WORK/blocks.json" --save "$WORK/blocks.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; exit 1; }
# Long enough to see the job, show the dialog, answer the sync key and
# cancel; part 3 waits for the whole delay.
export MITCAD_TEST_RECOMPUTE_DELAY_MS="model_render=8000"

# ---------------------------------------------------------------------------
# Two bridges: JSON-RPC lines through two FIFOs each (as
# ui-mcp-long-query-test.sh); the first client writes to fd 7 and reads
# fd 8, the second writes to fd 5 and reads fd 6.

MCP_ID=0

# bridge_start name write-fd read-fd: a bridge process, initialized.
bridge_start() {
  local name=$1 out=$2 in=$3
  mkfifo "$WORK/to-$name" "$WORK/from-$name"
  "$CLI" mcp --connect < "$WORK/to-$name" > "$WORK/from-$name" 2> "$WORK/$name.err" &
  local pid=$!
  eval "exec $out> \"\$WORK/to-$name\""
  eval "exec $in< \"\$WORK/from-$name\""
  MCP_ID=$((MCP_ID + 1))
  send "$out" "$(jq -cn --argjson id "$MCP_ID" --arg name "$name" '{jsonrpc: "2.0", id: $id, method: "initialize",
    params: {protocolVersion: "2025-11-25", capabilities: {}, clientInfo: {name: ("mitcad-long-render-" + $name), version: "1"}}}')"
  answer "$in" "$MCP_ID"
  jq -e '.result.protocolVersion == "2025-11-25"' "$WORK/answer.json" > /dev/null || ui_fail "initialize of $name failed"
  send "$out" '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
  LAST_PID=$pid
}

send() { printf '%s\n' "$2" >&"$1"; }

# answer read-fd id: reads the answer to request id into answer.json.
answer() {
  local fd=$1 id=$2 line
  while :; do
    IFS= read -r -t 120 -u "$fd" line || ui_fail "no answer to request $id from the bridge"
    [ -z "$line" ] && continue
    printf '%s\n' "$line" > "$WORK/answer.json"
    jq -e 'has("id") or (has("method") | not)' "$WORK/answer.json" > /dev/null || continue
    jq -e --argjson id "$id" '.id == $id' "$WORK/answer.json" > /dev/null ||
      ui_fail "the answer has another request's id: $(head -c 2000 "$WORK/answer.json")"
    return 0
  done
}

# call write-fd name arguments: sends a tools/call without waiting for it.
call() {
  MCP_ID=$((MCP_ID + 1))
  send "$1" "$(jq -cn --argjson id "$MCP_ID" --arg name "$2" --argjson arguments "$3" \
    '{jsonrpc: "2.0", id: $id, method: "tools/call", params: {name: $name, arguments: $arguments}}')"
}

# result [true]: the last answer's tool result into result.json; true when
# the tool must have refused or failed (isError).
result() {
  jq -e 'has("error") | not' "$WORK/answer.json" > /dev/null ||
    ui_fail "protocol error: $(head -c 2000 "$WORK/answer.json")"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = "${1:-false}" ] ||
    ui_fail "unexpected result: $(head -c 2000 "$WORK/answer.json")"
  jq -c '.result.structuredContent' "$WORK/answer.json" > "$WORK/result.json"
}

# tool name arguments [true]: a tools/call of the first client and its result.
tool() {
  call 7 "$1" "$2"
  answer 8 "$MCP_ID"
  result "${3:-false}"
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

now_ms() { echo $(($(date +%s%N) / 1000000)); }

RENDER='{"view": "iso", "size": [640, 480]}'

ui_start_display
ui_open_in_current_window
ui_start_app --no-native-dialogs --mcp-folder "$WORK" --open "$WORK/blocks.mitcad"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
bridge_start first 7 8
BRIDGE=$LAST_PID
bridge_start second 5 6
SECOND=$LAST_PID
wait_idle
tool model_query '{"query": {"query": "bodies"}}'
expect '(.result | length) == 2' "the design has its two blocks"

echo "--- 1. model_render as a job: progress, the window answers, a competing request busy, the client's cancel"
ui_mark
call 7 model_render "$RENDER"
CALL=$MCP_ID
ui_expect_new "Progress dialog shown: model_render" "the picture is drawn as a model job, with the progress and its Cancel" 10
# The window keeps answering while the picture is drawn: the sync key is
# handled long before the picture's 8 s end (a window frozen by the
# picture answers only after it), and the job still runs then.
STARTED=$(now_ms)
ui_sync
ANSWERED=$(now_ms)
ui_busy || ui_fail "the picture was done before the window answered"
[ $((ANSWERED - STARTED)) -lt 5000 ] ||
  ui_fail "the window answered $((ANSWERED - STARTED)) ms later, not while the picture is drawn"
echo "ok   the window answered after $((ANSWERED - STARTED)) ms while the picture is drawn"
STARTED=$(now_ms)
call 5 model_query '{"query": {"query": "timeline"}}'
answer 6 "$MCP_ID"
ANSWERED=$(now_ms)
result true
expect '.busy == true and .retry_after_ms > 0' "the second client's query is answered busy with when to retry"
[ $((ANSWERED - STARTED)) -lt 3000 ] ||
  ui_fail "the competing query answered $((ANSWERED - STARTED)) ms later, not at once"
echo "ok   the competing query answered after $((ANSWERED - STARTED)) ms, while the picture is drawn"
REQUESTED=$(now_ms)
send 7 "$(jq -cn --argjson id "$CALL" '{jsonrpc: "2.0", method: "notifications/cancelled",
  params: {requestId: $id, reason: "the test cancels it"}}')"
answer 8 "$CALL"
ANSWERED=$(now_ms)
result true
expect '.error | test("cancel")' "the cancelled call answers that the computation was canceled"
[ $((ANSWERED - REQUESTED)) -lt 2000 ] ||
  ui_fail "the call answered $((ANSWERED - REQUESTED)) ms after the cancellation"
echo "ok   the call answered $((ANSWERED - REQUESTED)) ms after the cancellation"
ui_expect_new "MCP: mitcad-long-render-first cancelled its running call" "the window logged the cancellation"
ui_expect_new "Computing model_render cancelled after" "the picture's job stopped" 30
wait_idle
tool model_query '{"query": {"query": "bodies"}}'
expect '(.result | length) == 2' "the next query runs once the design is idle"

echo "--- 2. model_render cancelled with the progress dialog's Esc"
ui_mark
call 7 model_render "$RENDER"
CALL=$MCP_ID
ui_expect_new "Progress dialog shown: model_render" "the progress dialog of the picture" 10
ui_focus_dialog '^Computing$'
ui_key Escape # not a step: it waits for the job
answer 8 "$CALL"
result true
expect '.error | test("cancel")' "the user's Cancel ends the call: the computation was canceled"
ui_expect_new "Computing model_render cancelled after" "the job stopped" 30
# From the cancel to the job's end, on the job's own clock.
REQUESTED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n 's/^Computing model_render: cancel requested after \([0-9]*\) ms$/\1/p' | tail -1)
ENDED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n 's/^Computing model_render cancelled after \([0-9]*\) ms$/\1/p' | tail -1)
[ -n "$REQUESTED" ] && [ -n "$ENDED" ] || ui_fail "the cancel and the job's end are not both logged"
[ $((ENDED - REQUESTED)) -lt 1000 ] || ui_fail "the picture ended $((ENDED - REQUESTED)) ms after the cancel"
echo "ok   the picture ended $((ENDED - REQUESTED)) ms after the cancel"
ui_focus_main
wait_idle
tool model_query '{"query": {"query": "bodies"}}'
expect '(.result | length) == 2' "the next query runs once the design is idle"

echo "--- 3. A picture drawn to its end answers as before"
ui_mark
tool model_render "$RENDER"
expect '.full_width == 640 and .full_height == 480 and .quality == "fast" and .format == "png"' \
  "the picture has the size, quality and format asked for"
expect '(.bodies | length) == 2 and .warnings == []' "both bodies are drawn, without warnings"
expect '.camera.eye and .camera.target and .camera.up' "the answer names the camera"
expect '.document | type == "string"' "the answer names its document"
jq -e '[.result.content[] | select(.type == "image" and .mimeType == "image/png")] | length == 1' \
  "$WORK/answer.json" > /dev/null || ui_fail "the answer has no PNG image: $(head -c 2000 "$WORK/answer.json")"
echo "ok   the answer carries the PNG image"
ui_expect_new "Computing model_render done in" "the picture was drawn as a job to its end" 30

exec 7>&- 5>&-
wait "$BRIDGE" || ui_fail "the first bridge ended with an error: $(cat "$WORK/first.err")"
BRIDGE=""
wait "$SECOND" || ui_fail "the second bridge ended with an error: $(cat "$WORK/second.err")"
SECOND=""
exec 8<&- 6<&-
ui_stop_app
ui_finish "MCP long render"

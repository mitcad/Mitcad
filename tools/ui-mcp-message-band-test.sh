#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpUi.cpp app/MainWindowMcp.cpp app/framework/MessageLog.cpp
# check-all sources: app/framework/MessageBand.cpp app/MainWindow.cpp app/mcp core/mcp tools/cli
# ui_state reports what the message band shows (mitcad#4286), through the
# real UI on Xvfb and the actual MCP bridge (`mitcad-cli mcp --connect`).
# A design whose sketch F1 holds a line (c4) and an arc (c7).
#   1. A radius dimension on the line is refused: hint_level is error and
#      message_band shows the error in full, about the command on F1.
#   2. Another command succeeds (add_parameter): the status line is
#      information (hint_level info) while message_band still shows the
#      error in full, at level error.
#   3. A radius dimension on the arc succeeds: the error is put right and
#      message_band no longer shows it.
#   4. Refused again, then the agent's ui_close_message closes it as the
#      close button does: message_band shows its stub; a second call has
#      nothing to close.
#   5. Refused again, then the user's close button (x): the stub again.
#   6. A command with a wrong field (activate_component with uid) is refused
#      before it is read (mitcad#7729): another command leaves the error,
#      the corrected one puts it right.
#   7. The same for a command array with such an entry.
#   8. The same for a sketch command corrected while the sketch is open.
# In the Floating layout, whose band has the close button.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-message-band-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-mcp-message-band.XXXXXX") || exit 2
FILE=$WORK/band.mitcad
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

# The sketch of tools/ui-equal-spacing-test.sh: a point (p1), a circle
# (c2), a line (c4) and an arc (c7), with their points between.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_point", "sketch": "F1", "at": [-20, 0], "fixed": true},
  {"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [45, 30], "radius": 10},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [100, -10], "end": [120, 10]},
  {"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [170, 20], "start": [182, 20],
   "end": [170, 40]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# ---------------------------------------------------------------------------
# The MCP bridge: JSON-RPC
# lines through two FIFOs; mcp_tool leaves the tool's result in
# $WORK/result.json.

MCP_ID=0
bridge_open() {
  mkfifo "$WORK/to-bridge" "$WORK/from-bridge"
  "$CLI" mcp --connect < "$WORK/to-bridge" > "$WORK/from-bridge" 2> "$WORK/bridge.err" &
  BRIDGE=$!
  exec 7> "$WORK/to-bridge"
  exec 8< "$WORK/from-bridge"
}

bridge_close() {
  exec 7>&-
  wait "$BRIDGE" || ui_fail "the bridge ended with an error: $(cat "$WORK/bridge.err")"
  BRIDGE=""
  exec 8<&-
}

mcp_send() { printf '%s\n' "$1" >&7; }

mcp_request() {
  local line params=${2:-'{}'}
  MCP_ID=$((MCP_ID + 1))
  mcp_send "$(jq -cn --argjson id "$MCP_ID" --arg method "$1" --argjson params "$params" \
    '{jsonrpc: "2.0", id: $id, method: $method, params: $params}')"
  while :; do
    IFS= read -r -t 120 -u 8 line || ui_fail "no answer to $1 from the bridge: $(cat "$WORK/bridge.err")"
    [ -z "$line" ] && continue
    printf '%s\n' "$line" > "$WORK/answer.json"
    jq -e 'has("id") or (has("method") | not)' "$WORK/answer.json" > /dev/null || continue
    jq -e --argjson id "$MCP_ID" '.id == $id' "$WORK/answer.json" > /dev/null ||
      ui_fail "the answer has another request's id: $(head -c 2000 "$WORK/answer.json")"
    return 0
  done
}

# mcp_tool name arguments [true]: a tools/call and its result; true when the
# tool must have refused (isError).
mcp_tool() {
  mcp_request tools/call "$(jq -cn --arg name "$1" --argjson arguments "$2" '{name: $name, arguments: $arguments}')"
  jq -e 'has("error") | not' "$WORK/answer.json" > /dev/null ||
    ui_fail "$1: protocol error: $(head -c 2000 "$WORK/answer.json")"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = "${3:-false}" ] ||
    ui_fail "$1 $2: unexpected result: $(head -c 2000 "$WORK/answer.json")"
  jq -c '.result.structuredContent' "$WORK/answer.json" > "$WORK/result.json"
}

# expect 'jq filter' description [--arg name value ...]: the last result
# passes the filter.
expect() {
  local filter=$1 description=$2
  shift 2
  jq -e "$@" "$filter" "$WORK/result.json" > /dev/null ||
    ui_fail "$description: $(head -c 2000 "$WORK/result.json")"
  echo "ok   $description"
}

# state: ui_state's answer in $WORK/result.json, once the window is idle.
state() {
  ui_wait_idle
  mcp_tool ui_state '{}'
}

# not_new "text" description: no line with the text since the mark.
not_new() {
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1"; then
    ui_fail "$2: '$1' logged since the mark: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1" | head -3)"
  fi
  echo "ok   $2"
}

ON_LINE='{"command": {"cmd": "sketch.add_dimension", "sketch": "F1",
  "dimension": {"type": "radius", "curve": "c4"}, "value": 3}}'
ON_ARC='{"command": {"cmd": "sketch.add_dimension", "sketch": "F1",
  "dimension": {"type": "radius", "curve": "c7"}, "value": 12}}'
SUBJECT="command/sketch.add_dimension/"

# refused description: the dimension on the line is refused and its error
# is shown in full, in the band and in ui_state's message_band.
refused() {
  ui_mark
  mcp_tool model_command "$ON_LINE" true
  ui_expect_new "Message band full: error " "$1: the refusal is in the band"
  state
  expect '.message_band.shown == "full" and .message_band.level == "error" and .message_band.text == $text' \
    "$1: message_band shows the error in full" --arg text "$ERROR"
}

ui_start_display
# The Floating layout: the band with its close button (x) is its own
# (FloatingLayout::setMessageBand); the Docked one shows the messages in its
# status line, without the button that step 5 clicks. message_band reads the
# window's message log, the same in both.
ui_start_app --open "$FILE" --chrome=floating --no-native-dialogs
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root at" "the browser shows the root"
bridge_open
mcp_request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
  "clientInfo": {"name": "mitcad-message-band", "version": "1"}}'
jq -e '.result.protocolVersion == "2025-11-25"' "$WORK/answer.json" > /dev/null || ui_fail "initialize failed"
mcp_send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
ui_wait_idle

echo "--- 0. Nothing in the band yet"
state
expect '.message_band == null or .message_band.level != "error"' "no error in the band at the start"

echo "--- 1. A radius on the line is refused: the error in full"
ui_mark
mcp_tool model_command "$ON_LINE" true
ui_expect_new "Message band full: error " "the refusal is in the band"
ui_expect_new "Status error about $SUBJECT" "the error is about the dimension command"
state
expect '.hint_is_error == true and .hint_level == "error"' "the status line is the error"
expect '.message_band.shown == "full" and .message_band.level == "error"' "message_band shows the error in full"
expect '(.message_band.text | length) > 0 and (.message_band.time | type) == "number" and .message_band.time > 0' \
  "message_band has the text and the time"
expect '.message_band.subject | startswith($subject)' "message_band names what the error is about" \
  --arg subject "${SUBJECT}sketch"
ERROR=$(jq -r '.message_band.text' "$WORK/result.json")

echo "--- 2. Another command succeeds: the status line is information, the band keeps the error"
ui_mark
mcp_tool model_command '{"command": {"cmd": "add_parameter", "name": "w", "value": "40 mm"}}'
ui_expect_new "MCP: an agent ran add_parameter" "the agent added the parameter"
state
not_new "Message band put right" "the parameter left the dimension's error"
expect '.hint_is_error == false and .hint_level == "info"' "the status line is information"
expect '.message_band.shown == "full" and .message_band.level == "error" and .message_band.text == $text' \
  "message_band still shows the error in full" --arg text "$ERROR"

echo "--- 3. A radius on the arc succeeds: the error is put right"
ui_mark
mcp_tool model_command "$ON_ARC"
ui_expect_new "MCP: an agent ran sketch.add_dimension" "the agent's dimension on the arc ran"
ui_expect_new "Message band put right: error $ERROR" "the dimension put the refusal right"
state
expect '.message_band == null or (.message_band.level != "error" and .message_band.text != $text)' \
  "message_band no longer shows the error" --arg text "$ERROR"

echo "--- 4. Refused again; the agent closes it as the close button does"
refused "refused again"
ui_mark
mcp_tool ui_close_message '{}'
expect '.closed == true' "ui_close_message closed the message"
expect '.message_band.shown == "stub" and .message_band.level == "error" and .message_band.text == $text' \
  "its result: the stub of the error" --arg text "$ERROR"
ui_expect_new "Message band closed by an agent: error $ERROR" "the log says an agent closed it"
ui_expect_new "Message band stub: error $ERROR (closed)" "the band shows its stub"
state
expect '.message_band.shown == "stub" and .message_band.level == "error" and .message_band.text == $text' \
  "message_band shows the stub" --arg text "$ERROR"
mcp_tool ui_close_message '{}'
expect '.closed == false and .message_band.shown == "stub"' "nothing more to close: the stub stays"

echo "--- 5. Refused again; the user's close button (x)"
refused "refused a third time"
ui_expect_new "Message band close at" "the close button is placed"
ui_mark
ui_step "close the message (x)"          ui_click_logged "Message band close"
ui_expect_new "Message band stub: error $ERROR (closed)" "the close button turned it into the stub"
not_new "Message band closed by an agent" "the user closed it, not an agent"
state
expect '.message_band.shown == "stub" and .message_band.level == "error" and .message_band.text == $text' \
  "message_band shows the stub after the close button" --arg text "$ERROR"

# unread name command: the malformed command (or array) is refused, and the
# band shows it in full, about the command alone.
unread() {
  ui_mark
  mcp_tool model_command "$2" true
  ui_expect_new "Status error about command/$1/unreadable" "$1 with a wrong field is refused about no target"
  state
  expect '.message_band.shown == "full" and .message_band.level == "error" and .message_band.subject == $subject' \
    "message_band shows the refusal of $1 in full" --arg subject "command/$1/unreadable"
}

# corrected name command: the corrected one succeeds and the error goes.
corrected() {
  ui_mark
  mcp_tool model_command "$2"
  ui_expect_new "Message band put right: error " "the corrected $1 put the refusal right"
  state
  expect '.message_band == null or .message_band.level != "error"' "message_band no longer shows it"
}

echo "--- 6. A command with a wrong field, then corrected"
unread activate_component '{"command": {"cmd": "activate_component", "uid": "C0"}}'
ui_mark
mcp_tool model_command '{"command": {"cmd": "add_parameter", "name": "h", "value": "30 mm"}}'
state
not_new "Message band put right" "another command left the refusal"
expect '.message_band.shown == "full" and .message_band.level == "error"' "message_band still shows it in full"
corrected activate_component '{"command": {"cmd": "activate_component", "component": "C0"}}'

echo "--- 7. An array with such an entry, then the corrected array"
unread activate_component '{"command": [{"cmd": "add_parameter", "name": "d", "value": "20 mm"},
  {"cmd": "activate_component", "uid": "C0"}]}'
corrected activate_component '{"command": [{"cmd": "add_parameter", "name": "d", "value": "20 mm"},
  {"cmd": "activate_component", "component": "C0"}]}'

echo "--- 8. A sketch command with a wrong field, corrected in the open sketch"
unread sketch.add_line '{"command": {"cmd": "sketch.add_line", "sketch": "F1", "from": [0, -40], "end": [20, -40]}}'
mcp_tool ui_command '{"edit": "F1"}'
expect '.mode == "sketch"' "the sketch is open"
corrected sketch.add_line '{"command": {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -40], "end": [20, -40]}}'

bridge_close
ui_crashed && ui_fail "the application crashed"

ui_finish "UI MCP message band"

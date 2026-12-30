#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowMcp.cpp app/framework/MessageLog.cpp
# check-all sources: app/framework/MessageBand.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/ReorientDialog.cpp app/browser/DocumentHost.hpp
# check-all sources: core/model/src/document/reorient.rs app/mcp core/mcp tools/cli
# A refused command's error is put right by the same command's success
# (mitcad#3715, docs/ui-conventions.md "The message band"), through the real
# UI on Xvfb and the actual MCP bridge (`mitcad-cli mcp --connect`). A
# design whose one extrude makes three rods from three circles (F1, F2):
# turning it 180 degrees about Z would number the rods anew, which Reorient
# Design refuses.
#   1. An agent's Reorient Design (180 about Z) is refused: its error is in
#      the band.
#   2. The Reorient Design dialog: refused previews (90 and 180 about Z),
#      then Cancel: the previews' refusals stay in the dialog, no new error
#      in the band, and the agent's error stays.
#   3. Another command's success (the agent deletes the extrude) leaves the
#      error in the band.
#   4. The agent's Reorient Design succeeds now: the error is put right and
#      the band shows nothing.
#   5. Undo twice brings the extrude back; the agent's turn is refused
#      again; the extrude deleted again; the dialog's OK on a turn that
#      succeeds puts the error right.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-reorient-refusal-put-right-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-reorient-refusal-put-right.XXXXXX") || exit 2
FILE=$WORK/rods.mitcad
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

# Three circles on a diagonal, so that a turn about Z reverses their
# geometric order; one extrude makes a rod of each (F2.b0, F2.b1, F2.b2).
# Each circle's centre point takes an id too: the circles are c1, c3, c5.
cat > "$WORK/model.json" << 'EOF'
[{"cmd": "sketch.create"},
 {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
 {"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, 10], "diameter": 10},
 {"cmd": "sketch.add_circle", "sketch": "F1", "center": [70, 25], "diameter": 10},
 {"cmd": "add_feature", "def": {"type": "extrude",
   "profiles": [{"sketch": "F1", "region": "r{c1}"}, {"sketch": "F1", "region": "r{c3}"},
                {"sketch": "F1", "region": "r{c5}"}],
   "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}}]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# ---------------------------------------------------------------------------
# The MCP bridge (as tools/ui-history-drag-rebuild-test.sh): JSON-RPC lines
# through two FIFOs; mcp_tool leaves the tool's result in $WORK/result.json.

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

# not_new "text" description: no line with the text since the mark.
not_new() {
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1"; then
    ui_fail "$2: '$1' logged since the mark: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1" | head -3)"
  fi
  echo "ok   $2"
}

TURN='{"command": {"cmd": "reorient_design", "axis": "z", "degrees": 180}}'
REFUSAL="Message band full: error Reorient Design cannot turn the design"
PUT_RIGHT="Message band put right: error Reorient Design cannot turn the design"

# open_reorient: the root's context menu opens Reorient Design, which
# previews 90 degrees about X at once (a refusal or a turn).
open_reorient() {
  ui_step "right-click Root"             ui_click_logged "Browser Root" 3
  ui_expect_new "Context menu: " "its menu opened"
  ui_step "choose Reorient Design..."    ui_menu_choose "Reorient Design..."
  ui_expect_new "Reorient Design dialog opened" "the dialog opened"
  ui_expect_new "90 degrees about X" "90 about X previewed at once"
  ui_focus_dialog '^Reorient Design$'
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root at" "the browser shows the root"
bridge_open
mcp_request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
  "clientInfo": {"name": "mitcad-reorient-refusal", "version": "1"}}'
jq -e '.result.protocolVersion == "2025-11-25"' "$WORK/answer.json" > /dev/null || ui_fail "initialize failed"
mcp_send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
ui_wait_idle

echo "--- 1. The agent's Reorient Design is refused: its error in the band"
ui_mark
mcp_tool model_command "$TURN" true
ui_expect_new "$REFUSAL" "the refusal is in the band"
ui_expect_new "Status error about command/reorient_design/design" "the error is about Reorient Design of the design"

echo "--- 2. The dialog's refused previews and Cancel leave no error in the band"
ui_mark
DIALOG_MARK=$UI_MARK
open_reorient
ui_mark
ui_step "about Z (Alt+Z)"                ui_key alt+z
ui_expect_new "90 degrees about Z" "90 about Z previewed"
ui_mark
ui_step "180 degrees (Alt+1)"            ui_key alt+1
ui_expect_new "Reorient Design preview refused: 180 degrees about Z" "180 about Z refused in the dialog"
ui_step "Cancel (Esc)"                   ui_key Escape
ui_focus_main
ui_expect_new "Reorient Design cancelled" "cancelled"
ui_wait_idle
UI_MARK=$DIALOG_MARK
not_new "Message band full: error" "the previews' refusals stayed in the dialog"
not_new "Message band put right" "the agent's error stays"

echo "--- 3. Another command's success leaves the error"
ui_mark
mcp_tool model_command '{"command": {"cmd": "delete_feature", "uid": "F2"}}'
ui_expect_new "MCP: an agent ran delete_feature" "the agent deleted the extrude"
ui_wait_idle
not_new "Message band put right" "the delete left the Reorient Design error"

echo "--- 4. The agent's Reorient Design succeeds: the error is put right"
ui_mark
mcp_tool model_command "$TURN"
ui_expect_new "MCP: an agent ran reorient_design" "the agent's turn ran"
ui_expect_new "$PUT_RIGHT" "the turn put the refusal right"
ui_expect_new "Message band cleared (put right)" "the band shows nothing of it"

echo "--- 5. Refused again, then the dialog's OK puts it right"
mcp_tool model_command '{"command": {"cmd": "undo"}}'
mcp_tool model_command '{"command": {"cmd": "undo"}}'
mcp_tool model_query '{"query": {"query": "bodies"}}'
jq -e '.result | length == 3' "$WORK/result.json" > /dev/null ||
  ui_fail "the undos did not bring the three rods back: $(head -c 2000 "$WORK/result.json")"
echo "ok   the three rods are back"
ui_mark
mcp_tool model_command "$TURN" true
ui_expect_new "$REFUSAL" "the refusal is in the band again"
mcp_tool model_command '{"command": {"cmd": "delete_feature", "uid": "F2"}}'
ui_wait_idle
not_new "Message band put right" "the delete left it again"
ui_mark
open_reorient
ui_expect_new "Reorient Design preview: 90 degrees about X: " "90 about X previews without the rods"
not_new "Message band put right" "a preview puts nothing right before OK"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_focus_main
ui_expect_new "Command applied: command/reorient_design/design" "OK kept the turn"
ui_expect_new "$PUT_RIGHT" "the dialog's turn put the refusal right"
ui_expect_new "Message band cleared (put right)" "the band shows nothing of it"
ui_expect_new "Reorient Design: 90 degrees about X" "the turn kept"

bridge_close
ui_crashed && ui_fail "the application crashed"

ui_finish "UI reorient refusal put right"

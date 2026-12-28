#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/cli/write-guard.cpp tools/cli/write-guard.hpp tools/cli/main.cpp
# check-all sources: core/model/src/file/write_guard.rs core/ffi/src/write_guard.rs
# check-all sources: app/files/DesignOwner.cpp app/files/DesignFileLock.cpp app/files/LockController.cpp
# check-all sources: app/files/DiskChange.cpp app/files/MainWindowAutosave.cpp app/MainWindowMcp.cpp
# mitcad-cli's design write guard (mitcad#5703, mitcad#5718) against a real
# running MitCad on Xvfb, driven through live MCP (`mitcad-cli mcp
# --connect`, jq). The ctest cli.design_write_guard plays the owner by
# writing its lock file; here the application holds the design:
#   1. MitCad opens a saved design outside projects and takes its lock file;
#      `mitcad-cli run x.json --open F --save F` is refused with the exit
#      status 6, the design's bytes and the lock file as they were.
#   2. The application adds a parameter (model_command add_parameter) and
#      saves with document_save: written, no question asked; the command
#      line is still refused after it.
#   3. A real outside change (mitcad-cli --force) while the window has
#      unsaved changes: the window's Save asks before it writes over it, so
#      live document_save is refused as a save that would ask something.
#   4. document_save with a new path (Save As) writes the agent's work there;
#      the window's document is that file (docs/mcp.md), its lock goes with
#      it: the new file is refused to the command line, the old one is free.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-write-guard-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own temporary folder, not under the build: the designs, the
# lock files and every answer of the bridge are small files, and a test node
# reaches the build over the network, where each waits whenever the file
# server does (mitcad#7477).
WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-design-write-guard.XXXXXX")
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
ALLOWED=$WORK/allowed
mkdir -p "$ALLOWED"
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery
# The lock of designs outside projects on (ui-test-lib.sh turns it off).
export MITCAD_DESIGN_LOCKS=1

DESIGN=$ALLOWED/part.mitcad
KEPT=$ALLOWED/kept.mitcad
lock_of() { printf '%s/.%s.mitcad-lock' "$(dirname "$1")" "$(basename "$1")"; }

cat > "$WORK/block.json" << 'EOF'
[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
  "corner": [0, 0], "length": 30, "width": 20, "height": 10, "operation": "new_body"}}]
EOF
"$CLI" run "$WORK/block.json" --save "$DESIGN" > "$WORK/cli.log" 2>&1 ||
  ui_fail "mitcad-cli did not make the design: $(cat "$WORK/cli.log")"

# cli_script <name>: a script that adds the parameter <name>.
cli_script() {
  jq -cn --arg name "$1" '[{cmd: "add_parameter", name: $name, value: "3 mm"}]' > "$WORK/$1.json"
  printf '%s' "$WORK/$1.json"
}

# cli_save <expected status> <design> <parameter> [--force]: mitcad-cli opens
# the design, adds the parameter and saves it over itself.
cli_save() {
  local expected=$1 design=$2 parameter=$3 status=0
  shift 3
  "$CLI" run "$(cli_script "$parameter")" --open "$design" --save "$design" "$@" > "$WORK/cli.log" 2>&1 ||
    status=$?
  [ "$status" = "$expected" ] ||
    ui_fail "mitcad-cli run --save $(basename "$design") $*: exit status $status, not $expected: $(cat "$WORK/cli.log")"
}

# owner <design>: the lock file as JSON without the time of the user's last
# action, which the running MitCad itself refreshes now and then.
owner() { jq -S 'del(.active)' "$(lock_of "$1")"; }

# wait_for <test> <path> <description>: up to 60 s until `test -<test> path`.
wait_for() {
  for _ in $(seq 1 300); do
    test "-$1" "$2" && return 0
    sleep 0.2
  done
  ui_fail "$3"
}

# wait_gone <path> <description>: up to 60 s until the path is gone.
wait_gone() {
  for _ in $(seq 1 300); do
    [ -e "$1" ] || return 0
    sleep 0.2
  done
  ui_fail "$2"
}

# ---------------------------------------------------------------------------
# The bridge: JSON-RPC lines through two FIFOs, as in
# tools/ui-mcp-files-camera-test.sh. mcp_tool leaves the tool's structured
# result in $WORK/result.json; expect checks a jq condition on it.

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
    # A notification (a method, no id) is not the answer.
    jq -e 'has("id") or (has("method") | not)' "$WORK/answer.json" > /dev/null || continue
    jq -e --argjson id "$MCP_ID" '.id == $id' "$WORK/answer.json" > /dev/null ||
      ui_fail "the answer has another request's id: $(head -c 2000 "$WORK/answer.json")"
    return 0
  done
}

# mcp_tool name arguments [true]: true when the tool must refuse (isError).
mcp_tool() {
  mcp_request tools/call "$(jq -cn --arg name "$1" --argjson arguments "$2" '{name: $name, arguments: $arguments}')"
  jq -e 'has("error") | not' "$WORK/answer.json" > /dev/null ||
    ui_fail "$1: protocol error: $(head -c 2000 "$WORK/answer.json")"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = "${3:-false}" ] ||
    ui_fail "$1 $2: unexpected result: $(head -c 2000 "$WORK/answer.json")"
  jq -c '.result.structuredContent' "$WORK/answer.json" > "$WORK/result.json"
}

# expect 'jq condition' description [--arg name value ...]: on the last result.
expect() {
  local condition=$1 description=$2
  shift 2
  jq -e "$@" "$condition" "$WORK/result.json" > /dev/null ||
    ui_fail "$description: $(head -c 2000 "$WORK/result.json")"
  echo "ok   $description"
}

# has_parameter <design> <name>: whether the design file defines it.
has_parameter() {
  jq -e --arg name "$2" '[.. | objects | select(.name? == $name)] | length > 0' "$1" > /dev/null
}

# ---------------------------------------------------------------------------

ui_start_display
ui_start_app --mcp-folder "$ALLOWED" --open "$DESIGN"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
wait_for s "$(lock_of "$DESIGN")" "MitCad wrote no lock file beside the design it opened"
jq -e '.format == "mitcad-design-lock"' "$(lock_of "$DESIGN")" > /dev/null ||
  ui_fail "the lock file beside the design is not MitCad's: $(cat "$(lock_of "$DESIGN")")"
echo "ok   MitCad holds the design: its lock file is beside it"

bridge_open
mcp_request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
  "clientInfo": {"name": "mitcad-design-write-guard", "version": "1"}}'
jq -e '.result.protocolVersion == "2025-11-25"' "$WORK/answer.json" > /dev/null || ui_fail "initialize failed"
mcp_send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
mcp_tool document_list '{}'
expect '.documents[0].path | endswith("/allowed/part.mitcad")' "the window's design is part.mitcad"
DOC=$(jq -r '.documents[0].document' "$WORK/result.json")

echo "--- 1. The command line is refused while MitCad has the design open"
cp "$DESIGN" "$WORK/before.mitcad"
owner "$DESIGN" > "$WORK/owner-before.json"
cli_save 6 "$DESIGN" cli_refused
grep -q "was not written" "$WORK/cli.log" && grep -q "open in MitCad on this computer" "$WORK/cli.log" ||
  ui_fail "the refusal does not say why: $(cat "$WORK/cli.log")"
cmp -s "$DESIGN" "$WORK/before.mitcad" || ui_fail "the refused write changed the design's bytes"
owner "$DESIGN" | cmp -s - "$WORK/owner-before.json" || ui_fail "the refused write changed the lock file"
echo "ok   run --open F --save F: exit status 6, the design and its lock file as they were"

echo "--- 2. The application saves its own change without a question"
mcp_tool model_command "$(jq -cn --arg d "$DOC" '{document: $d, command: {cmd: "add_parameter", name: "agent_saved",
  value: "2 mm"}}')"
mcp_tool document_save "$(jq -cn --arg d "$DOC" '{document: $d}')"
expect '.saved == true and (.path | endswith("/allowed/part.mitcad"))' "document_save writes the design, asking nothing"
has_parameter "$DESIGN" agent_saved || ui_fail "the saved design lacks the application's parameter"
cli_save 6 "$DESIGN" cli_after_save
echo "ok   after the application's save the command line is still refused"

echo "--- 3. A real outside change: the window's Save asks"
mcp_tool model_command "$(jq -cn --arg d "$DOC" '{document: $d, command: {cmd: "add_parameter", name: "agent_kept",
  value: "4 mm"}}')"
owner "$DESIGN" > "$WORK/owner-before.json"
cli_save 0 "$DESIGN" cli_forced --force
grep -q "warning:" "$WORK/cli.log" || ui_fail "--force wrote without a warning: $(cat "$WORK/cli.log")"
has_parameter "$DESIGN" cli_forced || ui_fail "--force did not write the design"
owner "$DESIGN" | cmp -s - "$WORK/owner-before.json" || ui_fail "--force changed the lock file"
echo "ok   --force wrote over the open design with a warning, the lock file as it was"
cp "$DESIGN" "$WORK/forced.mitcad"
mcp_tool document_save "$(jq -cn --arg d "$DOC" '{document: $d}')" true
expect '.error | contains("asked a question")' "document_save is refused: Save asks before it writes over the change"
cmp -s "$DESIGN" "$WORK/forced.mitcad" || ui_fail "the refused save wrote over the outside change"
echo "ok   the outside change stays as it is"

echo "--- 4. Save As keeps the agent's work in a new file"
mcp_tool document_save "$(jq -cn --arg d "$DOC" '{document: $d, path: "kept.mitcad"}')"
expect '.saved == true and (.path | endswith("/allowed/kept.mitcad"))' "document_save with a new path writes it"
has_parameter "$KEPT" agent_kept || ui_fail "kept.mitcad lacks the agent's unsaved parameter"
cmp -s "$DESIGN" "$WORK/forced.mitcad" || ui_fail "Save As changed the old file"
mcp_tool ui_state '{}'
expect '.modified == false and (.path | endswith("/allowed/kept.mitcad")) and .name == "kept.mitcad"' \
  "the window's design is the new file now"
mcp_tool document_list '{}'
expect '.documents[0].path | endswith("/allowed/kept.mitcad")' "document_list names the new file"
wait_for s "$(lock_of "$KEPT")" "MitCad wrote no lock file beside the file it saved as"
wait_gone "$(lock_of "$DESIGN")" "the old file's lock file stayed after Save As"
echo "ok   the lock went with the design to the new file"
cli_save 6 "$KEPT" cli_kept
cli_save 0 "$DESIGN" cli_free
has_parameter "$DESIGN" cli_free || ui_fail "the command line did not write the design MitCad let go"
echo "ok   the command line is refused the new file and writes the old one"

bridge_close
ui_crashed && ui_fail "the application crashed"
ui_finish "UI design write guard test"

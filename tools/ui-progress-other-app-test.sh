#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/JobDialogFocus.cpp app/framework/JobDialogFocus.hpp app/framework/DesignWindows.cpp
# check-all sources: app/MainWindowJobs.cpp app/framework/ComputeProgress.cpp app/MainWindowSketchEntry.cpp
# A job's progress dialog while the user types in another application
# (mitcad#8091, GitHub mitcad/Mitcad#2138), through the real UI on Xvfb, the
# actual MCP bridge (`mitcad-cli mcp --connect`) and another X client's window
# (xev), which writes down the keys it gets. MitCad's window is used, then the
# other window takes the keyboard:
#   1. An agent's model_render takes 4 s: the dialog shows, the keyboard stays
#      in the other window while it shows and after the job, and the letters
#      h, e and j typed then start no Hole, Extrude or Joint.
#   2. The same with model_command edit_feature.
#   3. A click into MitCad while such a dialog shows gives it the keyboard, as
#      it is modal to the window; Esc cancels the job.
#   4. The dialog of a batch of jobs (Edit Sketch) leaves the keyboard in the
#      other window as well, as it shows and as it closes.
# The dialog that takes the keyboard while MitCad is the active application is
# in ui-compute-test.sh. A window manager's own rules are not in this test.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-progress-other-app-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

for tool in jq xev; do
  command -v "$tool" > /dev/null || { echo "$tool is required (jq, x11-utils)"; exit 2; }
done
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-progress-other-app.XXXXXX") || exit 2
BRIDGE=""
XEV=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; [ -n "$XEV" ] && kill "$XEV" 2> /dev/null; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery
# "Window activated: ..." (ui_main_active, ui_key_ready).
export MITCAD_LOG_SHORTCUTS=1

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
jq -cn --arg r "$RECT" '[{cmd: "sketch.create"},
  {cmd: "sketch.add_rectangle", sketch: "F1", corner: [0, 0], width: 60, height: 40},
  {cmd: "add_feature", def: {type: "extrude", profiles: [{sketch: "F1", region: $r}],
    extent: {type: "distance", distance: 20}, operation: "new_body"}}]' > "$WORK/design.json"
"$CLI" run "$WORK/design.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; exit 1; }
# edit_feature's delay is in the evaluation, where a cancel ends it (part 3); a
# job's sleep comes after its work, when nothing is left to cancel.
export MITCAD_TEST_JOB_SLEEP_MS="model_render=4000,open sketch=2500"
export MITCAD_TEST_RECOMPUTE_DELAY_MS="edit_feature=4000"

# ---------------------------------------------------------------------------
# The bridge: JSON-RPC lines through two FIFOs (as ui-mcp-closed-call-test.sh).

MCP_ID=0
send() { printf '%s\n' "$1" >&7; }

# answer: reads the answer to the last request into answer.json.
answer() {
  local line
  while :; do
    IFS= read -r -t 60 -u 8 line || ui_fail "no answer to request $MCP_ID from the bridge: $(cat "$WORK/bridge.err")"
    [ -z "$line" ] && continue
    printf '%s\n' "$line" > "$WORK/answer.json"
    jq -e --argjson id "$MCP_ID" '.id == $id' "$WORK/answer.json" > /dev/null && return 0
  done
}

# request method params: a request, not waited for.
request() {
  MCP_ID=$((MCP_ID + 1))
  send "$(jq -cn --argjson id "$MCP_ID" --arg method "$1" --argjson params "$2" \
    '{jsonrpc: "2.0", id: $id, method: $method, params: $params}')"
}

# call name arguments: a tools/call, not waited for.
call() { request tools/call "$(jq -cn --arg name "$1" --argjson a "$2" '{name: $name, arguments: $a}')"; }

# succeeded: the answer to the last call is a result.
succeeded() {
  answer
  jq -e '(has("error") | not) and (.result.isError // false | not)' "$WORK/answer.json" > /dev/null ||
    ui_fail "unexpected answer: $(head -c 2000 "$WORK/answer.json")"
}

bridge_open() {
  mkfifo "$WORK/to-bridge" "$WORK/from-bridge"
  "$CLI" mcp --connect < "$WORK/to-bridge" > "$WORK/from-bridge" 2> "$WORK/bridge.err" &
  BRIDGE=$!
  exec 7> "$WORK/to-bridge"
  exec 8< "$WORK/from-bridge"
  request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
    "clientInfo": {"name": "mitcad-progress-other-app", "version": "1"}}'
  succeeded
  send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
  for _ in $(seq 1 120); do
    call document_list '{}'
    succeeded
    DOCUMENT=$(jq -r '.result.structuredContent.documents[0] | select(.editable and (.busy | not)) | .document' \
      "$WORK/answer.json")
    [ -n "$DOCUMENT" ] && return 0
    sleep 0.25
  done
  ui_fail "the design did not become editable: $(head -c 2000 "$WORK/answer.json")"
}

# ---------------------------------------------------------------------------
# The other application.

other_open() {
  stdbuf -oL xev -geometry 120x120+0+200 -event keyboard > "$WORK/xev.log" 2>&1 &
  XEV=$!
  for _ in $(seq 1 50); do
    OTHER=$(xdotool search --onlyvisible --name '^Event Tester$' 2> /dev/null | head -1)
    [ -n "$OTHER" ] && return 0
    sleep 0.1
  done
  ui_fail "the other application's window did not appear: $(cat "$WORK/xev.log")"
}

# other_focused: the other window gets the keyboard, and MitCad knows that no
# window of its own has it.
other_focused() {
  xdotool windowfocus --sync "$OTHER"
  for _ in $(seq 1 50); do
    ui_main_active || return 0
    sleep 0.1
  done
  ui_fail "MitCad's window stayed the active one"
}

# mitcad_used_then_other: the reporter's first two steps. The pointer then
# passes over MitCad's view, so that MitCad knows a time of the X server after
# that change: with an older one the server refuses it the keyboard anyway.
mitcad_used_then_other() {
  ui_key_ready
  ui_step "MitCad used: fit (F6)" ui_key F6
  other_focused
  xdotool mousemove $(ui_at 60 60)
  xdotool mousemove $(ui_at 62 62)
}

# other_kept description: the keyboard is in the other window, and since the
# mark no window of MitCad was active.
other_kept() {
  local focused
  focused=$(xdotool getwindowfocus 2> /dev/null)
  [ "$focused" = "$OTHER" ] || ui_fail "$1: the window $focused has the keyboard, not the other application's $OTHER"
  if grep -a '^Window activated: ' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    ui_fail "$1: a window of MitCad was active"
  fi
  echo "ok   $1"
}

# shown_quietly label: the job's dialog is on the screen for a second while
# the keyboard stays where it is.
shown_quietly() {
  ui_expect_new "Progress dialog shown: $1 (without the keys)" "the progress dialog of $1 shows without the keyboard" 10
  sleep 1 # nothing may happen
  xdotool search --onlyvisible --name '^Computing$' > /dev/null 2>&1 || ui_fail "no progress dialog on the screen"
  other_kept "the keyboard stays in the other window while the dialog of $1 shows"
}

# letters_typed: h, e and j reach the other window and start nothing.
letters_typed() {
  local had
  had=$(grep -c 'keysym 0x6a, j' "$WORK/xev.log")
  ui_key h e j
  for _ in $(seq 1 30); do
    [ "$(grep -c 'keysym 0x6a, j' "$WORK/xev.log")" -gt "$had" ] && break
    sleep 0.1
  done
  [ "$(grep -c 'keysym 0x6a, j' "$WORK/xev.log")" -gt "$had" ] || ui_fail "the letters did not reach the other window"
  ui_sync
  if grep -aE '^(Last command: |Panel (Hole|Extrude|Joint) )' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    ui_fail "the letters started a command in MitCad"
  fi
  echo "ok   h, e and j reach the other window and start no command"
}

# agent_job label tool arguments: the reporter's case with one call.
agent_job() {
  mitcad_used_then_other
  ui_mark
  call "$2" "$3"
  shown_quietly "$1"
  ui_expect_new "Computing $1 done in" "the job ended" 30
  succeeded
  ui_sync
  other_kept "the keyboard is in the other window after the job"
  letters_typed
}

# edit_call distance: edit_feature of the block's extrusion.
edit_call() {
  jq -cn --arg r "$RECT" --argjson d "$1" '{command: {cmd: "edit_feature", uid: "F2", def: {type: "extrude",
    profiles: [{sketch: "F1", region: $r}], extent: {type: "distance", distance: $d}, operation: "new_body"}}}'
}

ui_start_display
ui_open_in_current_window
ui_start_app --no-native-dialogs --mcp-folder "$WORK" --open "$WORK/design.mitcad"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
other_open
bridge_open

echo "--- 1. An agent's model_render while the user types elsewhere"
agent_job model_render model_render \
  "$(jq -cn --arg d "$DOCUMENT" '{document: $d, view: "iso", size: [320, 240]}')"

echo "--- 2. An agent's edit_feature"
agent_job edit_feature model_command "$(edit_call 25)"

echo "--- 3. A click into MitCad while the dialog shows"
mitcad_used_then_other
ui_mark
call model_command "$(edit_call 30)"
shown_quietly edit_feature
xdotool mousemove $(ui_at 80 75) click 1
DIALOG=$(xdotool search --onlyvisible --name '^Computing$' 2> /dev/null | head -1)
for _ in $(seq 1 20); do
  [ "$(xdotool getwindowfocus 2> /dev/null)" = "$DIALOG" ] && break
  sleep 0.1
done
[ "$(xdotool getwindowfocus 2> /dev/null)" = "$DIALOG" ] || ui_fail "the click did not give the dialog the keyboard"
echo "ok   the dialog is modal to the window: a click into it gives the dialog the keyboard"
ui_key Escape
ui_expect_new "Computing edit_feature cancelled after" "Esc cancels the job" 10
answer

echo "--- 4. The dialog of a batch of jobs"
for attempt in 1 2; do
  ui_key_ready
  sleep 0.6 # not a double-click with the click before
  ui_mark
  ui_double_click_logged "Timeline Sketch1"
  xdotool windowfocus --sync "$OTHER"
  for _ in $(seq 1 30); do
    grep -qF "Progress dialog shown: open sketch" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && break 2
    sleep 0.1
  done
  echo "note: no progress after the double-click (attempt $attempt)"
done
shown_quietly "open sketch"
ui_expect_new "Progress dialog of the batch closed after" "the batch ended" 30
ui_expect_new "Editing sketch F1 (Sketch1)" "the sketch is open"
ui_sync
other_kept "the keyboard is in the other window after the batch"

ui_crashed && ui_fail "MitCad ended"
exec 7>&-
wait "$BRIDGE" || ui_fail "the bridge ended with an error: $(cat "$WORK/bridge.err")"
BRIDGE=""
exec 8<&-
ui_stop_app
ui_finish "a progress dialog leaves the keyboard in another application"

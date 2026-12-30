#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent/MainWindowChat.cpp app/drawings/MainWindowDrawings.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/MainWindowRender.cpp app/MainWindowDocks.cpp app/MainWindowStart.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/chat-workspaces-floating.mitcad-ui tools/ui-scripts/chat-workspaces-docked.mitcad-ui
# check-all sources: tools/ui-scripts/chat-workspaces.json
# Chat in the Drawing and Render workspaces (mitcad#3645, GitHub
# mitcad/Mitcad#1239) through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/chat-workspaces.json: a block and a drawing with a base
# view):
#   - Floating (tools/ui-scripts/chat-workspaces-floating.mitcad-ui): the
#     top bar's Chat and Ctrl+Shift+L show and hide the Chat card in a
#     drawing and in Render, the card and the button's check agreeing; the
#     drawing's column ends left of the card and Render's Settings card
#     stands left of it (checked here from the "Floating cards" lines); the
#     last show or hide holds across Design, Drawing and Render.
#   - Docked (tools/ui-scripts/chat-workspaces-docked.mitcad-ui): the same
#     with the Chat dock, its close button and View › Panels › Chat, and
#     Restore Default Layout during Render keeping it.
# Cycles renders on the processor (as ui-render-workspace-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-chat-workspaces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-chat-workspaces.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_RENDER_SAMPLES=4
mkdir -p "$UI_CONFIG/Mitcad"
printf '[render]\ndevice=cpu\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
"$cli" run "$here/ui-scripts/chat-workspaces.json" --save "$work/chat-workspaces.mitcad" || exit 1
ui_start_display

# run_layout <floating|docked>: its script on the design.
run_layout() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/chat-workspaces-$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/chat-workspaces.mitcad"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the chat workspaces driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" ||
    { ui_fail "the chat workspaces driver failed ($1): $(grep -E 'TestDriver|^Chat ' "$UI_LOG" | tail -10)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Chat in Drawing and Render ($1)"
}

run_layout floating
ui_expect_log 'Render workspace opened' 'Render opened (floating)'
# Render's Settings card left of Chat in the wide window. The shared
# script checks the card rectangles directly at narrow widths.
places=$(grep -E '^Floating cards: window 1280x.*renderSettingsPanel ' "$UI_LOG" | grep -E '; chatCard ' |
  sed -E 's/.*renderSettingsPanel (-?[0-9]+),-?[0-9]+ ([0-9]+)x[0-9]+.*/\1 \2 &/' |
  sed -E 's/^(-?[0-9]+ [0-9]+) .*; chatCard (-?[0-9]+),.*/\1 \2/')
if [ -z "$places" ]; then
  ui_fail 'no Floating cards line with both the Render Settings card and the Chat card'
else
  bad=$(awk '$1 + $2 > $3' <<< "$places" | head -1)
  if [ -n "$bad" ]; then
    ui_fail "the Render Settings card reaches under the Chat card (settings x, width, chat x: $bad)"
  else
    echo "ok   the Render Settings card stands left of the Chat card ($(tail -1 <<< "$places"))"
  fi
fi
ui_expect_log 'Drawing column ends at ' 'the drawing logged its column end (floating)'

if ui_layout_part docked; then
  run_layout docked
  ui_expect_log 'Dock state: the default arrangement restored: ' 'Restore Default Layout during Render (docked)'
fi
ui_finish 'UI chat in Drawing and Render'

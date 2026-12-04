#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent/MainWindowChat.cpp app/framework/GlassCard.cpp app/framework/GlassCard.hpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/FloatingLayout.hpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/chat-width.mitcad-ui
# The Floating Chat card's width (mitcad#3197, GitHub mitcad/Mitcad#947)
# through the real UI, the input script tools/ui-scripts/chat-width.mitcad-ui:
# the card's left edge dragged left widens it and dragged right narrows it,
# the card's right edge staying where it was; a drag stops at the least width
# (280 px, the message field and its buttons) and, in a narrow window, at two
# thirds of the view less its margins; the width is remembered and comes back
# after a restart.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-chat-width-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/chat-width.mitcad-ui
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf

ui_start_display

# run_app <what>: the app in the Floating layout running the script.
run_app() {
  ui_start_app --ui=qt --no-mcp --chrome=floating
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the chat width driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" ||
    { ui_fail "the chat width driver failed ($1): $(grep -E 'TestDriver|^Chat card' "$UI_LOG" | tail -8)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the Chat card's left edge ($1)"
}

run_app 'first run'
ui_expect_log 'Chat card width 440 remembered' 'dragged left, the card widens'
ui_expect_log 'Chat card width 380 remembered' 'dragged right, the card narrows'
ui_expect_log 'Chat card width 280 remembered' 'the card stops at its least width'

# chat_places: the card's places, "<window width> <x> <width>" of each
# "Floating cards" line that has the card.
chat_places() {
  grep -E '^Floating cards: .*chatCard ' "$UI_LOG" |
    sed -E 's/^Floating cards: window ([0-9]+)x[0-9]+,.*chatCard (-?[0-9]+),-?[0-9]+ ([0-9]+)x.*/\1 \2 \3/'
}
places=$(chat_places)
[ -n "$places" ] || ui_fail 'no Floating cards line with the Chat card'
# Its right edge stays where it is while its width changes: one right edge
# in the first (wide) window.
first=$(head -1 <<< "$places" | cut -d' ' -f1)
wide=$(awk -v w="$first" '$1 == w { print $2 + $3 }' <<< "$places" | sort -u)
widths=$(awk -v w="$first" '$1 == w { print $3 }' <<< "$places" | sort -u | tr '\n' ' ')
if [ -z "$wide" ] || [ "$(wc -l <<< "$wide")" -ne 1 ]; then
  ui_fail "the Chat card's right edge moved as its width changed (right edges: $(tr '\n' ' ' <<< "$wide"), widths $widths)"
else
  echo "ok   the Chat card's right edge stays at $wide (widths $widths)"
fi
# In the narrow window: at least 280 px and at most two thirds of the
# window less the margins.
narrow=$(awk -v w="$first" '$1 < w' <<< "$places" | tail -1)
if [ -z "$narrow" ]; then
  ui_fail 'no place of the Chat card in the narrow window'
else
  read -r window _ width <<< "$narrow"
  most=$(((window - 24) * 2 / 3))
  if [ "$width" -lt 280 ] || [ "$width" -gt "$most" ]; then
    ui_fail "the Chat card is $width px wide in a $window px window (280 to $most px)"
  elif [ "$width" -lt $((most - 40)) ]; then
    ui_fail "the Chat card dragged far left is only $width px wide in a $window px window (up to $most px)"
  else
    echo "ok   the Chat card is bounded to $width px in a $window px window"
  fi
fi
remembered=$(sed -nE 's/^Chat card width ([0-9]+) remembered$/\1/p' "$UI_LOG" | tail -1)
grep -q "^cardWidth=$remembered\$" "$CONF" || ui_fail "chat/cardWidth $remembered not saved"

# A restart: the remembered width comes back.
export MITCAD_TEST_INPUT=$here/ui-scripts/chat-width-restart.mitcad-ui
run_app 'restart'
ui_expect_log "Chat card width $remembered (remembered)" 'the width is read back after a restart'
again=$(chat_places | tail -1 | cut -d' ' -f3)
if [ "$again" != "$remembered" ]; then
  ui_fail "after a restart the Chat card is ${again:-not} px wide, not $remembered px"
else
  echo "ok   after a restart the Chat card is $again px wide again"
fi
ui_finish 'UI chat width test'

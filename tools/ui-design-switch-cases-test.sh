#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/OpenDesignsPopup.cpp app/OpenDesignsPopup.hpp
# check-all sources: app/framework/DesignSwitch.cpp app/framework/DesignSwitch.hpp app/files/MainWindowDesignSwitch.cpp
# check-all sources: app/WindowManager.cpp app/agent/ChatPanel.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: app/framework/TestDriverDocuments.cpp app/tests/chat_test_agent.cpp tools/cli
# check-all sources: tools/ui-scripts/design-switch-cases.mitcad-ui tools/ui-scripts/open-designs-list.json
# The design switch's cases that mitcad#4515 implemented without a test
# (mitcad#4641), through the real UI: seven saved designs "Overflow test
# design D05" and "D15" … "D20" opened in one window of 1280 x 800,
# Floating, Ctrl+Tab in recently used order
# (tools/ui-scripts/design-switch-cases.mitcad-ui):
#   1. A text field: text typed and partly selected in the chat panel's
#      message field; Ctrl+Tab switches and back, the text and its selection
#      unchanged; a held switch canceled with Esc gives the keyboard back to
#      the field. (A command panel's field: tools/ui-design-switch-edit-test.sh.)
#   2. A design closed while the held switch's list is open leaves it at
#      once, and so it does from the open designs' list.
#   3. Another MitCad window activated while Ctrl is held with the list
#      open ends the switch without a change; the later Ctrl release does
#      nothing.
#   4. Ctrl+W closes the shown design with the switch's commands installed.
#   5. Two designs called "Bracket" from different folders show their
#      folders in the open designs' list.
# Ctrl+W with Ctrl+Tab removed from Next Design: tools/ui-design-switch-keys-test.sh.
# More tabs than the window holds: tools/ui-open-designs-list-test.sh.
#
# The chat's message field shows only with a ready agent: the scripted test
# agent (test_chat_agent) is installed as a signed-in Claude Code, as
# tools/ui-chat-test.py does.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-switch-cases-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
chat_agent=${UI_CHAT_AGENT:-$(dirname "$UI_APP")/test_chat_agent}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-design-switch-cases.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
[ -x "$chat_agent" ] || { echo "FAIL: the chat's test agent is missing: build the test_chat_agent target"; exit 1; }
"$cli" run "$here/ui-scripts/open-designs-list.json" --save "$work/Overflow test design D05.mitcad" \
  > "$work/setup.log" 2>&1 || { cat "$work/setup.log" >&2; exit 1; }
for number in $(seq 15 20); do
  cp "$work/Overflow test design D05.mitcad" "$work/Overflow test design D$number.mitcad"
done
mkdir -p "$work/left" "$work/right" "$work/designs" "$work/clients"
cp "$work/Overflow test design D05.mitcad" "$work/left/Bracket.mitcad"
cp "$work/Overflow test design D05.mitcad" "$work/right/Bracket.mitcad"
# The scripted chat agent, signed in.
cp "$chat_agent" "$work/clients/claude"
chmod 755 "$work/clients/claude"
: > "$work/claude-signed-in"
unset ANTHROPIC_API_KEY
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_ASSISTANT_EXECUTABLES=$work/clients MITCAD_ASSISTANT_TEST_WORK=$work
export MITCAD_CHAT_DIR=$work/chat-history MITCAD_CHAT_AGENT_DIR=$work/chat-agent
export MITCAD_MCP_DISCOVERY_DIR=$work/mcp-discovery
export MITCAD_TEST_WORK=$work
conf=$UI_CONFIG/Mitcad/Mitcad.conf
mkdir -p "$UI_CONFIG/Mitcad"

# Ctrl+Tab in recently used order (Preferences > General > Ctrl+Tab
# switches), as a new settings profile starts.
printf '[documents]\ndesignSwitchOrder=recent\n' > "$conf"
export MITCAD_TEST_INPUT=$here/ui-scripts/design-switch-cases.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-recovery --chrome=floating --mcp-folder "$work/designs" \
  --open "$work/Overflow test design D05.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the driver timed out'
wait "$UI_RUNNER" || ui_fail 'MitCad failed'
UI_RUNNER=""
grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail 'a failed driver step'
ui_expect_log 'TestDriver: done' 'a text field, a close while listed, another window, Ctrl+W and the same names'
ui_expect_log 'Ctrl+Tab switches: kept recent' 'Ctrl+Tab switches in recently used order'
ui_finish 'UI design switch: a text field, closes, other windows, Ctrl+W and the same names'

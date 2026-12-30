#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowComments.cpp app/framework/WrappingButtonBox.cpp app/framework/WrappingButtonBox.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/agent/MainWindowAgentContent.cpp
# check-all sources: tools/ui-scripts/add-comment-share.mitcad-ui tools/ui-scripts/add-comment-share-wide.mitcad-ui
# check-all sources: tools/ui-scripts/add-comment-share.json
# Add Comment's hint without a text and its OK and Share with AI beside OK
# and Cancel (mitcad#7113) through the real UI, in the Docked and the Floating
# layout, light and dark: the shared input script
# tools/ui-scripts/add-comment-share.mitcad-ui on a box. The three buttons are
# whole at the panel's own width (the Floating card's is narrow: the third
# button has a line of its own), and on one line in a wide Docked panel
# (add-comment-share-wide.mitcad-ui). Its own keys, and an approval that cannot
# be saved: the message stays. What an agent tries on the button is in
# tools/ui-agent-content-test.py. With MITCAD_UI_LOG_DIR the pictures are kept
# there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-add-comment-share-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-add-comment-share.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/add-comment-share.json" --save "$work/box.mitcad" || exit 1
ui_start_display

# run_layout docked|floating [script...]: the scripts one after another in
# one start in that layout.
run_layout() {
  local chrome=$1 picture
  shift
  echo "--- $chrome"
  export MITCAD_TEST_WORK=$work/$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  export MITCAD_AGENT_APPROVALS=$MITCAD_TEST_WORK/approvals.json
  cat "$@" > "$work/$chrome.mitcad-ui"
  export MITCAD_TEST_INPUT=$work/$chrome.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/box.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    # The script asks for approvals that cannot be saved: a folder in the
    # place of their file.
    if [ -e "$MITCAD_TEST_WORK/block" ] && [ ! -e "$MITCAD_TEST_WORK/blocked" ]; then
      rm -f -- "$MITCAD_AGENT_APPROVALS"
      mkdir "$MITCAD_AGENT_APPROVALS"
      : > "$MITCAD_TEST_WORK/blocked"
    fi
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: the hint, the three buttons and its keys, comments shared, one that waits, one not saved"
  grep -E '^Panel Add Comment third button at ' "$UI_LOG" | tail -1
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    for picture in "$MITCAD_TEST_WORK"/*.png; do
      cp "$picture" "$MITCAD_UI_LOG_DIR/$chrome-$(basename "$picture")"
    done
  fi
}

if ui_layout_part docked; then
  run_layout docked "$here/ui-scripts/add-comment-share.mitcad-ui" "$here/ui-scripts/add-comment-share-wide.mitcad-ui"
fi
run_layout floating "$here/ui-scripts/add-comment-share.mitcad-ui"
grep -Eq '^Panel Add Comment third button at [0-9]+,[0-9]+, on its own line$' "$UI_LOG" ||
  ui_fail "floating: the third button has no line of its own in the narrow card"
echo "ok   floating: the third button on a line of its own"
grep '^Message band full: ' "$UI_LOG" | tail -1 | grep -q '^Message band full: error Could not save the approval: ' ||
  ui_fail "floating: another message took the place of the approval that was not saved"
echo "ok   floating: the approval that was not saved is still said"
ui_finish "UI Add Comment's OK and Share with AI"

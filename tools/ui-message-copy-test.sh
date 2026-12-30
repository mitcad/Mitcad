#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MessageMenu.cpp app/framework/MessageText.cpp app/framework/MessageBand.cpp
# check-all sources: app/framework/MessageLog.cpp app/MainWindowMessageMenu.cpp app/MainWindow.cpp
# check-all sources: app/files/MainWindowLinks.cpp app/files/LinkLines.cpp tools/cli
# check-all sources: tools/ui-scripts/message-copy.mitcad-ui tools/ui-scripts/message-copy-docked.mitcad-ui
# check-all sources: tools/ui-scripts/linked-design-part.json tools/ui-scripts/linked-design-holder.json
# Messages copied and read whole (mitcad#7827, GitHub mitcad/Mitcad#2081)
# through the real UI, on a design whose linked file is gone: Copy Message
# and Copy File Path in the message band (Floating) and on the status line
# (Docked), and in Message History the same with Copy All Messages, Ctrl+C on
# the current row and a long row unfolded and folded (the steps are
# tools/ui-scripts/message-copy.mitcad-ui and message-copy-docked.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-message-copy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-message-copy.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/linked-design-part.json" --save "$work/part.mitcad" || exit 1
(cd "$work" && "$cli" run "$here/ui-scripts/linked-design-holder.json" --save "$work/holder.mitcad") || exit 1
# The linked file gone from its place.
mv -f "$work/part.mitcad" "$work/moved.mitcad"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  script=message-copy
  [ "$layout" = docked ] && script=message-copy-docked
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$layout" --open "$work/holder.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: message copy driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$layout: messages and a missing file's path copied whole"
done
ui_finish 'UI message copy'

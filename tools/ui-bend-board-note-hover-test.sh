#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/NoteRow.cpp app/framework/CommandPanel.cpp
# check-all sources: app/commands/BendBoardCommands.cpp app/framework/DocumentSession.cpp app/framework/TestDriverPointer.cpp
# check-all sources: tools/ui-scripts/bend-board-note-hover.mitcad-ui tools/ui-scripts/bend-board-note-hover.json tools/cli
# The pointer over a command panel's note while the panel's preview computes
# (mitcad#8087, GitHub mitcad/Mitcad#2134): the input script
# tools/ui-scripts/bend-board-note-hover.mitcad-ui on the reported board
# (tools/ui-scripts/bend-board-note-hover.json). Bend Board's result names its
# Kerf Cuts, which read the busy document and ended the application. The
# hover waits, the preview completes and is accepted, and another is
# cancelled with the pointer on the note. The highlights of a table's lines
# are tools/ui-simulate-loads-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-bend-board-note-hover-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-bend-board-note-hover
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/bend-board-note-hover.mitcad-ui
"$CLI" run "$here/ui-scripts/bend-board-note-hover.json" --save "$WORK/board.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/board.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the note hover driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the note hover driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'a note hovered while the preview computes waits, and OK and Cancel work'
ui_finish "UI Bend Board note hovered while its preview computes"

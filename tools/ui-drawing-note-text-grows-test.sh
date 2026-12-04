#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/AnnotationDialogs.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-note-text-grows.mitcad-ui tools/ui-scripts/drawing-note-text-grows.json
# The Note dialog's Text field grows with the dialog (mitcad#3364, GitHub
# #1130): the shared input script tools/ui-scripts/drawing-note-text-grows.mitcad-ui
# (also run by tools/ui-macos-drawing-note-text-grows-test.sh) on a drawing
# with a text of eight lines that mitcad-cli makes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-note-text-grows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-note-text-grows.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-note-text-grows.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-note-text-grows.json" --save "$work/note.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/note.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Note dialog driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the Note dialog's Text field grows with it"
ui_finish 'UI Note dialog text grows'

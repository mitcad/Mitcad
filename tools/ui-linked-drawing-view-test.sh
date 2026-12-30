#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/MainWindowDrawings.cpp app/drawings/DrawingWorkspace.cpp app/files/MainWindowLinks.cpp
# check-all sources: core/model-api/src/drawing_linked.rs core/model/src/document/drawing_book.rs
# check-all sources: tools/ui-scripts/linked-drawing-view.mitcad-ui tools/ui-scripts/linked-drawing-view-brace.json tools/ui-scripts/linked-drawing-view-main.json
# Insert Drawing View… (mitcad#3661) through the real UI on an assembly
# that links brace.mitcad, whose drawing Brace has a front view: the view
# is placed on the assembly's sheet as a live linked view, selected with
# its panel; Edit in Source Drawing opens brace.mitcad with that view
# selected in Brace, and saving it there draws the assembly's sheet again;
# Brace's model space view is offered and named by its number (mitcad#6105).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-linked-drawing-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-linked-drawing-view.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/linked-drawing-view-brace.json" --save "$work/brace.mitcad" || exit 1
# The assembly made in the linked design's folder: its link is brace.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/linked-drawing-view-main.json" --save "$work/main.mitcad") || exit 1

ui_start_display

echo "--- A view of brace's drawing placed, opened in its source and refreshed"
export MITCAD_TEST_INPUT=$here/ui-scripts/linked-drawing-view.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/main.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'Insert Drawing View and Edit in Source Drawing'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' 'Insert Drawing View and Edit in Source Drawing'

ui_finish 'UI linked drawing view'

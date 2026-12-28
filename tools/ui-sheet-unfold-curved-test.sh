#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-unfold-curved.mitcad-ui tools/ui-scripts/sheet-unfold-curved.json
# Unfold and Refold of a curved sheet panel (mitcad#3393) through the real
# UI, in the Floating and the Docked layout, the shared input script
# tools/ui-scripts/sheet-unfold-curved.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-unfold-curved.json): a quarter tube
# converted to sheet metal, its curved face picked as Unfold's Fixed Face
# with no bends and laid flat, the Unfold edited from the timeline loading
# its pick, and a Refold folding the face back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-unfold-curved-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-unfold-curved.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-unfold-curved.mitcad-ui
design=$work/sheet-unfold-curved.mitcad
"$cli" run "$here/ui-scripts/sheet-unfold-curved.json" --save "$design" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet unfold curved driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  # Each start logs afresh: this layout's run, checked before the next.
  ui_expect_log "Chrome: $layout" "the $layout layout"
  ui_expect_log 'Preview Unfold: ok' "$layout: the curved face with no bends previewed laid flat"
  ui_expect_log 'Added Unfold as F5' "$layout: the Unfold was added"
  ui_expect_log 'Editing F5 with Unfold' "$layout: the Unfold was edited, its Fixed Face loaded"
  ui_expect_log 'Added Refold as F6' "$layout: the Refold was added"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
done
ui_finish 'UI sheet unfold curved'

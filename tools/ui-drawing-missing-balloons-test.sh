#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations core/model-api/src/drawing_tables.rs
# check-all sources: tools/ui-scripts/drawing-missing-balloons.mitcad-ui tools/ui-scripts/drawing-missing-balloons.json
# A Bill of Materials' missing balloons (mitcad#3646, GitHub
# mitcad/Mitcad#1240) through the real UI, the input script
# tools/ui-scripts/drawing-missing-balloons.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-missing-balloons.json: a list
# placed with its balloons, then a component added whose row has none), run
# twice: in the Docked layout and in the Floating one. The list's context
# menu has Add Missing Balloons, which puts one balloon on the row without
# one in one undo step and says so in the status bar; a second time it adds
# none; undo and redo take the new balloon away and back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-missing-balloons-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-missing-balloons.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-missing-balloons.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-missing-balloons.json" --save "$work/balloons.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/balloons.mitcad" "$work/balloons-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/balloons-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "missing balloons driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Context menu: Save Format to Template | Apply Template Format (disabled) | Add Missing Balloons | Hide | Delete' "$layout: the list's menu"
  ui_expect_log 'Drawing missing balloons of 1: added 4; unfilled none' "$layout: one balloon for the row without one"
  ui_expect_log 'Drawing missing balloons of 1: added none; unfilled none' "$layout: none a second time"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish 'UI drawing missing balloons'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-panel-values.mitcad-ui tools/cli/tests/drawing_hollow_hidden_runs.json
# The drawing panel shows its values whole at its least width (mitcad#5501,
# follow-up of mitcad#3732's look review: the sheet's Drawing settings showed
# their drop-downs two letters wide, The Design's as "The De" and New
# Sections Only Along the Line cut). The input script
# tools/ui-scripts/drawing-panel-values.mitcad-ui on the hollow rounded part
# that mitcad-cli makes from tools/cli/tests/drawing_hollow_hidden_runs.json:
# the sheet's panel with its Drawing settings open, the front view's and the
# section's, each at the panel's least width, 230 px (its edge dragged there;
# its default may be wider), with no label, text or
# drop-down narrower than its whole text or longest choice ("Drawing panel
# cut values: none"). Once in the Floating layout and once in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-panel-values-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-panel-values.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-panel-values.mitcad-ui
ui_start_display

# values NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
values() {
  local name=$1
  shift
  echo "=== Drawing panel values, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/cli/tests/drawing_hollow_hidden_runs.json" --save "$files/hollow.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli made no part"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/hollow.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the drawing panel values driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E '^Drawing panel (cut values|width)' "$UI_LOG" | tail -5 >&2; cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing panel width 230' "$name: the panel at its least width"
  ui_expect_log 'Drawing panel cut values: none' "$name: every value of the panel whole"
  ui_expect_log 'TestDriver: done' "$name: the sheet's, the front view's and the section's panels showed their values whole"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  values "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  values "Docked" --chrome=docked
fi
ui_finish 'UI drawing panel values'

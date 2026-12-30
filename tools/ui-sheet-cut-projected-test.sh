#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/sheet_cut.rs core/model/src/sheet/rederive_projected.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-cut-projected.mitcad-ui tools/ui-scripts/sheet-cut-projected.json
# Sheet Cut, Type Projected (mitcad#6262, GitHub #1885) through the real UI
# in the Floating and the Docked layout, the input script
# tools/ui-scripts/sheet-cut-projected.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-cut-projected.json): a slot sketched above a
# bent sheet, the sheet picked, a projection that meets nothing refused in
# words, Flip, Projected Onto Middle, OK; the cut opened for an edit in its
# own type with its values, put onto the back, and opened again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cut-projected-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-cut-projected.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cut-projected.mitcad-ui
ui_start_display

# projected NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
projected() {
  local name=$1
  shift
  echo "=== Sheet Cut projected, $name"
  local files=$work/$name
  mkdir -p "$files"
  "$cli" run "$here/ui-scripts/sheet-cut-projected.json" --save "$files/sheet-cut-projected.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/sheet-cut-projected.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the projected sheet cut driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added Sheet Cut as F7' "$name: the slot projected onto the sheet's middle and cut"
  ui_expect_log 'Edited F7' "$name: the cut put onto the back"
  ui_expect_log 'TestDriver: done' "$name: a projected cut added, edited and opened again"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  projected "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  projected "Docked" --chrome=docked
fi
ui_finish 'UI sheet cut projected'

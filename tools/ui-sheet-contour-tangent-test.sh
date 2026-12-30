#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model/src/features tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-tangent.mitcad-ui tools/ui-scripts/sheet-contour-tangent.json
# Contour Flange's Measured, Lines and Position (mitcad#7307, GitHub
# mitcad/Mitcad#1996) through the real UI in the Floating and the Docked
# layout: the input script tools/ui-scripts/sheet-contour-tangent.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/sheet-contour-tangent.json).
# The reported section by Tangent Length shows its straights 40, 30 and 30
# on the preview; one line's own reading; the feature edited loads both and
# switches back; a contour flange on an edge, made before, is switched and
# given a Position. Both layouts, as the panel's rows differ in them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-tangent-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-tangent.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-tangent.mitcad-ui
design=$work/sheet-contour-tangent.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-tangent.json" --save "$design" || exit 1
ui_start_display

# tangent NAME [app arguments]: the script's steps in one layout.
tangent() {
  local name=$1
  shift
  echo "=== Contour Flange by Tangent Length, $name"
  ui_start_app --ui=qt --no-mcp --open "$design" "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Tangent Length driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'measured tangent, 1 own line' "$name: a section by Tangent Length with one line of its own"
  ui_expect_log 'Edited F5' "$name: a contour flange on an edge switched and positioned"
  ui_expect_log 'TestDriver: done' "$name: the straights shown, both features edited"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  tangent "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  tangent "Docked" --chrome=docked
fi
ui_finish 'UI sheet contour tangent length'

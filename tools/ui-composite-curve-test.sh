#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CreateCommands.cpp
# check-all sources: app/resources/layout/default.json tools/ui-scripts/composite-curve.mitcad-ui
# check-all sources: core/model/src/features/composite_curve.rs tools/ui-scripts/composite-curve.json
# Composite Curve (mitcad#3866, GitHub mitcad/Mitcad#1327) through the real
# UI, the input script tools/ui-scripts/composite-curve.mitcad-ui, once in
# the Floating and once in the Docked layout, on two boxes side by side that
# mitcad-cli makes: their top front edges picked one after the other, the
# preview's result line with the chain's length and that it is open, OK.
# Then (mitcad#4169) one open edge of a one-face surface beside them picked
# with a box edge: it builds, reopens with the same pick and follows the
# surface's sketch when that changes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-composite-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-composite-curve.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/composite-curve.mitcad-ui
"$cli" run "$here/ui-scripts/composite-curve.json" --save "$work/boxes.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/boxes.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Composite Curve driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the Composite Curve driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Composite Curve ($layout)"
  ui_expect_log 'Panel Composite Curve note: Length 50 mm' "the chain of both edges ($layout)"
  ui_expect_log 'Panel Composite Curve note: Length 60 mm' "the open edge following its surface ($layout)"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI Composite Curve'

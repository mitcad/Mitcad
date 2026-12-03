#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/Command.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/surface-revolve-free-edge.mitcad-ui tools/ui-scripts/surface-revolve-free-edge.json
# check-all sources: tools/ui-scripts/surface-revolve-free-edge-reopen.mitcad-ui tools/ui-scripts/surface-revolve-free-edge-check.json
# Surface Revolve's and Surface Helix's Axis take a straight free edge of a
# surface body (mitcad#2889): the shared input scripts of
# tools/ui-surface-revolve-free-edge-test.sh in the Qt frontend
# (surface-revolve-free-edge.mitcad-ui, then
# surface-revolve-free-edge-reopen.mitcad-ui on the saved design), each
# saved design checked with surface-revolve-free-edge-check.json.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-surface-revolve-free-edge-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/surface-revolve-free-edge.mitcad
"$cli" run "$here/ui-scripts/surface-revolve-free-edge.json" --save "$design" || exit 1
for phase in surface-revolve-free-edge surface-revolve-free-edge-reopen; do
  MITCAD_TEST_INPUT=$here/ui-scripts/$phase.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$phase" --ui=qt --no-recovery --no-mcp --open "$design"
  ui_expect_log '^TestDriver: done' "$phase: the shared steps"
  ui_expect_no_log 'TestDriver: FAIL' "$phase: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
  if "$cli" run "$here/ui-scripts/surface-revolve-free-edge-check.json" --open "$design" \
    > "$UI_OUT/$phase-check.log" 2>&1; then
    ui_pass "$phase: the saved design rebuilds"
  else
    cat "$UI_OUT/$phase-check.log" >&2
    ui_fail "$phase: the saved design rebuilds"
    exit 1
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Surface Revolve and Surface Helix about a free edge, saved, opened again and edited'

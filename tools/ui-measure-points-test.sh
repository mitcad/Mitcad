#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp app/commands/MeasureHistoryView.cpp
# check-all sources: core/model-api/src/analysis.rs tools/cli
# check-all sources: tools/ui-scripts/measure-points.mitcad-ui tools/ui-scripts/measure-points.json
# Measure's Distance between two fixed points (mitcad#3611) through the
# real UI: the shared input script tools/ui-scripts/measure-points.mitcad-ui
# (also run by tools/ui-windows-measure-points-test.ps1 and
# tools/ui-macos-measure-points-test.sh) on the block and sketch points
# mitcad-cli makes of tools/ui-scripts/measure-points.json. Two body
# vertices, a vertex and a sketch point and two sketch points read
# Distance in the panel, the History and its copies; a vertex and an edge
# keep Minimum distance.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-measure-points.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-points.mitcad-ui
"$cli" run "$here/ui-scripts/measure-points.json" --save "$work/points.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/points.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'measure points driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'two fixed points read Distance, a point and an edge Minimum distance'
ui_finish 'UI Measure between points'

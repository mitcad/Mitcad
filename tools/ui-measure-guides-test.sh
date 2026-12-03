#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/ResultRows.cpp app/framework/CommandSession.cpp app/framework/NoticePlaces.cpp app/MainWindowNoticeHover.cpp app/OcctViewer.cpp core/model-api/src/analysis.rs tools/cli
# check-all sources: app/view/MeasurementWire.cpp app/view/MeasurementWire.hpp
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-measure-guides.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-guides.mitcad-ui
"$cli" run "$here/cli/tests/measure_guides.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Measure guides driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the minimum and the axis distance drawn apart, each row painting its segment'
ui_finish 'UI Measure guides'

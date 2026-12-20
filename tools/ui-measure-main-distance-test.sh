#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/MeasureReadout.cpp app/framework/CommandPanel.cpp app/framework/CommandSessionScript.cpp core/model-api/src/analysis.rs core/model-api/src/measure_axes.rs core/model/src/measure_axes.rs core/model/src/features/measured_parameter.rs tools/cli
# Measure's Main Distance (mitcad#5531, GitHub mitcad/Mitcad#1761): two
# parallel holes' walls measured with Minimum, Axis and Maximum as the main
# distance, and a pair without an axis distance without the choice; what
# each step expects is in tools/ui-scripts/measure-main-distance.mitcad-ui.
# mitcad#5597: a History row shown again and Make Parameter on the Axis and
# Maximum distance rows.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-measure-main-distance.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-main-distance.mitcad-ui
"$cli" run "$here/cli/tests/measure_guides.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Measure Main Distance driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Main Distance switches the main row, its components and callout between Minimum, Axis and Maximum, shows again with a History row, and Make Parameter keeps the Axis and Maximum distances'
ui_finish 'UI Measure Main Distance'

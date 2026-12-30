#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Command.hpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/PanelDefaults.cpp app/framework/LengthUnits.cpp core/model-api/src/simulation.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-start-values.mitcad-ui tools/ui-scripts/simulate-start-values.json
# The Simulate panels' start values in a metric and in an inch design, and
# their made defaults (mitcad#7325, app/command-notes/simulate-start-values.md),
# the input script tools/ui-scripts/simulate-start-values.mitcad-ui on
# tools/ui-scripts/simulate-start-values.json: Pressure, Force, Remote Load,
# Moment, Elastic Support, Point Mass, Bolt Preload, Shaking and Drop Test
# start at the same quantity in both; a default made in one design is the same
# quantity in the other.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-start-values-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-start-values.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made defaults this test makes are used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-start-values.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-start-values.json" --save "$WORK/simulate-start-values.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-start-values.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate start values driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "start values and made defaults of the Simulate panels in both unit systems"
ui_finish "UI Simulate: start values and made defaults are the same quantity in a metric and in an inch design"

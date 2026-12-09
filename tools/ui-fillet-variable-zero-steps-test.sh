#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Command.hpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/ParameterField.cpp app/framework/ParameterField.hpp app/framework/ValueStep.cpp
# check-all sources: app/commands/FilletCommands.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/fillet-variable-zero-steps.mitcad-ui tools/ui-scripts/fillet-mid-radii.json
# Up and Down in Fillet's Radius and End Radius (mitcad#3850, follow-up of
# mitcad#3798) through the real UI: the input script
# tools/ui-scripts/fillet-variable-zero-steps.mitcad-ui on the stepped block
# that mitcad-cli makes (tools/ui-scripts/fillet-mid-radii.json). Under
# Radius Type › Constant, Down from 1 mm stays at 1 mm; under Variable, Down
# takes Radius and End Radius from 1 mm to 0 mm and stops there; back under
# Constant the Radius stays above 0 again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-variable-zero-steps-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-fillet-variable-zero-steps.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-variable-zero-steps.mitcad-ui
"$cli" run "$here/ui-scripts/fillet-mid-radii.json" --save "$work/fillet-variable-zero-steps.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/fillet-variable-zero-steps.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'fillet variable zero steps driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Value field Fillet Radius: Down not stepped: 1 mm is at its minimum' 'Constant: Down keeps the Radius above 0'
ui_expect_log 'Value field Fillet Radius: Down stepped 1 mm to 0 mm' 'Variable: Down steps the Radius to 0'
ui_expect_log 'Value field Fillet Radius: Down not stepped: 0 mm is at its minimum' 'Variable: Down stops the Radius at 0'
ui_expect_log 'Value field Fillet End Radius: Down stepped 1 mm to 0 mm' 'Variable: Down steps the End Radius to 0'
ui_expect_log 'TestDriver: done' 'the Fillet radii stepped'
ui_finish 'UI Fillet Variable radii step to 0'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftSplineCommands.cpp core/model/src/features/shaft_spline.rs core/model-leaves/src/features/shaft_spline app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/shaft-spline.mitcad-ui tools/ui-scripts/shaft-spline.json
# Shaft Spline (mitcad#2646) through the real UI: the shared input script
# tools/ui-scripts/shaft-spline.mitcad-ui (also run by
# tools/ui-windows-shaft-spline-test.ps1 and tools/ui-macos-shaft-spline-test.sh) on a
# design that mitcad-cli makes (tools/ui-scripts/shaft-spline.json). A shaft's side picked: Teeth filled from its diameter, a close fit, the spline added;
# two hubs' splines edited keep their mates (mitcad#6401).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shaft-spline-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shaft-spline.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/shaft-spline.mitcad-ui
design=$work/shaft-spline.mitcad
"$cli" run "$here/ui-scripts/shaft-spline.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'shaft-spline driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added shaft spline \(ISO 4156 Involute\)' 'the shaft spline was added'
ui_expect_log 'TestDriver: done' 'Shaft Spline (mitcad#2646): every step of the script'
ui_finish 'UI shaft-spline'

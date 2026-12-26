#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/CommandSupport.cpp app/commands/SketchNormal.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp app/MainWindow.cpp
# check-all sources: core/model/src/features/construction tools/cli
# check-all sources: tools/ui-scripts/construct-turned-component.mitcad-ui
# check-all sources: tools/ui-scripts/construct-turned-component.json
# Construct commands in a component that its occurrence turns about X and
# moves (mitcad#6581) through the real UI
# (tools/ui-scripts/construct-turned-component.mitcad-ui) on a design that
# mitcad-cli makes (tools/ui-scripts/construct-turned-component.json):
# Tangent Plane fills in the Reference Plane and the Angle of the side
# clicked, the Angle ring's knob of Tangent Plane and Plane at Angle lies
# along the previewed plane, and Offset Plane's Distance arrow from a
# construction plane points along its normal as the view shows it. Tangent
# Plane in the root component is as before.
#
# Its files stay in build/ui-construct-turned-component, written over by the
# next run. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-turned-component-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-construct-turned-component
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/construct-turned-component.mitcad-ui
"$cli" run "$here/ui-scripts/construct-turned-component.json" --save "$work/construct-turned-component.mitcad" \
  > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run construct-turned-component.json failed"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/construct-turned-component.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'construct turned component driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Tangent Plane: reference plane xz, angle 180 deg' 'the reference and angle of the side clicked'
ui_expect_log 'Ring knob direction Plane at Angle angle: ' "the Angle ring's knob along the previewed plane"
ui_expect_log 'Arrow direction Offset Plane distance: 0.000,0.000,1.000' "the Distance arrow along the plane's normal"
ui_expect_log 'TestDriver: done' 'Construct commands in a turned component'
ui_finish 'UI construct turned component'

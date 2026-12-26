#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/PointingMarker.cpp app/MainWindow.cpp
# check-all sources: core/model/src/features/construction tools/cli
# check-all sources: tools/ui-scripts/construct-placed-handles.mitcad-ui tools/ui-scripts/construct-placed-handles.json
# The Offset arrow of Tangent Plane and Plane Tangent to Face at Point and
# the Angle ring of Plane Perpendicular to Face at Point (mitcad#6579)
# through the real UI (tools/ui-scripts/construct-placed-handles.mitcad-ui)
# on a design that mitcad-cli makes
# (tools/ui-scripts/construct-placed-handles.json): in a component that its
# occurrence turns and moves they stand where the view shows the previewed
# plane, new and edited, a drag of them follows the drawn arrow or ring, and
# no Plane normal marker shows beside the arrow until Reverse Normal is on.
#
# Its files stay in build/ui-construct-placed-handles, written over by the
# next run. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-placed-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-construct-placed-handles
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/construct-placed-handles.mitcad-ui
"$cli" run "$here/ui-scripts/construct-placed-handles.json" --save "$work/construct-placed-handles.mitcad" \
  > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run construct-placed-handles.json failed"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/construct-placed-handles.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'construct placed handles driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Edited F3' "the edited tangent plane's Offset dragged and kept"
ui_expect_log 'Manipulator Plane Tangent to Face at Point offset dragged to ' 'the Offset arrow dragged'
ui_expect_log 'Manipulator Plane Perpendicular to Face at Point angle dragged to ' 'the Angle ring dragged'
ui_expect_log 'TestDriver: done' 'the handles of planes in a placed component'
ui_finish 'UI construct placed handles'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extrude.rs core/ffi-kernel/src/kernel/profile_feature.rs
# check-all sources: core/cpp/bridge/profile_feature.cpp geometry/src/extrude.cpp geometry/src/mirrored_side.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-symmetric-to-object.mitcad-ui tools/ui-scripts/extrude-symmetric-to-object.json
# Extrude with Direction Symmetric and Extent To Object (mitcad#6958, GitHub
# mitcad/Mitcad#1984) through the real UI, the input script
# tools/ui-scripts/extrude-symmetric-to-object.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/extrude-symmetric-to-object.json): up to
# the face of another component, as far both ways; then the extrusion
# edited, its settings back in the panel, up to a face of its own component.
#
# Runs headless on Xvfb (see ui-test-lib.sh), its files in the run's cache
# folder, which ui_cleanup takes away.
# Usage: tools/ui-extrude-symmetric-to-object-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
work=$UI_CACHE/extrude-symmetric-to-object
mkdir -p "$work"
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1

"$cli" run "$here/ui-scripts/extrude-symmetric-to-object.json" --save "$work/frame-crank.mitcad" || exit 1
ui_start_display

echo "--- Symmetric up to another component's face, then edited up to its own component's"
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-symmetric-to-object.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/frame-crank.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'symmetric extrude to an object driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added extrude (New Body), distance to object' 'the symmetric extrusion up to the other component added'
ui_expect_log 'Edited F6' 'the extrusion edited up to its own component'
ui_expect_log 'TestDriver: done' 'Symmetric with To Object built, loaded and edited'

ui_finish 'UI symmetric extrude up to an object'

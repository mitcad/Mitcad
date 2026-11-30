#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/CommandSessionPreviewPicks.cpp app/framework/TestDriverOrbitCenter.cpp app/commands/FilletCommands.cpp
# check-all sources: geometry/src/boolean.cpp geometry/src/history.cpp geometry/src/shape.cpp
# check-all sources: tools/ui-scripts/fillet-joined-corners.json tools/ui-scripts/fillet-joined-corners.mitcad-ui tools/cli
# The outside corners of an extrusion remain selectable after joining
# tangent bosses inside its wall (mitcad#2783).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-fillet-joined-corners.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-joined-corners.mitcad-ui
"$cli" run "$here/ui-scripts/fillet-joined-corners.json" --save "$work/housing.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/housing.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Fillet joined corners driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'both original corner edges were picked and rounded'
ui_finish 'UI Fillet picks both corners after joining tangent bosses'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/RebuildSurfaceCommand.cpp app/commands/SurfaceCommands.cpp app/commands/CommandSupport.hpp
# check-all sources: app/framework/Command.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/features/rebuild_surface.rs geometry/src/rebuild_surface.cpp
# check-all sources: tools/ui-scripts/rebuild-surface.mitcad-ui
# check-all sources: tools/ui-scripts/rebuild-surface.json tools/ui-scripts/rebuild-surface-check.json
# Rebuild Surface (mitcad#6976, Surface > Modify) through the real UI, the
# shared input script tools/ui-scripts/rebuild-surface.mitcad-ui (also run by
# tools/ui-windows-rebuild-surface-test.ps1 and
# tools/ui-macos-rebuild-surface-test.sh) on the reported design, which
# mitcad-cli makes (tools/ui-scripts/rebuild-surface.json): a dense G2 blend
# rebuilt within 0.02 mm, the panel telling the control points before and
# after and the deviation before OK; a chosen degree and spans, a net too
# coarse refused; added, reopened, saved and built again.
#
# Its files stay in build/ui-rebuild-surface, overwritten by the next run.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-rebuild-surface-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-rebuild-surface
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
design=$work/rebuild-surface.mitcad
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/rebuild-surface.mitcad-ui
"$cli" run "$here/ui-scripts/rebuild-surface.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  echo 'FAIL: mitcad-cli: the reported design'
  exit 1
}
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the shared steps'

actual=$(jq -c '[.features[] | select(.type == "rebuild_surface") | [.body, .faces, .degree, .spans_u, .continuity]]' \
  "$design") || ui_fail "cannot read $design"
[ "$actual" = '[["F6.b0",null,null,null,"g2"]]' ] || ui_fail "the saved feature: $actual"
echo 'ok   saved: every face of the blend, automatic, its curvature kept at the edges'
"$cli" run "$here/ui-scripts/rebuild-surface-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved design does not rebuild'
}
echo 'ok   the saved design rebuilds'
ui_finish 'UI Rebuild Surface of a dense blend, its readout, a chosen net, added and reopened'

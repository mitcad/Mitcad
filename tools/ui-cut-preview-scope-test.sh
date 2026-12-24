#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionCut.cpp app/framework/CutTargetsPanel.cpp app/framework/DisplayMeshes.cpp
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/HoleCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/document/removed_material.rs core/model/src/features/extrude_scope.rs tools/cli
# check-all sources: tools/ui-scripts/cut-preview-scope.mitcad-ui tools/ui-scripts/cut-preview-scope-pair.json tools/ui-scripts/cut-preview-scope-holder.json
# A cut's preview marks red what the cut removes, and nothing in a
# component or a body left out (mitcad#6251): two touching components in a
# linked design edited with Edit in Place, an Extrude Cut through all of
# them, a Hole, a Revolve Cut and a Combine Cut, each with a component
# checked and unchecked under Affected components, the Hole with a body
# left out too (tools/ui-scripts/cut-preview-scope.mitcad-ui, also run by
# tools/ui-windows-cut-preview-scope-test.ps1 in the Docked layout).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cut-preview-scope-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own cache folder, which ui_cleanup takes away with it.
work=$UI_CACHE/cut-preview-scope
mkdir -p "$work"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cut-preview-scope.mitcad-ui
"$cli" run "$here/ui-scripts/cut-preview-scope-pair.json" --save "$work/pair.mitcad" || exit 1
# The holder made in the pair's folder: the link is pair.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/cut-preview-scope-holder.json" --save "$work/holder.mitcad") || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'cut preview scope driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the red follows the checked components, for Extrude, Hole, Revolve and Combine cuts'
ui_finish 'UI cut previews mark only what the cut removes'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SupportRegionsCommands.cpp core/model/src/features/support_regions.rs
# check-all sources: core/model-leaves/src/mesh_tools/support_marks.rs app/MainWindowFeatureInputs.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/support-regions.mitcad-ui tools/ui-scripts/support-regions.json
# The Support Regions panel (mitcad#5173, follow-up of mitcad#4406) through
# the real UI, the steps tools/ui-scripts/support-regions.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/support-regions.json: a block
# whose top is split by Split Face into a disc and the rest, a small box
# beside it, a sketch rectangle above the block), in the Floating and then
# the Docked layout: an enforcer on the disc, a blocker on the rest of the
# top and an enforcer from the sketch profile, each logged and on the
# timeline, their outlines drawn while the panel is open and while the
# feature is selected; the third undone in one step and redone; a face of
# the other body refused in words in Faces and in Body, Cancel writing
# nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-support-regions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
# The node's own folder in a check: the build tree is on the network there,
# and the design's save, copy and opening wait whenever the file server
# stalls (mitcad#7563).
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-support-regions.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/support-regions.mitcad-ui
"$cli" run "$here/ui-scripts/support-regions.json" --save "$work/support.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  # A copy each: the run leaves the design changed and unsaved.
  cp -f "$work/support.mitcad" "$work/support-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/support-$layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Support Regions driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the Support Regions driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'Added support regions (enforcer): 1 face(s), 0 profile(s)' "the disc marked as an enforcer ($layout)"
  ui_expect_log 'Added support regions (blocker): 1 face(s), 0 profile(s)' "the rest of the top marked as a blocker ($layout)"
  ui_expect_log 'Added support regions (enforcer): 0 face(s), 1 profile(s)' "the sketch profile marked as an enforcer ($layout)"
  ui_expect_log 'Feature inputs highlighted: SupportRegions1 edges ' "the selected feature's outlines drawn ($layout)"
  ui_expect_log 'Panel Support Regions error: Select edges and faces of one body.' "a face of the other body refused in Faces ($layout)"
  ui_expect_log 'Panel Support Regions error: The faces picked are not on the body picked.' "the other body refused in Body ($layout)"
  ui_expect_log 'Command Support Regions cancelled' "Cancel closed the panel ($layout)"
  ui_expect_log 'TestDriver: done' "the features' definitions, outlines, undo and refusals as the panel says ($layout)"
done
ui_finish 'UI Support Regions panel'

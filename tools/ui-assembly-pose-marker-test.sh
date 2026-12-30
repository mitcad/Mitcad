#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/MainWindowJoints.cpp app/commands/MoveCommands.cpp
# check-all sources: core/model/src/assembly_pose.rs core/model/src/document/assembly_poses.rs tools/cli
# check-all sources: tools/ui-scripts/assembly-pose-marker.mitcad-ui tools/ui-scripts/drag-warning.json
# The move arrows of a posed component's Browser row (mitcad#7377, cloud
# report 2570) through the real UI, the input script
# tools/ui-scripts/assembly-pose-marker.mitcad-ui on three cylinders that
# mitcad-cli makes (tools/ui-scripts/drag-warning.json), in the Floating
# and the Docked layout: the tooltip names a click's result after a drag,
# after Pose Component… and with nothing displaced; the click shows the
# component where it is built and takes the arrows away, Pose > Assembly
# Pose shows the kept pose again and Reset Pose clears it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-pose-marker-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-assembly-pose-marker.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-pose-marker.mitcad-ui
"$cli" run "$here/ui-scripts/drag-warning.json" --save "$work/pose-marker.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/pose-marker.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the pose arrows ($layout): the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the pose arrows ($layout): the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "the pose arrows say what a click shows, and it does ($layout)"
  UI_RUNNER=""
done
ui_finish 'UI Assembly Pose arrows in the Browser'

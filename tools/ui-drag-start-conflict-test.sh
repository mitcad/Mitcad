#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/MainWindow.hpp app/OcctViewer.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/joints.rs core/model/src/joints.rs core/model/src/constraints.rs
# check-all sources: core/model-api/src/joints.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/drag-start-conflict.mitcad-ui tools/ui-scripts/drag-start-conflict.json
# A drag that cannot start where the components are shown (mitcad#3345,
# GitHub mitcad/Mitcad#1126) through the real UI, the input script
# tools/ui-scripts/drag-start-conflict.mitcad-ui, on three cylinders that
# mitcad-cli makes (tools/ui-scripts/drag-start-conflict.json), whose plane
# alignments leave a limited slider not holding: pressed on the cap's point
# (where the view picks the stem, which overlaps it) and moved a little,
# the preview is refused in the status bar naming the slider and nothing
# moves; the release is refused too, with no undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drag-start-conflict-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drag-start-conflict.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drag-start-conflict.mitcad-ui
"$cli" run "$here/ui-scripts/drag-start-conflict.json" --save "$work/drag-start-conflict.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drag-start-conflict.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drag start conflict driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ':1 cannot be dragged: Joint1' 'the preview and the release refused, naming the slider'
ui_expect_log 'TestDriver: done' 'a drag that cannot start where the components are'
ui_finish 'UI a drag refused where the joints do not hold'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-drawing/src/compose.rs
# check-all sources: tools/ui-scripts/drawing-fit-scale.mitcad-ui tools/ui-scripts/drawing-fit-scale.json
# A view's Fit the Sheet (mitcad#6948, GitHub mitcad/Mitcad#1973) through
# the real UI, the input script tools/ui-scripts/drawing-fit-scale.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/drawing-fit-scale.json:
# a block in a front view on a sheet that its title block fills): the
# panel's Fit the Sheet gives 1:1 and not 1:1000, and the message band says
# that the view does not fit; a ratio chosen after it warns of nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-fit-scale-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own data folder, which the library's cleanup takes away.
work=$UI_DATA/fit-scale
mkdir -p "$work"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-fit-scale.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-fit-scale.json" --save "$work/block.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'fit scale driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing view fit: at 1:1 the views do not fit on the sheet' 'Fit the Sheet took 1:1 and said that it does not fit'
ui_expect_log 'TestDriver: done' 'Fit the Sheet and a chosen ratio in the panel'
ui_finish 'UI drawing fit scale'

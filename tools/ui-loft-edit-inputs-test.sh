#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/LoftEdit.cpp
# check-all sources: app/commands/LoftEnds.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp core/model/src/features/loft.rs tools/cli
# check-all sources: tools/ui-scripts/loft-edit-inputs.mitcad-ui tools/ui-scripts/loft-edit-inputs.json
# check-all sources: app/commands/LoftPanelExtras.cpp app/framework/Selection.cpp
# Saved lofts edited in their panels (mitcad#4625, GitHub mitcad/Mitcad#1608)
# through the real UI, from the timeline's strip and its History list: a
# loft of four profiles along a Centerline of three curves, a loft whose
# rails are chained differently and a surface loft along a Centerline open
# in Loft and Surface Loft and keep their inputs through OK; a loft with a
# rail of fixed geometry opens with the rail as a kept row (mitcad#4669),
# kept through OK and then removed. The shared input script
# tools/ui-scripts/loft-edit-inputs.mitcad-ui (also run by
# tools/ui-windows-loft-edit-inputs-test.ps1 and
# tools/ui-macos-loft-edit-inputs-test.sh, mitcad#4669) on a design that
# mitcad-cli makes (tools/ui-scripts/loft-edit-inputs.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-edit-inputs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-loft-edit-inputs.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/loft-edit-inputs.mitcad-ui
design=$work/loft-edit-inputs.mitcad
"$cli" run "$here/ui-scripts/loft-edit-inputs.json" --save "$design" || exit 1
# No hints in the message band (mitcad#7357): "Done." after each OK moved the
# logged rows as it came and as it faded, which the script had to wait out,
# 6 s each time.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[view]\nmessageBandHints=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'loft edit inputs driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Edited F9' 'the loft along a three-curve centerline edited without a change'
ui_expect_log 'Edited F11' 'the loft with rails chained differently edited without a change'
ui_expect_log 'Edited F12' 'the surface loft along a centerline edited without a change'
ui_expect_log 'Edited F13' 'the loft with a fixed rail edited, the rail kept and then removed'
ui_expect_log 'TestDriver: done' 'the inputs kept, the fixed rail kept or removed, in the strip and the History list'
ui_finish 'UI loft edit inputs'

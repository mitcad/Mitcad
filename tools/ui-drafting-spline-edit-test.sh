#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_spline.rs core/drafting/src/command core/drafting/src/spline_edit.rs core/drafting/src/spline_edit core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-spline-edit.mitcad-ui tools/ui-scripts/drafting-spline-edit.json
# Edit Spline of 2D drafting (mitcad#5220) through the real UI, the shared
# input script tools/ui-scripts/drafting-spline-edit.mitcad-ui (also run
# by tools/ui-windows-drafting-spline-edit-test.ps1 and
# tools/ui-macos-drafting-spline-edit-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-spline-edit.json: Drawing1
# with a spline through four fit points in its model space): a fit point
# added by Edit Spline and moved by its grip, the spline closed and
# converted to a polyline, each command one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-spline-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-spline-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-spline-edit.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-spline-edit.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting spline edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Edit Spline in the model space of Drawing1"' 'Edit Spline added a fit point as one undo step'
ui_expect_log 'Drafting selection shown: 1 selected, 5 grips, 1 drawn' "the spline's five fit points are its grips"
ui_expect_log 'Drafting grip edit at 27,20 (fit)' "the new fit point's grip started Grip Edit"
ui_expect_log '"undo":"Grip Edit in the model space of Drawing1"' 'the grip moved the fit point'
ui_expect_log 'TestDriver: model text entity.type = LWPOLYLINE' 'the closed spline became a polyline'
ui_expect_log 'TestDriver: done' 'a fit point added, moved, the spline closed and converted'
ui_finish 'UI drafting spline edit'

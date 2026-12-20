#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/geom2d/src
# check-all sources: tools/ui-scripts/drafting-modify-geometry.mitcad-ui tools/ui-scripts/drafting-modify-geometry.json
# 2D drafting modify commands on a drawing's sheet (mitcad#4742) through
# the real UI, the shared input script tools/ui-scripts/drafting-modify-geometry.mitcad-ui
# (also run by tools/ui-windows-drafting-modify-geometry-test.ps1 and
# tools/ui-macos-drafting-modify-geometry-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-modify-geometry.json: Drawing1 with one A3 sheet
# and two crossing lines in its paper space): Offset, Trim and Fillet, each
# object picked by a click on it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-modify-geometry-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-modify-geometry.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-modify-geometry.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-modify-geometry.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting modify driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'undo":"Offset in the paper space of Sheet1 of Drawing1' 'Offset copied the clicked line'
ui_expect_log 'undo":"Trim in the paper space of Sheet1 of Drawing1' 'Trim cut the clicked end'
ui_expect_log 'undo":"Fillet in the paper space of Sheet1 of Drawing1' 'Fillet rounded the clicked corner'
ui_expect_log 'TestDriver: done' 'the sheet took the picked objects'
ui_finish 'UI drafting modify'

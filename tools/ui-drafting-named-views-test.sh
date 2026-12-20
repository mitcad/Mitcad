#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_views.rs core/model-api/src/drafting_line.rs core/drafting/src/named_views.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-named-views.mitcad-ui tools/ui-scripts/drafting-named-views.json
# Named views of 2D drafting (mitcad#5226) through the real UI, the shared
# input script tools/ui-scripts/drafting-named-views.mitcad-ui (also run by
# tools/ui-windows-drafting-named-views-test.ps1 and
# tools/ui-macos-drafting-named-views-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-named-views.json: Drawing1 with lines in
# its model space and its sheet's view Title): the Model tab opening on the
# extents, a window saved by View's Window, zoomed away and restored by
# View's Restore and from the sheet panel's Named views list, the sheet's
# view restored from the Model tab, and View's Save of the window shown.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-named-views-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-named-views.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-named-views.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-named-views.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting named views driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting view opened on the extents' 'the Model tab opened on the extents'
ui_expect_log ' Detail | Sheet1 ' 'the panel listed the views by space'
ui_expect_log '"view":{"change":"restore"' "View's Restore restored the view"
ui_expect_log 'Drafting named view restored: Detail on the model space' 'the view was shown on the Model tab'
ui_expect_log 'Drafting named view restored: Title on sheet 1' "the sheet's view was shown on its sheet"
ui_expect_log 'TestDriver: done' 'named views were saved and restored'
ui_finish 'UI drafting named views'

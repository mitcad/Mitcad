#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-locked-5826.mitcad-ui tools/ui-scripts/drafting-viewport-locked-5826.json
# A model space view's Display Locked note in its panel (mitcad#5826): the
# shared input script tools/ui-scripts/drafting-viewport-locked-5826.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-viewport-locked-5826.json: an A3 sheet, a
# 200 x 100 rectangle in the model space and one view of it at 1:10): the
# view's panel without the note, its frame given Display Locked in its
# Properties and the note shown, Display Locked cleared and the note gone.
# Also run by tools/ui-windows-drafting-viewport-locked-5826-test.ps1 and
# tools/ui-macos-drafting-viewport-locked-5826-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-viewport-locked-5826-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-viewport-locked-5826.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-viewport-locked-5826.json" --save "$work/views.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-viewport-locked-5826.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/views.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'viewport locked note driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
ui_expect_log 'TestDriver: done' 'a model space view'"'"'s Display Locked note'
ui_finish 'UI drafting: a model space view'"'"'s Display Locked note'

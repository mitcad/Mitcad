#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_clip.rs core/drafting/src/command core/drafting/src/clipboard.rs core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-clipboard.mitcad-ui tools/ui-scripts/drafting-clipboard.json
# Measure and the clipboard of 2D drafting (mitcad#4750) through the real
# UI, the shared input script tools/ui-scripts/drafting-clipboard.mitcad-ui
# (also run by tools/ui-windows-drafting-clipboard-test.ps1 and
# tools/ui-macos-drafting-clipboard-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-clipboard.json: Drawing1 with a line on
# its sheet, Drawing2 with an empty sheet): Distance between the line's
# ends shows its report over the command line; CopyBase copies the line
# picked on the sheet; PasteClip in Drawing2 pastes it at a typed point,
# one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-clipboard-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-clipboard.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-clipboard.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-clipboard.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting clipboard driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Panel Drafting result values: Distance = 100.0000' "Distance's report shown over the command line"
ui_expect_log 'Drafting clip copied: 1 entities' 'CopyBase copied the line picked on the sheet'
ui_expect_log '"undo":"PasteClip in the paper space of Sheet1 of Drawing2"' 'PasteClip pasted into Drawing2 as one undo step'
ui_expect_log 'TestDriver: model text entity.end = [150,50]' 'the line pasted at the typed point'
ui_expect_log 'TestDriver: done' 'measured, copied from one drawing and pasted into another'
ui_finish 'UI drafting clipboard'

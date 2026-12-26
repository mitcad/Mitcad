#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_mtext.rs core/model-api/src/drafting_layers.rs core/drafting/src/text core/drafting/src/command
# check-all sources: core/drafting/src/render core/drafting/src/properties.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-mtext-rich.mitcad-ui tools/ui-scripts/drafting-mtext-rich.json
# Rich multiline texts of 2D drafting (mitcad#5222) through the real UI, the
# shared input script tools/ui-scripts/drafting-mtext-rich.mitcad-ui (also
# run by tools/ui-windows-drafting-mtext-rich-test.ps1 and
# tools/ui-macos-drafting-mtext-rich-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-mtext-rich.json: Drawing1 with one A3
# sheet): Multiline Text in two columns takes a numbered list and a stacked
# fraction in the in-place editor, a double-click edits it shown formatted,
# and a masked text hides the line under it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-mtext-rich-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-mtext-rich.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-mtext-rich.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-mtext-rich.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting rich text driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting text editor gave 4 lines' 'the editor gave the list, the stack and the last line'
ui_expect_log 'Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
ui_expect_log 'TestDriver: done' 'a text in columns typed and edited formatted, a masked text over a line'
ui_finish 'UI drafting rich text'

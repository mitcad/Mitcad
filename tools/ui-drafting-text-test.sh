#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_text.rs core/drafting/src/text core/drafting/src/command core/drafting/src/render
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-text.mitcad-ui tools/ui-scripts/drafting-text.json
# Texts, multileaders and text styles of 2D drafting (mitcad#4744) through
# the real UI, the shared input script tools/ui-scripts/drafting-text.mitcad-ui
# (also run by tools/ui-windows-drafting-text-test.ps1 and
# tools/ui-macos-drafting-text-test.sh) on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-text.json: Drawing1 with one A3 sheet): Text
# writes a line, Text Style makes Notes current with a fixed height,
# Multiline Text and Multileader take their text in the in-place editor,
# and a double-click on the multiline text edits it there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-text-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-text.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-text.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-text.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting text driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting text editor gave 2 lines' 'the editor gave two lines'
ui_expect_log 'Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
ui_expect_log 'TestDriver: done' 'a text written, a style made current, texts given in place and edited'
ui_finish 'UI drafting text'

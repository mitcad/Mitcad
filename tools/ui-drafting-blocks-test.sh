#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_blocks.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_view.rs core/drafting/src/blocks core/drafting/src/blocks.rs core/drafting/src/command core/drafting/src/render.rs
# check-all sources: tools/ui-scripts/drafting-blocks.mitcad-ui tools/ui-scripts/drafting-blocks.json
# check-all sources: tools/ui-scripts/drafting-blocks-library.json core/drafting/src/xref.rs core/model/src/file/mod.rs
# check-all sources: core/model/src/drawing/drafting_def.rs core/model-drawing/src/sheet.rs
# 2D drafting blocks in a drawing's model space (mitcad#4747) through the
# real UI, the shared input script tools/ui-scripts/drafting-blocks.mitcad-ui
# (also run by tools/ui-windows-drafting-blocks-test.ps1 and
# tools/ui-macos-drafting-blocks-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-blocks.json: Drawing1 with a line in
# its model space): an attribute definition, a block of it and the line
# picked by a window, a reference inserted with a value and drawn through
# the view's tiles, and the block edited in place through the reference
# and saved; all typed at the command line. Since mitcad#5810 Insert
# Block's chooser: the drawing's blocks listed and filtered, Esc changing
# nothing, and From File… taking a block of a second design
# (tools/ui-scripts/drafting-blocks-library.json, saved beside it as
# library.mitcad). Last, a block edited in place on the sheet
# fades the rest of the sheet (mitcad#6121, mitcad#6137).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-blocks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-blocks.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-blocks.json" --save "$work/drafting.mitcad" || exit 1
"$cli" run "$here/ui-scripts/drafting-blocks-library.json" --save "$work/library.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-blocks.mitcad-ui
# The pause after each key and text before the next one (the driver's is 250
# ms, some 150 times here): the script waits for the logged answer of each
# command, so a shorter one drops nothing (mitcad#7101).
export MITCAD_TEST_SETTLE_MS=60
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting blocks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Block in the model space of Drawing1"' 'the block was defined'
ui_expect_log '"undo":"Insert in the model space of Drawing1"' 'the block was inserted'
ui_expect_log '"undo":"Close Block in the model space of Drawing1"' 'the block edited in place was saved'
ui_expect_log 'Insert Block chosen: Door from the drawing' "the chooser gave the drawing's block"
ui_expect_log 'TestDriver: done' 'the drawing took the blocks'
ui_finish 'UI drafting blocks'

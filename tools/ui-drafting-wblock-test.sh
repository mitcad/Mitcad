#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/InputTurn.hpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/command core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-wblock.mitcad-ui tools/ui-scripts/drafting-wblock.json
# Write Block of 2D drafting (mitcad#5223) through the real UI, the shared
# input script tools/ui-scripts/drafting-wblock.mitcad-ui (also run by
# tools/ui-windows-drafting-wblock-test.ps1 and
# tools/ui-macos-drafting-wblock-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-wblock.json: Drawing1 with a line in its
# model space, Drawing2 empty): the Drawing tab's Write Block… runs the
# command line's steps, the line written as objects with Convert to block,
# the file chosen in the save dialog; the file inserted into Drawing2.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-wblock-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-wblock.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-wblock.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-wblock.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting Write Block driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Write Block started from the Drawing tab: D1' "the Drawing tab's entry started the command"
ui_expect_log 'Drafting input goes on: the model is idle' 'an answer given while a job holds the model waits for it (mitcad#6114)'
ui_expect_log 'Wrote piece.dxf, and the objects are now the block piece' 'the objects were written and converted to a block'
ui_expect_log 'TestDriver model command: drafting_bind_xref' 'the written file was inserted into another drawing'
ui_expect_log 'TestDriver: done' 'the inserted block holds the objects'
ui_finish 'UI drafting Write Block'

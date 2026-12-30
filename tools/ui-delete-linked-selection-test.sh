#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindow.cpp app/files/MainWindowLinks.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/delete_plan.rs core/model/src/document/components.rs core/model-api/src/delete_plan.rs
# check-all sources: tools/ui-scripts/delete-linked-selection.mitcad-ui tools/ui-scripts/delete-linked-selection-holder.json
# check-all sources: tools/ui-scripts/delete-linked-selection-common.json tools/ui-scripts/linked-subassembly-edit-sub.json
# Delete of a selection that belongs in part to linked designs (mitcad#7409,
# cloud report #2523): the steps of
# tools/ui-scripts/delete-linked-selection.mitcad-ui in both layouts, on a
# design that links common.mitcad for its two sketches and sub.mitcad with its
# components and has two sketches of its own after them. The selections of
# the design's own features alone are ui-delete-feature-selection's.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-delete-linked-selection${UI_PASS_SUFFIX-}
mkdir -p "$work"
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/delete-linked-selection.mitcad-ui
"$cli" run "$here/ui-scripts/linked-subassembly-edit-sub.json" --save "$work/sub.mitcad" || exit 1
"$cli" run "$here/ui-scripts/delete-linked-selection-common.json" --save "$work/common.mitcad" || exit 1
# Made in the folder of the two: the links are sub.mitcad and common.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/delete-linked-selection-holder.json" --save "$work/holder.mitcad") ||
  exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/holder.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: linked selection delete driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: what goes and what stays asked once, Cancel, one Undo, nothing deleted said"
done
ui_finish 'UI linked selection Delete'

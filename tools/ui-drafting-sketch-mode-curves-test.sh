#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode's circle, arc, radius and angle on the Model tab
# (mitcad#6203, for mitcad#5926) through the real UI, the shared input
# script tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-sketch-mode.json:
# Drawing1, its model space empty), in the Floating layout: a circle and an
# arc made equal, the arc's radius and two lines' angle set, Esc in the
# middle of Circle and of Dimension, Undo and Redo, and the design saved,
# opened again and its radius edited in Sketch Mode. Also run by
# tools/ui-windows-drafting-sketch-mode-curves-test.ps1 and
# tools/ui-macos-drafting-sketch-mode-curves-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sketch-mode-curves-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sketch-mode-curves.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-mode-curves.mitcad-ui
ui_start_display
ui_icons_only
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting sketch mode curves driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"ended":"cancelled"' "Esc stopped a tool"
ui_expect_log 'Drafting command from the toolbar: geometric_constraint equal' "Equal's button started the constraint"
ui_expect_log '"cmd":"drafting_edit_constraint"' "the radius edited after the design was opened again"
ui_expect_log 'TestDriver: done' "the curves drawn, undone, redone, saved and opened again"
ui_finish "UI drawing Model tab's Sketch Mode: circle, arc, radius and angle"

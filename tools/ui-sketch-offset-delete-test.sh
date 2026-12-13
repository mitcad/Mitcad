#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchClipboard.cpp app/MainWindow.cpp
# check-all sources: app/framework/ModelMessageTemplates.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-delete.mitcad-ui tools/ui-scripts/sketch-offset-delete.json
# Deleting a derived offset's whole result after reopening its sketch
# (mitcad#4525, GitHub mitcad/Mitcad#1577) through the real UI, on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-offset-delete.json: a
# closed outline with a B-spline arch and its offset 1.5 mm outward): one
# of its curves alone is refused in words that say how to delete it; all
# of its curves go with the offset through Delete, Cut (which copies them)
# and the context menu's Delete, each undone in one step. The steps are
# tools/ui-scripts/sketch-offset-delete.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-delete-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-delete.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-offset-delete.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-offset-delete.json" --save "$work/offset-delete.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/offset-delete.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'offset delete driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Context menu: .*Delete' 'the context menu offered Delete'
ui_expect_log 'TestDriver: done' "a derived offset's whole result is deleted, cut and undone; a part alone is refused"
ui_finish 'UI sketch derived offset delete'

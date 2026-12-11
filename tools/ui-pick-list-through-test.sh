#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/PickListView.cpp app/view/PickList.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/pick-list-through.mitcad-ui tools/ui-scripts/pick-list-through.json
# The pick list's hovered row drawn through the bodies (mitcad#4237, GitHub
# mitcad/Mitcad#1460) through the real UI: the input script
# tools/ui-scripts/pick-list-through.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/pick-list-through.json): a block joined on a
# plate in the isometric view. A press held on the block's top over its
# back vertical edge lists the edge behind the top face; its row hovered
# draws the whole edge in the hover colour, the plate's top face's row
# that face's boundary behind the block, and the edge's highlight goes
# with its row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-list-through-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pick-list-through.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-list-through.mitcad-ui
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/pick-list-through.json" --save "$work/pick-list-through.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pick-list-through.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "pick list through driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  'the hovered row draws the hidden edge and the hidden face boundary through the bodies'
ui_finish 'UI pick list through'

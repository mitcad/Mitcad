#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp
# check-all sources: tools/ui-scripts/transparent-picks.mitcad-ui tools/ui-scripts/transparent-picks.json
# A Transparent body's edges and vertices under the pointer (mitcad#7452),
# through the real UI: over an opaque body inside it the hover and a click
# take them, and a click on its faces goes through to that body; on a
# transparent body alone a click also takes a back edge or corner seen
# through its front face, and that face away from them; the held press's
# list, the Faces filter, the active component and an opaque body's edges as
# before. The input script tools/ui-scripts/transparent-picks.mitcad-ui on
# the design mitcad-cli makes from tools/ui-scripts/transparent-picks.json.
# The view's picks are the same in both layouts, so one pass.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-transparent-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-transparent-picks
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/transparent-picks.mitcad-ui
"$cli" run "$here/ui-scripts/transparent-picks.json" --save "$work/transparent-picks.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/transparent-picks.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the transparent picks driver timed out"; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|Selected: \|Pick list at" "$UI_LOG" | tail -30 >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "a transparent body's edges and corners take the click, its faces let it through"
ui_finish "UI picks of transparent bodies"

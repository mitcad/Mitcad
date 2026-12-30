#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/Dialogs.cpp tools/cli
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command/snap.rs
# check-all sources: tools/ui-scripts/drafting-snap-menu-7755.mitcad-ui tools/ui-scripts/drafting-snap-menu-7755.json
# The Object snap menu of 2D drafting (mitcad#7755) through the real UI, the
# shared input script tools/ui-scripts/drafting-snap-menu-7755.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-snap-menu-7755.json):
# Shift + right-click at a point prompt on the sheet and on the Model tab,
# Midpoint checked once and kept for the next picks and commands, END typed
# for one pick, F3, a plain right click, Esc, and a second drawing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-snap-menu-7755-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drafting-snap-menu-7755.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-snap-menu-7755.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-snap-menu-7755.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'object snap menu driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Object snap menu: midpoint on' 'Midpoint was checked in the menu'
ui_expect_log 'TestDriver: done' 'the choice held for the picks, the commands and both tabs of its drawing alone'
ui_finish 'UI object snap menu'

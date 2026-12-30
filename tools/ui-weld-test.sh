#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp app/build/BuildLists.cpp app/build/BuildLists.hpp
# check-all sources: core/model/src/features/weld.rs core/model-api/src/welds.rs
# check-all sources: tools/ui-scripts/weld.mitcad-ui tools/ui-scripts/weld.json tools/cli
# Weld (mitcad#2644) through the real UI, the shared input script
# tools/ui-scripts/weld.mitcad-ui (also run by tools/ui-windows-weld-test.ps1
# and tools/ui-macos-weld-test.sh) on the tee mitcad-cli makes of
# tools/ui-scripts/weld.json: a fillet weld between its plates made through
# the Weld panel, its bead a body of its own (2500 mm3); the Welds list's
# row and total; the weld made intermittent by editing it (1250 mm3). The
# view's picture stays in the work folder (build/ui-weld, overwritten by
# the next run; it is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-weld-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-weld
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/weld.mitcad
"$cli" run "$here/ui-scripts/weld.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/weld.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "weld driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added weld (Fillet)' 'the weld made through the panel'
ui_expect_log 'Welds row: Weld1: Fillet, Solid, 5.0 mm, 2 weld(s), 200.0 mm, 0.020 kg' 'the Welds list'
ui_expect_log 'Edited F3' 'the weld edited to intermittent'
ui_expect_log 'TestDriver: done' 'Weld through the UI'
[ -s "$work/weld-fillet.png" ] || ui_fail "no picture weld-fillet.png"
echo "ok   picture of the weld: $work/weld-fillet.png"
[ -n "$shot" ] && cp "$work/weld-fillet.png" "$shot"
ui_finish 'UI weld test'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp core/model/src/features/weld.rs
# check-all sources: core/model/src/features/weld/seam.rs core/model-api/src/welds.rs
# check-all sources: tools/ui-scripts/weld-seam.mitcad-ui tools/ui-scripts/weld-seam.json
# Weld along a tube's own seam (mitcad#6562) through the real UI, the input
# script tools/ui-scripts/weld-seam.mitcad-ui on the tube mitcad-cli makes of
# tools/ui-scripts/weld-seam.json: the tube picked as the Part and as the
# Other Part, refused for a fillet, welded with a groove across its 4 mm
# seam, and listed. The view's picture stays in the work folder
# (build/ui-weld-seam, overwritten by the next run; it is copied to the path
# given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-weld-seam-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-weld-seam
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/weld-seam.mitcad
"$cli" run "$here/ui-scripts/weld-seam.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/weld-seam.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "weld seam driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added weld (Groove)' 'the seam welded through the panel'
ui_expect_log 'TestDriver: done' 'Weld along a seam through the UI'
[ -s "$work/weld-seam.png" ] || ui_fail "no picture weld-seam.png"
echo "ok   picture of the weld: $work/weld-seam.png"
[ -n "$shot" ] && cp "$work/weld-seam.png" "$shot"
ui_finish 'UI weld seam test'

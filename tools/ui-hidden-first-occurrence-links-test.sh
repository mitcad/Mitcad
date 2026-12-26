#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CutContext.cpp app/commands/PathLinks.cpp app/commands/CommandSupport.cpp
# check-all sources: app/commands/ConstructCommands.cpp app/commands/SweepCommands.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/hidden-first-occurrence-links.mitcad-ui
# check-all sources: tools/ui-scripts/hidden-first-occurrence-links.json
# A new plane, pipe and extrusion of a component whose first copy is hidden
# (mitcad#6471), through the real UI: each is made from another component's
# geometry and lands where the view shows its component, at the second copy;
# an edit keeps that copy when the first one is shown again. The input
# script is tools/ui-scripts/hidden-first-occurrence-links.mitcad-ui; the
# design is in build/ui-hidden-first-occurrence-links, overwritten by the
# next run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hidden-first-occurrence-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-hidden-first-occurrence-links
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/frames.mitcad
"$cli" run "$here/ui-scripts/hidden-first-occurrence-links.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/hidden-first-occurrence-links.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hidden first occurrence links driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the plane, the pipe and the extrusion land at the shown copy'
ui_finish 'UI new features of a component whose first copy is hidden'

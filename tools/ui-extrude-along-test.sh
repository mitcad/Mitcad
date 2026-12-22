#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ExtrudeDragProxy.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/SketchNormal.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionProxy.cpp
# check-all sources: app/framework/CommandSessionScript.cpp app/MainWindowMcpUi.cpp
# check-all sources: core/model/src/features/extrude.rs tools/cli
# check-all sources: tools/ui-scripts/extrude-along.mitcad-ui tools/ui-scripts/extrude-along.json
# check-all sources: tools/ui-scripts/extrude-along-reopen.mitcad-ui
# Solid Extrude along a picked direction (mitcad#5760, GitHub
# mitcad/Mitcad#1797) through the real UI, on a design mitcad-cli makes
# (tools/ui-scripts/extrude-along.json), by the input script
# tools/ui-scripts/extrude-along.mitcad-ui:
#   - a new Extrude of a circle of 10 mm on XY says Sketch normal at Along;
#     a line along (0, 3, 4) picked and Distance 10: the arrow along
#     (0, 0.6, 0.8), the tool's middle at (0, 3, 4); Flip reverses both; a
#     drag of the arrow shows no stretched stand-in, and its exact preview
#     lies along the direction (checked below against the dragged
#     distance); OK: 628.319 mm3, the vector (0, 0.6, 0.8) saved, the top
#     cap 10 mm across about (0, 6) at z 8, the bottom one about the origin
#     at z 0;
#   - edited: Saved direction, the arrow along it; Two Sides 10 and 5 and
#     Symmetric keep it (1256.637 mm3); a start offset goes along the
#     normal, another line replaces the direction, a plane square to the
#     sketch and a start at an object are refused at Along, Cancel keeps
#     the feature; cleared: along the normal (1570.796 mm3, no direction
#     saved); picked again and saved;
#   - an extrusion stored with the vector (3, 0, 4) (an import's): edited,
#     Saved direction and its arrow; Distance 12 keeps the vector as it is.
# Then tools/ui-scripts/extrude-along-reopen.mitcad-ui opens the saved
# file again: the edit shows the saved direction and its arrow.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-along-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-along.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
design=$work/along.mitcad

# wait_driver what: waits for the driver's run of the application to end.
wait_driver() {
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Preview Extrude|Extrude' "$UI_LOG" | tail -40 >&2; ui_fail "$1: the driver failed"; exit 1; }
}

"$cli" run "$here/ui-scripts/extrude-along.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/extrude-along.mitcad-ui ui_start_app --ui=qt --no-mcp --open "$design"
wait_driver 'new, edited, cleared and imported directions'
ui_expect_log 'TestDriver: done' 'Extrude along a picked direction: new, edited, cleared, an imported vector'

# The drag: the exact preview after it (the last tool's middle before the
# next step sets Distance 10) lies along (0, 0.6, 0.8) at half the dragged
# distance, and no stretched stand-in was shown.
dragged=$(grep -o 'Manipulator Extrude distance dragged to [-0-9.e+]*' "$UI_LOG" | head -1 | awk '{print $6}')
[ -n "$dragged" ] || { ui_fail "no drag of the distance's arrow logged"; exit 1; }
# The search starts at the drag step's echo: the release's last preview is
# logged before the "dragged to" line.
middle=$(awk '/TestDriver: line [0-9]+: drag-from .*Manipulator Extrude distance at /{after = 1}
  after && /TestDriver: line [0-9]+: mcp-tool ui_command .*"distance": "10 mm"/{exit}
  after && /Preview tool at /{sub(/.*Preview tool at /, ""); last = $0}
  END {print last}' "$UI_LOG")
[ -n "$middle" ] || { ui_fail "no preview after the drag"; exit 1; }
awk -v d="$dragged" -v m="$middle" 'BEGIN {
  split(m, p, ","); ok = 1
  want[1] = 0; want[2] = 0.3 * d; want[3] = 0.4 * d
  for (i = 1; i <= 3; ++i) {
    tolerance = 0.05 + 0.01 * (want[i] < 0 ? -want[i] : want[i])
    gap = p[i] - want[i]; if (gap < 0) gap = -gap
    if (gap > tolerance) ok = 0
  }
  exit !ok }' || { ui_fail "dragged to $dragged mm, the exact preview's tool at $middle, not along (0, 0.6, 0.8)"; exit 1; }
echo "ok   dragged to $dragged mm: the exact preview's tool at $middle, along the direction"
grep -q '^Drag proxy Extrude: shown for' "$UI_LOG" && { ui_fail "a stretched stand-in was shown for the slanted solid"; exit 1; }
echo "ok   no stretched stand-in for the slanted solid"

grep -q '"direction"' "$design" || { ui_fail "the saved file holds no direction"; exit 1; }
echo "ok   the direction saved in the file"

MITCAD_TEST_INPUT=$here/ui-scripts/extrude-along-reopen.mitcad-ui ui_start_app --ui=qt --no-mcp --open "$design"
wait_driver 'reopened'
ui_expect_log 'TestDriver: done' 'opened again: the saved direction shown on edit'
ui_finish 'UI extrude along a picked direction'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render app/drawings/DrawingWorkspace.cpp app/drawings/DrawingsPanel.cpp
# check-all sources: app/drawings/DrawingTools.cpp app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp
# check-all sources: core/model/src/document/display_states.rs core/model-api/src/drawings.rs tools/cli
# check-all sources: tools/ui-scripts/display-state-uses.mitcad-ui tools/ui-scripts/display-state-uses.json
# Display States for a render shot, File › Export and a drawing view
# (mitcad#5547, GitHub mitcad/Mitcad#1759) through the real UI: the script
# tools/ui-scripts/display-state-uses.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/display-state-uses.json: three bodies, the
# Display State Base Only that shows one of them, a render shot and a
# drawing's front view), in the Floating layout: the shot's Display State
# chosen in the Frame stage renders that state's body alone; Export's
# Display State writes its one body into an STL file; the drawing view's
# Display State draws it, its Shows list checking 1 of 3 bodies; each
# leaves the design's display and undo history as they are (the choices
# themselves one undo step each). The state deleted, the drawing view and
# the shot are marked in their lists and render what the design shows.
# Cycles renders on the CPU.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-display-state-uses-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-display-state-uses.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/display-state-uses.mitcad-ui
export MITCAD_RENDER_SAMPLES=16
mkdir -p "$UI_CONFIG/Mitcad"
printf '[render]\ndevice=cpu\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
"$cli" run "$here/ui-scripts/display-state-uses.json" --save "$work/states.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   three bodies, a Display State showing one of them, a shot and a drawing view"
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$work/states.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "display state uses driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Render image scene: display state Base Only, 1 bodies' "the shot's Display State rendered alone"
ui_expect_log 'Export by the display state Base Only' "Export by the Display State"
ui_expect_log 'Drawing view 1 shows 1 of 3 bodies' "the drawing view of the Display State"
ui_expect_log 'Render shots'"'"' display states: Front: Base Only (deleted)' "the deleted state's shot marked"
ui_expect_log 'TestDriver: done' "a shot, an export and a drawing view by a Display State"
# The STL file holds the one body the state shows (binary: 80 bytes of
# header, then the triangle count; a box has 12 triangles).
stl=$work/base.stl
[ -s "$stl" ] || ui_fail "no STL file written"
triangles=$(od -An -t u4 -j 80 -N 4 "$stl" | tr -d ' ')
[ "$triangles" = 12 ] || ui_fail "the STL file has $triangles triangles, not the one box's 12"
echo "ok   the STL file holds the one box Base Only shows"
ui_finish 'UI display state uses'

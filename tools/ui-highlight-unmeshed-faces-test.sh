#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewTessellation.hpp
# check-all sources: app/framework/DisplayMeshes.cpp app/MainWindow.cpp tools/cli
# check-all sources: app/view/ViewEdges.cpp app/view/ViewEdges.hpp
# check-all sources: tools/ui-scripts/highlight-unmeshed-faces.mitcad-ui tools/ui-scripts/highlight-unmeshed-faces.json
# Highlights of faces the display job could not mesh (mitcad#4562; GitHub
# mitcad/Mitcad#1592: the timeline's hover of a feature whose body had such
# a face ran OCCT's mesher over it on the UI thread, and the window stopped
# answering while the memory ran out) through the real UI, with the input
# script tools/ui-scripts/highlight-unmeshed-faces.mitcad-ui on the
# cylinder mitcad-cli makes (tools/ui-scripts/highlight-unmeshed-faces.json).
# MITCAD_TEST_DISPLAY_MESH_FAIL=cylinder leaves its side without a
# triangulation, as OCCT's mesher leaves a face it fails on:
#   - the opening's display meshing says a body has faces that could not
#     be meshed;
#   - the side hovered in the view, nothing selected (mitcad#6083);
#   - the timeline's hover of Extrude1 highlights its 3 faces, and its
#     selection the whole body, the side left unfilled both times;
#   - the body hidden (mitcad#4652), the timeline's hover of Extrude1 still
#     leaves the side unfilled;
#   - the view meshes no cylinder in a presentation (MITCAD_MESH_TRACE=1:
#     no "mesh-trace: presentation" line that meshed one);
#   - no line of the hang watchdog (on at 15 s) all along.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-highlight-unmeshed-faces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-highlight-unmeshed-faces.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/highlight-unmeshed-faces.mitcad-ui
export MITCAD_TEST_DISPLAY_MESH_FAIL=cylinder MITCAD_MESH_TRACE=1
export MITCAD_HANG_WATCHDOG_MS=15000
"$cli" run "$here/ui-scripts/highlight-unmeshed-faces.json" --save "$work/cylinder.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
echo "ok   a cylinder made"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/cylinder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'unmeshed faces driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'faces that could not be meshed (not drawn)' 'the cylinder drawn without its side'
ui_expect_log 'Idle hover: face F2:side' 'the side hovered in the view'
ui_expect_log 'Timeline hover highlighted: F2 3' "the timeline's hover highlights the 3 faces"
ui_expect_log 'View highlight faces without a mesh left unfilled: 1' 'the side left unfilled'
ui_expect_log 'View body highlights: F2.b0' 'the selection highlights the body'
ui_expect_log 'Visibility Root/Bodies/Body1: hidden' 'the body hidden'
# The hover of the hidden body's faces (mitcad#4652): still left unfilled.
if awk '/^Visibility Root\/Bodies\/Body1: hidden/ { hidden = 1 }
        hidden && /^View highlight faces without a mesh left unfilled: 1$/ { found = 1 }
        END { exit found ? 0 : 1 }' "$UI_LOG"; then
  echo "ok   the hidden body's side left unfilled in the timeline's hover"
else
  ui_fail "the hidden body's side was not left unfilled in the timeline's hover"
fi
if grep -E 'mesh-trace: presentation .*; meshed [^;]*cylinder' "$UI_LOG"; then
  ui_fail "the view meshed the side on the UI thread"
fi
echo "ok   no cylinder meshed by the view"
if grep -F '[hang watchdog]' "$UI_LOG"; then
  ui_fail "the window stopped answering"
fi
echo "ok   no line of the hang watchdog"
ui_expect_log 'TestDriver: done' 'hover, selection and the hover of its body done, the window answering'
ui_finish "UI highlights of faces the display job could not mesh"

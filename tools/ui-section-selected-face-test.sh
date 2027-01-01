#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/MainWindowSection.cpp
# check-all sources: app/MainWindowThreads.cpp app/view/ThreadRingsOverlay.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/view/BodyStencil.cpp app/view/ViewEdges.cpp core/cpp/bridge/analysis.cpp
# check-all sources: geometry/include/mitcad/geometry/shape.hpp geometry/src/shape.cpp
# check-all sources: geometry/analysis/src/section.cpp tools/cli
# check-all sources: tools/ui-scripts/section-selected-face.mitcad-ui tools/ui-scripts/section-selected-face.json
# A selected face of a body a section cuts (mitcad#6956), through the real
# UI: the shared input script tools/ui-scripts/section-selected-face.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/section-selected-face.json): a disc with a round groove,
# cut before its axis. The selected groove is filled only on the half the
# section keeps, without a pattern of its triangles, in two shaded styles and
# both themes; the fill follows a flip. So do the faces of a feature hovered in
# the timeline and the line of a selected edge (mitcad#6985), both whole again
# without the section. Either arc the cut leaves of a circle picks the circle,
# and a selected vertex goes with the half it is on (mitcad#6991). The rings of
# a cosmetic tapped hole are clipped with the body (mitcad#8186). The design
# and the pictures stay in the work folder (build/ui-section-selected-face,
# overwritten by the next run).
#
# Qt's GTK platform theme gives the palettes (QT_QPA_PLATFORMTHEME=gtk3):
# the generic one ignores the steps' color-scheme request, and the view
# stayed light.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-selected-face-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-section-selected-face
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
file=$work/groove.mitcad
"$cli" run "$here/ui-scripts/section-selected-face.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the grooved disc"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/section-selected-face.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'section selected face driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the selected face filled where the section keeps it'
ui_finish 'UI section selected face'

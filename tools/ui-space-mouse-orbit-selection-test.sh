#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/SpaceMouseView.cpp app/view/SpaceMouseOrbitCenter.hpp app/view/SpaceMouseNavigation.hpp
# check-all sources: app/MainWindowSpaceMouseOrbit.cpp app/view/NavigationPreferences.hpp app/OcctViewer.hpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/framework/TestDriverViewCamera.cpp tools/cli
# check-all sources: tools/ui-scripts/space-mouse-orbit-selection.mitcad-ui tools/ui-scripts/space-mouse-orbit-selection.json
# The 3D mouse's Orbit center Selection (mitcad#4007, GitHub
# mitcad/Mitcad#1359) through the test driver's simulated device motion
# (tools/ui-scripts/space-mouse-orbit-selection.mitcad-ui) on a design that
# mitcad-cli makes (tools/ui-scripts/space-mouse-orbit-selection.json), in
# the Floating and the Docked layout: the 3D Mouse tab has Orbit center,
# Model by default; with Model a selection leaves Object mode's turn as it
# was; with Selection Object mode turns about a selected point, an edge's,
# a face's and a body's middle (also of a turned and moved occurrence) and
# two picks' combined box, the centre held through each motion and taken
# again for the next; nothing selected turns about the model's middle, and
# Camera mode keeps its own centre.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-space-mouse-orbit-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-space-mouse-orbit-selection.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/space-mouse-orbit-selection.mitcad-ui
# OK of the Preferences dialog, as in ui-space-mouse-test.sh.
export MITCAD_TEST_PREFERENCES_DONE=Return
"$cli" run "$here/ui-scripts/space-mouse-orbit-selection.json" --save "$work/detail.mitcad" || exit 1
ui_start_display

# orbit NAME [app arguments]: the script in one layout.
orbit() {
  local name=$1
  shift
  echo "=== 3D mouse Orbit center Selection, $name"
  ui_start_app --ui=qt --no-mcp --open "$work/detail.mitcad" "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the 3D mouse orbit center driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: Object mode turned about the selection, the model's middle without one"
  ui_expect_log '3D mouse orbit center: the selected point at 200' "$name: a selected point is the turn's center"
  ui_expect_log '3D mouse orbit center: the middle of 2 selected item(s)' \
    "$name: several picks give the middle of their combined box"
  ui_expect_log '3D mouse orbit center: the model, nothing selected has a place' \
    "$name: nothing selected turns about the model's middle"
}

orbit "Floating" --chrome=floating
if ui_layout_part docked; then
  orbit "Docked" --chrome=docked
fi
ui_finish 'UI 3D mouse Orbit center Selection'

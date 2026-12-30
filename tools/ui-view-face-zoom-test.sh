#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/ViewController.cpp app/view/Navigation.hpp app/view/NavigationPreferences.hpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriverViewCamera.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-scripts/view-face-zoom.mitcad-ui tools/ui-scripts/view-face-zoom-restored.mitcad-ui
# check-all sources: tools/ui-scripts/view-face-zoom.json
# Turning straight onto a face, fitted or at the view's zoom (mitcad#2684,
# GitHub mitcad/Mitcad#794) through the real UI: the input scripts
# tools/ui-scripts/view-face-zoom.mitcad-ui (the Floating layout) and
# view-face-zoom-restored.mitcad-ui (a new process with the same settings,
# the Docked layout) on a design that mitcad-cli makes
# (tools/ui-scripts/view-face-zoom.json): a cube with an oblique bevel.
# Keep zoom on cube turns and face views (Preferences › Navigation) is off
# by default and the cube's faces, edges and corners (mitcad#3096), the
# standard face views and Look At fit the model into the part of the view
# the panels leave free; turned on, they keep the target and the height
# the view shows there from a close-up and from a wide view, in
# Orthographic, Perspective and Perspective with Orthographic Faces
# (orthographic at the face), also face to corner and corner to face;
# Isometric View, Home and Fit still fit; the setting is saved, read back
# and turned off again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-face-zoom-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-face-zoom.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_ORIENTATION_CUBE=1
# The Preferences dialog keeps its changes with OK, its default button.
export MITCAD_TEST_PREFERENCES_DONE=Return
# The wheel's zoom glides whatever the desktop asks for: the scripts wait for
# the glide's end.
export MITCAD_REDUCED_MOTION=0
"$cli" run "$here/ui-scripts/view-face-zoom.json" --save "$work/view-face-zoom.mitcad" || exit 1
ui_start_display
for run in view-face-zoom:floating view-face-zoom-restored:docked; do
  ui_layout_part "$run" || continue
  script=${run%%:*}
  chrome=${run##*:}
  echo "=== $script ($chrome)"
  # A fresh copy for each run, under a name of its own (the made design's
  # name is the first script's).
  cp "$work/view-face-zoom.mitcad" "$work/run-$chrome.mitcad" || { ui_fail 'the design could not be copied'; exit 1; }
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/run-$chrome.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$script: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View turn keeps the zoom' "$script: a cube or face turn keeps the zoom with Keep zoom on cube turns and face views"
  ui_expect_log 'TestDriver: the model is framed in the free part of the view' \
    "$script: a face turn with automatic Fit frames the model in the free part of the view"
  ui_expect_log 'TestDriver: done' "$script: the steps completed"
done
ui_finish 'UI view face zoom'

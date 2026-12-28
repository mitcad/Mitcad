#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/BodyReferenceConstruction.cpp app/sketch/BodyReferenceConstruction.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchPalette.cpp app/sketch/SketchPreferences.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesTransfer.cpp app/view/PreferencesRestore.cpp
# check-all sources: app/framework/SettingsTransfer.cpp app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp
# check-all sources: core/sketch/src/regions.rs core/model/src/features/sketch.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-body-reference-regions.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-body-snaps.json
# Project Body References as Construction (mitcad#6365, GitHub
# mitcad/Mitcad#1834) after the sketch, through the real UI, in the Floating
# and the Docked layout, one start of MitCad each on a new copy of the
# design tools/ui-scripts/sketch-body-snaps.json makes (a 60 x 40 x 20 block,
# Sketch2 on its top face, empty). The steps are
# tools/ui-scripts/sketch-body-reference-regions.mitcad-ui: the projected
# edge and the point drawn on it follow an edit of the block; Extrude offers
# a contour across the face's edge whole with the setting on and split with
# it off; the palette's box and the one in Preferences › Sketch follow
# Restore Defaults and Import Settings while the sketch is open. The setting
# while drawing: tools/ui-sketch-body-reference-construction-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-body-reference-regions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-body-reference-regions.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-body-reference-regions.mitcad-ui
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Body references as construction: body edits, Extrude, settings, $layout"
  # A folder for each layout: the exported settings file is new in each.
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/sketch-body-snaps.json" --save "$MITCAD_TEST_WORK/regions.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/regions.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: MitCad failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log ' as construction geometry' "$layout: the snapped body edge projected as construction geometry"
  ui_expect_log 'Preferences: restore defaults, current group: sketch' "$layout: Restore Defaults with the sketch open"
  ui_expect_log 'Preferences: settings imported from ' "$layout: Import Settings with the sketch open"
  ui_expect_log 'TestDriver: done' \
    "$layout: the held point follows the body; Extrude offers the contour whole with the setting on, split with it off"
done
ui_finish 'UI sketch body references: body edits, Extrude and settings'

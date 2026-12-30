#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/sketch/SketchController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model/src/document/held_placements.rs core/model/src/document/components.rs
# check-all sources: core/model/src/document/plane_geometry.rs app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/jointed-component-sketch-reported.mitcad-ui app/framework/TestDriver.cpp
# check-all sources: tools/ui-joint-lib.sh
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125) on the reported design (Cloud #2345: MITCAD_MITCAD_REPORTED,
# cloud-2345/; never committed; the design, or the archive that holds it,
# found by its content id; without the folder the test exits 77, which the
# check counts as skipped, and it fails when the folder has neither): the
# pulley's sketch on the axle's end, a dimension dragged, finished
# (tools/ui-scripts/jointed-component-sketch-reported.mitcad-ui). On a
# design of mitcad-cli: ui-jointed-component-sketch-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-jointed-component-sketch-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-jointed-component-sketch-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
reported_by_id cloud-2345 1f9e1fe4 fa1d4dd4 "$work"

ui_start_display
run_script "$here/ui-scripts/jointed-component-sketch-reported.mitcad-ui" "$REPORTED"
ui_expect_log 'Edited sketch F3 in the design: curves from (-65.000, 0.000, 0.000), dimensions from (-65.000, 0.000, 0.000)' \
  "the pulley's sketch edited on the axle"
ui_expect_log 'TestDriver: done' 'the reported sketch: a dimension dragged, then finished'
ui_finish 'UI Edit Sketch of the reported component placed by a later joint'

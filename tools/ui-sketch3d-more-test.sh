#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/MainWindowSketch3d.cpp app/commands/SweepCommands.cpp app/commands/ProfilePicks.cpp app/commands/SketchCurvePicks.cpp
# check-all sources: core/model-api/src/sketch3d.rs core/sketch/src/spatial.rs core/sketch/src/spatial_edit.rs
# check-all sources: core/model/src/document/spatial_sketches.rs core/model/src/features/rib.rs tools/cli tools/ui-sketch3d-test.sh
# The rest of the 3D sketches' UI test (mitcad#6062): tools/ui-sketch3d-test.sh
# run with UI_SKETCH3D_PART=more, which makes Fillet of the triangle's
# corners, the plane-bound tools (a rectangle, a circle, an ellipse, a
# polygon and a text in a dragged frame) and Rib from a 3D sketch's curves
# on the same design, so that ui-sketch3d itself stays under a bundle
# check's 100 s. Run twice a day (tools/test-categories.tsv). Change the
# script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-more-test.sh

UI_SKETCH3D_PART=more
# shellcheck source=tools/ui-sketch3d-test.sh
source "$(dirname "$0")/ui-sketch3d-test.sh"

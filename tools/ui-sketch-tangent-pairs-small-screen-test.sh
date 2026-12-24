#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SymbolHover.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/SketchController.cpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/sketch/HoverReveal.cpp app/sketch/GlyphRows.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-pairs.mitcad-ui tools/ui-scripts/sketch-tangent-pairs.json
# check-all sources: tools/ui-sketch-tangent-pairs-test.sh
# check-all sources: app/framework/TestDriver.cpp
# The symbols of two Tangents on one curve
# (tools/ui-sketch-tangent-pairs-test.sh, both layouts) on the Windows build
# VM's screen, 1024 x 768 (mitcad#6351): each sketch is framed alone, so
# that its symbols lie apart in the Docked layout's narrow view too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-pairs-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
UI_WORK_SUFFIX=-small-screen exec bash "$here/ui-sketch-tangent-pairs-test.sh"

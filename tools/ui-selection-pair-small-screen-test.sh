#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/SelectionPair.cpp app/framework/SelectionPair.hpp
# check-all sources: app/framework/SelectionCardReads.cpp app/framework/LengthUnits.cpp app/commands/InspectCommands.cpp
# check-all sources: core/model-api/src/analysis.rs core/model-api/src/measure_sketch_picks.rs core/model-leaves/src/measure_axes.rs
# check-all sources: tools/cli tools/ui-scripts/selection-pair.mitcad-ui
# check-all sources: tools/ui-selection-pair-test.sh
# check-all sources: app/framework/TestDriver.cpp
# tools/ui-selection-pair-test.sh on the Windows build VM's screen, 1024 x
# 768 (mitcad#7618), where its Windows twin failed before 0.98.0 while it
# passed on the larger screen. The selection card's values between two
# items: the card of the first pick takes a part of the view there, and the
# second item of each pair must still have a place clear of it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-pair-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-selection-pair-test.sh"
